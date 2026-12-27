<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import {
  Box,
  Braces,
  Check,
  ChevronRight,
  CircleCheck,
  Columns3,
  FileCode2,
  FolderOpen,
  GitCompare,
  Plus,
  RefreshCw,
  TriangleAlert,
  X,
} from "@lucide/vue";
import { api, type Entity, type Preview, type Project } from "./api";
import type { Command } from "./commands";

const types = [
  "string",
  "long",
  "decimal",
  "bool",
  "date",
  "datetime",
] as const;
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
const draft = ref<"entity" | "field">();
const name = ref("");
const input = ref<HTMLInputElement>();
const type = ref<(typeof types)[number]>("string");
const preview = ref<Preview>();
const accepted = ref(false);
const error = ref("");
const busy = ref(false);
const tab = ref<"source" | "diagnostics" | "diff">("source");
const diagnostics = computed(
  () => preview.value?.changes.diagnostics ?? model.value?.diagnostics ?? [],
);
const base = (path: string) => path.split("/").pop();
const short = (value: string) => value.split(".").pop();

function cancel() {
  draft.value = undefined;
  preview.value = undefined;
  error.value = "";
  tab.value = "source";
}
function select(path: string, entity?: Entity) {
  cancel();
  file.value = path;
  selected.value = entity?.name ?? "";
}
function start(kind: "entity" | "field") {
  cancel();
  draft.value = kind;
  name.value = "";
  type.value = "string";
  nextTick(() => input.value?.focus());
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
      (draft.value === "entity" ||
        data.entities.some(
          (e) => e.location.file === file.value && e.name === selected.value,
        ));
    model.value = data;
    if (keepDraft) {
      preview.value = undefined;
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
function plan() {
  run(async () => {
    const command: Command =
      draft.value === "entity"
        ? { kind: "add_entity", name: name.value, file: file.value }
        : {
            kind: "add_field",
            entity: selected.value,
            name: name.value,
            field_type: { kind: type.value },
          };
    preview.value = await api.plan(model.value!.revision, {
      version: 1,
      commands: [command],
    });
    accepted.value = false;
    tab.value = "diff";
  });
}
function apply() {
  run(async () => {
    const data = await api.apply(preview.value!.id, accepted.value);
    model.value = data;
    const entity = data.entities.find(
      (e) =>
        e.location.file === file.value &&
        (draft.value === "entity"
          ? short(e.name) === name.value
          : e.name === selected.value),
    );
    select(file.value, entity);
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
          <button v-if="editable" @click="start('entity')">
            <Plus />Создать сущность
          </button>
        </div>
        <template v-if="current">
          <div class="line">
            <h2>
              Поля <small>{{ Object.keys(current.fields).length }}</small>
            </h2>
            <button class="primary" @click="start('field')">
              <Plus />Добавить поле
            </button>
          </div>
          <table>
            <thead>
              <tr>
                <th>Имя поля</th>
                <th>Тип данных</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="(value, key) in current.fields" :key="key">
                <td>{{ key }}</td>
                <td>
                  <code>{{ value }}</code>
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
            <pre
              v-if="model.sources[file]"
            ><span class="codeLine" v-for="(line,i) in model.sources[file].split(/\r?\n/)" :key="i"><i>{{i+1}}</i>{{line}}</span></pre>
            <p v-else>Файл пуст</p>
          </template>
          <template v-if="tab === 'diagnostics'">
            <p v-for="d in diagnostics">
              <b>{{ d.code }}</b> {{ base(d.file) }} · {{ d.line }}:{{
                d.column
              }}
              — {{ d.message }}
            </p>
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
      <h3>
        {{
          draft
            ? draft === "entity"
              ? "Новая сущность"
              : "Новое поле"
            : "Свойства"
        }}<button v-if="draft" aria-label="Закрыть" @click="cancel">
          <X />
        </button>
      </h3>
      <form v-if="draft" @submit.prevent="preview ? apply() : plan()">
        <label
          >{{ draft === "entity" ? "Имя сущности" : "Имя поля" }}
          <input
            ref="input"
            v-model.trim="name"
            :placeholder="draft === 'entity' ? 'Order' : 'id'"
            :readonly="!!preview"
            required
          />
        </label>
        <label v-if="draft === 'field'"
          >Тип данных<select v-model="type" :disabled="!!preview">
            <option v-for="t in types">{{ t }}</option>
          </select></label
        >
        <template v-if="preview">
          <p v-for="line in preview.changes.comparison">{{ line }}</p>
          <label class="confirm" v-if="preview.changes.breaking"
            ><input type="checkbox" required v-model="accepted" /> Разрешить
            несовместимые изменения</label
          >
          <button
            class="primary"
            :disabled="preview.changes.breaking && !accepted"
          >
            <Check />Применить
          </button>
        </template>
        <button v-else class="primary" :disabled="!name">
          <GitCompare />Предпросмотр
        </button>
        <button type="button" @click="cancel">Отмена</button>
      </form>
      <dl>
        <template v-if="current && draft !== 'entity'"
          ><dt>Сущность</dt>
          <dd>{{ current.name }}</dd></template
        >
        <template v-if="model.files[file]"
          ><dt>Пакет</dt>
          <dd>{{ model.files[file] }}</dd></template
        >
        <dt>Файл</dt>
        <dd :title="file">{{ base(file) }}</dd>
        <template v-if="current && draft !== 'entity'"
          ><dt>Строка</dt>
          <dd>{{ current.location.line }}</dd></template
        >
      </dl>
    </aside>
  </main>
</template>
