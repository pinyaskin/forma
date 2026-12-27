<script setup lang="ts">
import { computed, ref, shallowRef, onMounted, onUnmounted, watch } from "vue";
import { EditorState } from "@codemirror/state";
import {
  EditorView,
  keymap,
  lineNumbers,
  highlightActiveLine,
} from "@codemirror/view";
import {
  history,
  historyKeymap,
  undo,
  redo,
  defaultKeymap,
  indentWithTab,
} from "@codemirror/commands";
import { searchKeymap } from "@codemirror/search";
import {
  StreamLanguage,
  syntaxHighlighting,
  defaultHighlightStyle,
  bracketMatching,
} from "@codemirror/language";
import { Braces, Maximize2, Undo2, Redo2, FileCode2 } from "@lucide/vue";
import {
  api,
  type Project,
  type Level,
  type Preview,
  type Position,
} from "./api";
import { base } from "./schema";
const props = defineProps<{
  model: Project;
  initial: string;
  full: boolean;
  panel?: HTMLElement;
  section: boolean;
  position?: Position;
  pending: boolean;
  proposal?: Preview;
  previous?: Project["sources"];
  next?: Project["sources"];
}>();
const emit = defineEmits<{
  updated: [data: Project];
  dirty: [value: boolean];
  expand: [];
}>();
const host = ref<HTMLElement>();
let view: EditorView;
const states = new Map<string, EditorState>();
const origin = shallowRef(props.model);
const file = ref(props.initial);
const edits = ref<Record<string, string>>({});
const dirty = computed(() => !!Object.keys(edits.value).length);
const conflict = computed(() => origin.value.revision !== props.model.revision);
const files = computed(() => Object.keys(origin.value.files));
const checked = shallowRef(props.model);
const last = shallowRef<Project | undefined>(
  props.model.valid ? props.model : undefined,
);
const level = ref<Level>("logical");
const busy = ref(false),
  checking = ref(false),
  accepted = ref(false),
  error = ref("");
const preview = ref<Preview>();
let generation = 0,
  timer: number;
const forma = StreamLanguage.define({
  token(stream) {
    if (stream.eatSpace()) return null;
    if (stream.match(/^(?:\/\/|#).*/)) return "comment";
    if (stream.match(/^"(?:\\.|[^"\\])*"?/)) return "string";
    if (
      stream.match(
        /^(?:service|implements|owner|contract|module|operation|implement|scenario|entity|enum|import|input|output|call|return|let|if|else|resource|http|grpc|kafka|response|request|for|match|case|when|then)\b/,
      )
    )
      return "keyword";
    if (stream.match(/^[A-Z]\w*/)) return "typeName";
    if (stream.match(/^\d+/)) return "number";
    if (!stream.match(/^\w+/)) stream.next();
    return null;
  },
});
function state(path: string) {
  const original = origin.value.sources[path] ?? "";
  let text = edits.value[path] ?? original;
  const newline = text.match(/\r\n?|\n/)?.[0] ?? "\n";
  const normalized = original.replace(/\r\n?/g, "\n");
  return EditorState.create({
    doc: text,
    extensions: [
      EditorView.contentAttributes.of({
        "aria-label": "Исходник " + base(path),
      }),
      lineNumbers(),
      history(),
      highlightActiveLine(),
      bracketMatching(),
      forma,
      syntaxHighlighting(defaultHighlightStyle),
      keymap.of([
        ...historyKeymap,
        ...searchKeymap,
        ...defaultKeymap,
        indentWithTab,
      ]),
      EditorView.updateListener.of((update) => {
        if (!update.docChanged) return;
        // CodeMirror counts each line break once. Keep untouched CRLF and LF
        // sequences intact, including mixed Markdown files.
        if (update.state.doc.toString() === normalized) {
          text = original;
          delete edits.value[path];
        } else {
          if (text.includes("\r")) {
            const starts = [0];
            for (const m of text.matchAll(/\r\n?|\n/g))
              starts.push(m.index + m[0].length);
            function offset(pos: number) {
              const line = update.startState.doc.lineAt(pos);
              return starts[line.number - 1] + pos - line.from;
            }
            let result = "",
              cursor = 0;
            update.changes.iterChanges((from, to, _a, _b, inserted) => {
              result +=
                text.slice(cursor, offset(from)) +
                inserted.sliceString(0, inserted.length, newline);
              cursor = offset(to);
            });
            text = result + text.slice(cursor);
          } else
            text = update.state.doc.sliceString(
              0,
              update.state.doc.length,
              newline,
            );
          edits.value[path] = text;
        }
        if (!dirty.value && conflict.value)
          queueMicrotask(() => reset(props.model));
        else validate();
      }),
    ],
  });
}
function open(path: string) {
  if (path === file.value || !files.value.includes(path)) return;
  states.set(file.value, view.state);
  file.value = path;
  view.setState(states.get(path) ?? state(path));
}
function jump(pos: Position, focus = true) {
  const path = pos.file.replaceAll("\\", "/");
  if (!files.value.includes(path)) return;
  open(path);
  const line = view.state.doc.line(Math.min(pos.line, view.state.doc.lines));
  view.dispatch({
    selection: {
      anchor: Math.min(line.to, line.from + Math.max(0, pos.column - 1)),
    },
    scrollIntoView: true,
  });
  if (focus) view.focus();
}
function invalidate() {
  generation++;
  clearTimeout(timer);
  preview.value = undefined;
  accepted.value = false;
  checking.value = false;
  error.value = "";
}
function validate() {
  invalidate();
  if (conflict.value) return;
  const id = generation;
  checking.value = true;
  timer = window.setTimeout(async () => {
    try {
      const data = await api.check(
        level.value,
        origin.value.revision,
        edits.value,
      );
      if (id !== generation) return;
      checked.value = data;
      if (data.valid) last.value = data;
    } catch (e) {
      if (id === generation) error.value = String(e);
    } finally {
      if (id === generation) checking.value = false;
    }
  }, 260);
}
function reset(data: Project, keep = false) {
  origin.value = data;
  if (!keep) edits.value = {};
  states.clear();
  if (!files.value.includes(file.value)) file.value = files.value[0] ?? "";
  view.setState(state(file.value));
  checked.value = data;
  if (data.valid) last.value = data;
  validate();
}
function restore(snapshot: Project["sources"]) {
  edits.value = { ...snapshot };
  file.value = Object.keys(snapshot)[0];
  reset(props.model, true);
}
function discard() {
  if (
    confirm("Удалить все текстовые правки черновика и загрузить файлы с диска?")
  )
    reset(props.model);
}
function rebase() {
  if (
    !confirm(
      "Оставить тексты изменённых файлов целиком поверх новой версии? Перед записью проверьте разницу с диском.",
    )
  )
    return;
  for (const path of Object.keys(edits.value)) {
    if (edits.value[path] === props.model.sources[path])
      delete edits.value[path];
  }
  reset(props.model, true);
}
async function save() {
  busy.value = true;
  error.value = "";
  const id = generation;
  try {
    if (preview.value) {
      const data = await api.apply(preview.value.id, accepted.value);
      reset(data);
      emit("updated", data);
    } else {
      const result = await api.planSources(
        origin.value.revision,
        edits.value,
        level.value,
      );
      if (id === generation) preview.value = result;
    }
  } catch (e) {
    preview.value = undefined;
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
function guard(e: BeforeUnloadEvent) {
  if (dirty.value) {
    e.preventDefault();
    e.returnValue = true;
  }
}
onMounted(() => {
  view = new EditorView({ parent: host.value });
  reset(props.model);
  window.addEventListener("beforeunload", guard);
});
onUnmounted(() => {
  invalidate();
  view.destroy();
  window.removeEventListener("beforeunload", guard);
});
watch(level, validate);
watch(dirty, (value) => emit("dirty", value));
// Move the same CodeMirror view between the full editor and the active panel.
watch(
  [
    () => props.panel,
    () => props.initial,
    () => props.position,
    () => props.model.revision,
  ],
  () => {
    if (!props.panel) return;
    open(props.initial);
    if (props.position) jump(props.position, false);
    view.requestMeasure();
  },
  { flush: "post" },
);
watch(
  () => props.full,
  (full) => {
    if (full) view.requestMeasure();
  },
  { flush: "post" },
);
watch(
  () => props.model.revision,
  () => {
    if (!dirty.value) reset(props.model);
    else invalidate();
  },
);
</script>
<template>
  <main class="source-editor" v-show="full" :inert="busy">
    <nav v-if="full">
      <h3>Исходники</h3>
      <button
        v-for="path in files"
        class="row"
        :class="{ active: file === path }"
        :title="path"
        @click="open(path)"
      >
        <FileCode2 /><span
          >{{ base(path) }}{{ Object.hasOwn(edits, path) ? " •" : "" }}</span
        >
      </button>
      <h3>Уровень проверки</h3>
      <select v-model="level" aria-label="Уровень проверки">
        <option>logical</option>
        <option>deployment</option>
        <option>implementation</option>
      </select>
      <template v-if="previous || next">
        <h3>История проекта</h3>
        <button v-if="previous" :disabled="dirty" @click="restore(previous)">
          <Undo2 />Отменить изменение
        </button>
        <button v-if="next" :disabled="dirty" @click="restore(next)">
          <Redo2 />Повторить изменение
        </button>
      </template>
      <button v-if="dirty" class="discard" @click="discard">
        Загрузить с диска
      </button>
    </nav>
    <Teleport :to="panel ?? 'body'" :disabled="!panel">
      <section class="code-area" :class="{ compact: !full }" :inert="busy">
        <div v-if="proposal" class="proposal">
          <b>Исходник · {{ base(initial) }} · После правки</b>
          <pre>{{ proposal.sources[initial] }}</pre>
        </div>
        <template v-if="!proposal">
          <div class="line">
            <button v-if="section" class="source-title" @click="view.focus()">
              <Braces />Исходник
            </button>
            <select
              v-if="section && files.length > 1"
              aria-label="Файл исходника"
              :value="file"
              @change="open(($event.target as HTMLSelectElement).value)"
            >
              <option v-for="path in files" :value="path">
                {{ base(path) }}{{ Object.hasOwn(edits, path) ? " •" : "" }}
              </option>
            </select>
            <b v-else :title="file"
              >{{ base(file) }}{{ Object.hasOwn(edits, file) ? " •" : "" }}</b
            >
            <button
              aria-label="Отменить ввод"
              title="Отменить ввод"
              @click="undo(view)"
            >
              <Undo2 />
            </button>
            <button
              aria-label="Повторить ввод"
              title="Повторить ввод"
              @click="redo(view)"
            >
              <Redo2 />
            </button>
            <span class="spacer" />
            <button
              v-if="!full"
              title="Развернуть в Код"
              aria-label="Развернуть в Код"
              @click="emit('expand')"
            >
              <Maximize2 />
            </button>
            <button
              v-if="full || (dirty && !pending)"
              class="primary"
              :disabled="
                !dirty || conflict || checking || !checked.valid || !!preview
              "
              @click="save"
            >
              Предпросмотр
            </button>
          </div>
          <p v-if="dirty && pending && !full" class="warn">
            Завершите правку блоков перед сохранением кода.
          </p>
          <div v-if="conflict" role="alert">
            Проект изменился. Черновик сохранён в памяти. Сверьте правки с
            диском.
            <details v-for="(_, path) in edits">
              <summary>{{ base(path) }} на диске</summary>
              <pre>{{ model.sources[path] ?? "Файл удалён" }}</pre>
            </details>
            <button
              :disabled="
                Object.keys(edits).some((p) => !Object.hasOwn(model.files, p))
              "
              @click="rebase"
            >
              Сверить черновик с новой версией
            </button>
          </div>
          <div v-if="error" role="alert">{{ error }}</div>
          <p v-if="!files.length" role="alert">
            Нет доступных исходников. Проверьте манифест проекта.
          </p>
        </template>
        <div ref="host" v-show="files.length && !proposal" class="editor" />
        <div
          class="review"
          v-if="
            !proposal &&
            (full || (dirty && (preview || checked.diagnostics.length)))
          "
        >
          <template v-if="preview && (full || !pending)">
            <pre>{{ preview.changes.diff }}</pre>
            <p v-if="model.strict && checked.diagnostics.length" class="warn">
              Строгий режим блокирует запись при предупреждениях.
            </p>
            <p v-for="line in preview.changes.comparison">{{ line }}</p>
            <label class="confirm" v-if="preview.changes.breaking"
              ><input type="checkbox" v-model="accepted" /> Подтверждаю риск
              несовместимости</label
            >
            <div class="actions">
              <button
                @click="
                  preview = undefined;
                  accepted = false;
                "
              >
                К коду
              </button>
              <button
                class="primary"
                :disabled="
                  (preview.changes.breaking && !accepted) ||
                  (model.strict && !!checked.diagnostics.length)
                "
                @click="save"
              >
                Применить
              </button>
            </div>
          </template>
          <template v-else>
            <b>{{
              checking
                ? "Проверка…"
                : conflict
                  ? "Проверка приостановлена"
                  : "Диагностика · " + checked.diagnostics.length
            }}</b>
            <div class="impact" v-for="d in checked.diagnostics">
              <button @click="jump(d)">
                {{ d.code }} · {{ base(d.file) }}:{{ d.line }} — {{ d.message }}
              </button>
            </div>
          </template>
        </div>
      </section>
    </Teleport>
    <aside v-if="full" class="module-details">
      <h3>Структура проекта</h3>
      <p v-if="conflict || !checked.valid || error" role="alert">
        {{
          last
            ? "Модель устарела. Показана последняя корректная версия."
            : "Нет корректной модели."
        }}
      </p>
      <p v-else>
        {{
          checking
            ? "Проверка…"
            : dirty
              ? "Проверенный черновик"
              : "Версия на диске"
        }}
      </p>
      <template v-if="last">
        <button
          class="op-detail"
          v-for="e in last.entities"
          @click="jump(e.location)"
        >
          <b>{{ e.name }}</b><small v-for="(t, k) in e.fields"
            >{{ k }} · {{ t }}</small
          >
        </button>
        <button
          class="op-detail"
          v-for="m in last.architecture.modules"
          @click="jump(m.location)"
        >
          <b>{{ m.name }}</b><small v-for="op in m.operations">{{
            op.name
          }}</small>
        </button>
        <button
          class="op-detail"
          v-for="a in last.algorithms"
          @click="jump(a.location)"
        >
          {{ a.name }}
        </button>
        <button
          class="op-detail"
          v-for="d in last.deployment"
          @click="jump(d.location)"
        >
          {{ d.item.kind === "service" ? d.item.name : d.item.operation }}
        </button>
      </template>
    </aside>
  </main>
</template>
<style scoped>
.code-area {
  display: flex;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
}
.code-area > .line {
  padding: 12px 18px;
  border-bottom: 1px solid var(--border);
  flex-wrap: wrap;
}
.line b {
  overflow: hidden;
  text-overflow: ellipsis;
}
.editor {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}
.editor :deep(.cm-editor) {
  height: 100%;
  font:
    15px/1.65 Consolas,
    monospace;
}
.editor :deep(.cm-scroller) {
  overflow: auto;
}
.review {
  background: #fafbfd;
  padding: 16px;
  border-top: 1px solid var(--border);
  max-height: 40%;
  min-height: 15%;
  overflow: auto;
}
.discard,
.actions {
  margin-top: 14px;
}
@media (max-width: 950px) {
  .code-area {
    grid-column: 2;
    grid-row: 1/3;
  }
}
@media (max-width: 680px) {
  .editor {
    min-height: 320px;
  }
  .editor :deep(.cm-editor) {
    height: 320px;
  }
  .review {
    max-height: 45vh;
  }
  .source-editor aside {
    order: 1;
  }
}
.compact {
  height: 100%;
  overflow: auto;
}
.compact > .line {
  padding: 4px 10px;
  gap: 5px;
  margin: 0;
  background: #fafbfd;
  flex-wrap: nowrap;
  flex: none;
  overflow: auto;
}
.compact .line button,
.compact select {
  padding: 5px 8px;
  font-size: 12px;
}
.compact select {
  margin: 0;
  width: auto;
  min-width: 96px;
  max-width: 40%;
}
.compact .source-title {
  border: 0;
  background: none;
  color: var(--blue);
}
.compact .editor {
  min-height: 64px;
}
.compact .editor :deep(.cm-editor) {
  height: 100%;
  font:
    13px/1.55 Consolas,
    monospace;
}
.compact .review {
  min-height: 48px;
  max-height: 58%;
  padding: 6px 12px;
}
.compact .review:has(pre) {
  min-height: 110px;
}
.compact .review .actions {
  position: sticky;
  bottom: 0;
  background: #fafbfd;
  padding: 4px 0;
}
.compact .review .primary {
  background: var(--blue);
  color: white;
}
.compact .warn,
.proposal {
  padding: 6px 12px;
}
.proposal {
  overflow: auto;
}
.proposal pre {
  margin-top: 8px;
}
</style>
