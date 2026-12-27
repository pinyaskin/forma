<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import {
  Box,
  Braces,
  Pencil,
  Trash2,
  Network,
  Settings2,
  ChevronRight,
  CircleCheck,
  Columns3,
  FileCode2,
  FolderOpen,
  GitCompare,
  Plus,
  RefreshCw,
  TriangleAlert,
} from "@lucide/vue";
import {
  api,
  type Position,
  type Entity,
  type Preview,
  type Project,
} from "./api";
import type { Command } from "./commands";

import { base, short, type Action } from "./schema";
import SchemaEditor from "./SchemaEditor.vue";
const model = ref<Project>();
const file = ref("");
const selected = ref("");
const current = computed(() =>
  model.value?.entities.find(
    (e) => e.name === selected.value && e.location.file === file.value,
  ),
);
const files = computed(() => Object.keys(model.value?.sources ?? {}));
const editable = computed(
  () => model.value?.valid && Object.hasOwn(model.value.files, file.value),
);
const draft = ref<{ action: Action; field: string }>();
const pending = ref<Command>();
const focus = ref<Position>();
const planned = ref(false);
const sourceFile = computed(() => focus.value?.file ?? file.value);
const source = computed(
  () =>
    (planned.value && preview.value
      ? preview.value.sources
      : model.value?.sources)?.[sourceFile.value],
);
const lines = computed(() => {
  const rows = source.value?.split(/\r\n|\r|\n/) ?? [];
  // The parser can report end of input on the next logical line.
  if (focus.value?.line === rows.length + 1) rows.push("");
  return rows;
});
function jump(pos: Position, after = false) {
  focus.value = { ...pos, file: pos.file.replaceAll("\\", "/") };
  planned.value = after;
  tab.value = "source";
  nextTick(() =>
    document.querySelector(".highlight")?.scrollIntoView({ block: "center" }),
  );
}
const preview = ref<Preview>();

const error = ref("");
const busy = ref(false);
const tab = ref<"source" | "diagnostics" | "diff">("source");
const diagnostics = computed(
  () => preview.value?.changes.diagnostics ?? model.value?.diagnostics ?? [],
);
function edit() {
  focus.value = undefined;
  planned.value = false;
  preview.value = undefined;
  pending.value = undefined;
  error.value = "";
  tab.value = "source";
}
function cancel() {
  draft.value = undefined;
  edit();
}
function select(path: string, entity?: Entity) {
  cancel();
  file.value = path;
  selected.value = entity?.name ?? "";
}
function start(action: Action, field = "") {
  cancel();
  draft.value = { action, field };
}
async function run(action: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await action();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
    if (preview.value) {
      preview.value = undefined;
      tab.value = "source";
    }
  } finally {
    busy.value = false;
  }
}
function load() {
  run(async () => {
    const data = model.value ? await api.check() : await api.project();
    const keepDraft =
      draft.value &&
      data.valid &&
      Object.hasOwn(data.files, file.value) &&
      (draft.value.action === "add_entity" ||
        data.entities.some(
          (e) =>
            e.location.file === file.value &&
            e.name === selected.value &&
            (!draft.value?.field || Object.hasOwn(e.fields, draft.value.field)),
        ));
    model.value = data;
    if (keepDraft) {
      edit();
      tab.value = data.diagnostics.length ? "diagnostics" : "source";
      return;
    }
    const path = files.value.includes(file.value)
      ? file.value
      : (data.entities[0]?.location.file ??
        Object.keys(data.files)[0] ??
        files.value[0]);
    const entries = data.entities.filter((e) => e.location.file === path);
    select(path, entries.find((e) => e.name === selected.value) ?? entries[0]);
    if (data.diagnostics.length) tab.value = "diagnostics";
  });
}
function plan(command: Command) {
  run(async () => {
    const result = await api.plan(model.value!.revision, {
      version: 1,
      commands: [command],
    });
    if (!result.changes.diff) throw Error("Изменений нет");
    pending.value = command;
    preview.value = result;
    tab.value = "diff";
  });
}
function apply(accepted: boolean) {
  run(async () => {
    const command = pending.value!;
    const data = await api.apply(preview.value!.id, accepted);
    model.value = data;
    const path = command.kind === "add_entity" ? command.file! : file.value;
    const name =
      command.kind === "add_entity"
        ? command.name
        : command.kind === "rename_entity"
          ? command.new_name
          : short(selected.value);
    select(
      path,
      data.entities.find(
        (e) => e.location.file === path && short(e.name) === name,
      ),
    );
  });
}
load();
</script>

<template>
  <header>
    <svg viewBox="0 0 32 32" width="31" aria-hidden="true">
      <rect width="32" height="32" rx="8" fill="#3959de" />
      <path fill="white" d="M8 7h18l-4 5H8zm0 8h13l-4 5H8zm0 8h7l-7 5z" />
    </svg>
    <strong>Forma <span>Studio</span></strong>
    <ChevronRight class="crumb" /><span class="project">{{
      model?.project
    }}</span>
    <span class="spacer" />
    <span v-if="model?.strict" class="status">Строгий режим</span>
    <span v-if="model" class="status" :class="{ warn: diagnostics.length }"
      ><CircleCheck v-if="!diagnostics.length" /><TriangleAlert v-else />{{
        diagnostics.length
          ? "Диагностика · " + diagnostics.length
          : "Нет ошибок"
      }}</span
    >
    <button :disabled="busy" @click="load">
      <RefreshCw /> Обновить проект
    </button>
  </header>
  <div v-if="error" role="alert">{{ error }}</div>
  <main v-if="model" :inert="busy">
    <nav>
      <h3><FolderOpen />Проект</h3>
      <div v-for="path in files" :key="path" class="group">
        <button
          class="row"
          :title="path"
          :class="{ active: path === file && !current }"
          @click="select(path)"
        >
          <FileCode2 /><span>{{ base(path) }}</span>
        </button>
        <button
          v-for="entity in model.entities.filter(
            (e) => e.location.file === path,
          )"
          :key="entity.name"
          class="row nested"
          :class="{ active: current === entity }"
          :title="entity.name"
          @click="select(path, entity)"
        >
          <Box /><span>{{ short(entity.name) }}</span>
        </button>
      </div>
    </nav>
    <section class="workspace">
      <article>
        <div class="toolbar">
          <span class="badge"><Box /></span>
          <div class="title">
            <small>{{ model.files[file] || base(file) }}</small>
            <h1>{{ current ? short(current.name) : "Схема данных" }}</h1>
          </div>
          <button v-if="editable" @click="start('add_entity')">
            <Plus />Создать сущность
          </button>
        </div>
        <template v-if="current">
          <div class="actions entity-actions">
            <button @click="start('rename_entity')">
              <Pencil />Переименовать
            </button>
            <button @click="start('impact')"><Network />Зависимости</button>
            <button class="danger" @click="start('remove_entity')">
              <Trash2 />Удалить
            </button>
          </div>
          <div class="line">
            <h2>
              Поля <small>{{ Object.keys(current.fields).length }}</small>
            </h2>
            <button class="primary" @click="start('add_field')">
              <Plus />Добавить поле
            </button>
          </div>
          <table>
            <thead>
              <tr>
                <th>Имя поля</th>
                <th>Тип данных</th>
                <th class="tools">Действия</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="(value, key) in current.fields" :key="key">
                <td>{{ key }}</td>
                <td>
                  <code>{{ value }}</code>
                </td>
                <td>
                  <div class="actions">
                    <button
                      :aria-label="'Изменить тип ' + key"
                      title="Изменить тип"
                      @click="start('set_field', key)"
                    >
                      <Settings2 />
                    </button>
                    <button
                      :aria-label="'Переименовать ' + key"
                      title="Переименовать"
                      @click="start('rename_field', key)"
                    >
                      <Pencil />
                    </button>
                    <button
                      :aria-label="'Зависимости ' + key"
                      title="Зависимости"
                      @click="start('impact', key)"
                    >
                      <Network />
                    </button>
                    <button
                      class="danger"
                      :aria-label="'Удалить ' + key"
                      title="Удалить"
                      @click="start('remove_field', key)"
                    >
                      <Trash2 />
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
          <p v-if="!Object.keys(current.fields).length" class="hint">
            Пока нет полей
          </p>
        </template>
        <div v-else class="empty">
          <Columns3 />
          <h2>
            {{
              !model.valid
                ? "Ошибка в проекте"
                : editable
                  ? "Выберите или создайте сущность"
                  : "Манифест проекта"
            }}
          </h2>
          <p>
            {{
              !model.valid
                ? "Исправьте исходники и обновите проект."
                : editable
                  ? "В дереве слева собраны файлы и их сущности."
                  : "Выберите исходный файл в дереве слева."
            }}
          </p>
        </div>
      </article>
      <section class="panel">
        <div class="tabs">
          <button :class="{ chosen: tab === 'source' }" @click="tab = 'source'">
            <Braces />Исходник
          </button>
          <button
            :class="{ chosen: tab === 'diagnostics' }"
            @click="tab = 'diagnostics'"
          >
            <TriangleAlert />Диагностика · {{ diagnostics.length }}
          </button>
          <button :class="{ chosen: tab === 'diff' }" @click="tab = 'diff'">
            <GitCompare />Изменения
          </button>
        </div>
        <div class="output" :key="tab + file">
          <template v-if="tab === 'source'">
            <div v-if="focus" class="source-bar">
              <span :title="sourceFile"
                >{{ planned ? "После правки · " : "" }}{{ base(sourceFile) }}:{{
                  focus.line
                }}:{{ focus.column }}</span
              ><button
                @click="
                  focus = undefined;
                  planned = false;
                "
              >
                К текущему файлу
              </button>
            </div>
            <pre
              v-if="source"
            ><span class="codeLine" v-for="(line,i) in lines" :key="i" :class="{highlight:i+1===focus?.line}"><i>{{i+1}}</i>{{line}}</span></pre>
            <p v-else>Файл пуст</p>
          </template>
          <template v-if="tab === 'diagnostics'">
            <div class="impact" v-for="d in diagnostics">
              <button @click="jump(d, !!preview)">
                <b>{{ d.code }}</b> {{ base(d.file) }} · {{ d.line }}:{{
                  d.column
                }}
                — {{ d.message }}
              </button>
              <button v-for="pos in d.related" @click="jump(pos, !!preview)">
                Связанная строка · {{ base(pos.file) }}:{{ pos.line }}
              </button>
            </div>
            <p v-if="!diagnostics.length">Ошибок и предупреждений нет</p>
          </template>
          <template v-if="tab === 'diff'">
            <pre
              v-if="preview"
            ><span class="codeLine" v-for="line in preview.changes.diff.split('\n')" :class="{added:line.startsWith('+'),removed:line.startsWith('-')}">{{line}}</span></pre>
            <p v-else>Здесь появится предпросмотр изменений</p>
          </template>
        </div>
      </section>
    </section>
    <aside>
      <SchemaEditor
        v-if="draft"
        :key="draft.action + draft.field"
        :action="draft.action"
        :model="model"
        :file="file"
        :entity="selected"
        :field="draft.field"
        :preview="preview"
        @cancel="cancel"
        @plan="plan"
        @apply="apply"
        @edit="edit"
        @jump="jump"
      />
      <template v-else
        ><h3>Свойства</h3>
        <dl>
          <template v-if="current"
            ><dt>Сущность</dt>
            <dd>{{ current.name }}</dd></template
          >
          <template v-if="model.files[file]"
            ><dt>Пакет</dt>
            <dd>{{ model.files[file] }}</dd></template
          >
          <dt>Файл</dt>
          <dd :title="file">{{ base(file) }}</dd>
          <template v-if="current"
            ><dt>Строка</dt>
            <dd>{{ current.location.line }}</dd></template
          >
        </dl></template
      >
    </aside>
  </main>
</template>
