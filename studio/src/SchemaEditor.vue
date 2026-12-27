<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { Check, GitCompare, X } from "@lucide/vue";
import {
  api,
  type Impact,
  type Position,
  type Preview,
  type Project,
} from "./api";
import type { Command } from "./commands";
import {
  titles,
  base,
  short,
  fieldType,
  spec,
  type Action,
  type FieldType,
} from "./schema";
import Parameters from "./Parameters.vue";
import TypePicker from "./TypePicker.vue";

const props = defineProps<{
  action: Action;
  model: Project;
  file: string;
  entity: string;
  field: string;
  preview?: Preview;
}>();
const emit = defineEmits<{
  cancel: [];
  plan: [command: Command];
  apply: [accepted: boolean];
  jump: [pos: Position];
  edit: [];
}>();
const target = props.field ? props.entity + "." + props.field : props.entity;
const oldType = props.model.entities.find((e) => e.name === props.entity)
  ?.fields[props.field];
const type = ref(fieldType(oldType));
const name = ref(props.action.startsWith("rename") ? short(target) : "");
const input = ref<HTMLInputElement>();
const fields = ref<{ name: string; type: FieldType }[]>([]);
const signature = props.model.architecture.modules
  .find((m) => m.name === props.entity)
  ?.operations.find((o) => o.name === props.field)?.signature;
const signed = ref(props.action === "set_signature");
const inputs = ref(
  signature?.input.map((p) => ({ name: p.name, type: fieldType(p.ty) })) ?? [],
);
const outputs = ref(
  signature?.output.map((p) => ({ name: p.name, type: fieldType(p.ty) })) ?? [],
);
const toSpec = (f: { name: string; type: FieldType }) => ({
  name: f.name,
  field_type: spec(f.type),
});
const names: Partial<Record<Action, string>> = {
  add_entity: "Имя сущности",
  add_field: "Имя поля",
  add_module: "Имя модуля",
  add_operation: "Имя операции",
};
const pkg = ref(props.model.files[props.file]);
const destination = ref(props.file);
const packages = computed(() => [...new Set(Object.values(props.model.files))]);
const files = computed(() =>
  Object.keys(props.model.files).filter(
    (f) => props.model.files[f] === pkg.value,
  ),
);
const accepted = ref(false);
const blocked = computed(
  () => props.model.strict && !!props.preview?.changes.diagnostics.length,
);
const impact = ref<Impact>();
const problem = ref("");
const existing = !props.action.startsWith("add");
onMounted(() => {
  input.value?.focus();
  input.value?.select();
});
watch(
  () => props.preview,
  () => (accepted.value = false),
);
watch(
  () => props.model.revision,
  async (revision, _, cleanup) => {
    if (
      !existing ||
      props.action === "rename_module" ||
      props.action === "set_signature"
    )
      return;
    let active = true;
    cleanup(() => (active = false));
    problem.value = "";
    impact.value = undefined;
    try {
      const response = await api.impact(revision, target);
      if (active) impact.value = response;
    } catch (err) {
      if (active) problem.value = String(err);
    }
  },
  { immediate: true },
);

function command(): Command {
  const kind = props.action;
  const signature = {
    input: inputs.value.map(toSpec),
    output: outputs.value.map(toSpec),
  };
  switch (kind) {
    case "add_module":
      return {
        kind,
        name: name.value,
        file: destination.value,
        package: pkg.value || null,
      };
    case "add_operation":
      return {
        kind,
        module: props.entity,
        name: name.value,
        signature: signed.value ? signature : null,
      };
    case "set_signature":
      return { kind, target, signature };
    case "rename_module":
      return { kind, target, new_name: name.value };
    case "add_entity":
      return {
        kind,
        name: name.value,
        file: destination.value,
        package: pkg.value || null,
        fields: fields.value.map(toSpec),
      };
    case "add_field":
      return {
        kind,
        entity: props.entity,
        name: name.value,
        field_type: spec(type.value),
      };
    case "set_field":
      return { kind, target, field_type: spec(type.value) };
    case "rename_field":
    case "rename_entity":
      return { kind, target, new_name: name.value };
    case "remove_entity":
    case "remove_field":
      return { kind, target };
    default:
      throw Error("Нет команды для просмотра зависимостей");
  }
}
</script>
<template>
  <h3>
    {{ titles[action]
    }}<button aria-label="Закрыть" @click="emit('cancel')"><X /></button>
  </h3>
  <p class="target" v-if="action !== 'add_entity' && action !== 'add_module'">
    {{ target }}
  </p>
  <form
    v-if="action !== 'impact'"
    @submit.prevent="
      preview ? emit('apply', accepted) : emit('plan', command())
    "
  >
    <fieldset :disabled="!!preview">
      <template v-if="action === 'add_entity' || action === 'add_module'">
        <label v-if="pkg"
          >Пакет<select v-model="pkg" @change="destination = files[0]">
            <option v-for="p in packages" :key="p">{{ p }}</option>
          </select></label
        >
        <label
          >Файл<select v-model="destination" :title="destination">
            <option v-for="f in files" :key="f" :value="f">
              {{
                files.filter((other) => base(other) === base(f)).length > 1
                  ? f
                  : base(f)
              }}
            </option>
          </select></label
        >
      </template>
      <label v-if="action.startsWith('add') || action.startsWith('rename')"
        >{{ existing ? "Новое имя" : names[action] }}
        <input
          ref="input"
          v-model.trim="name"
          required
          :placeholder="
            action === 'add_module'
              ? 'Transfers'
              : action === 'add_operation'
                ? 'create'
                : action.endsWith('entity')
                  ? 'Order'
                  : 'id'
          "
        />
      </label>
      <TypePicker
        v-if="action === 'add_field' || action === 'set_field'"
        v-model="type"
        :types="model.types"
      />
      <Parameters
        v-if="action === 'add_entity'"
        v-model="fields"
        label="Поле"
        :types="model.types"
      />
      <label v-if="action === 'add_operation'" class="confirm"
        ><input type="checkbox" v-model="signed" /> Задать сигнатуру</label
      >
      <template v-if="signed">
        <Parameters v-model="inputs" label="Вход" :types="model.types" />
        <Parameters v-model="outputs" label="Выход" :types="model.types" />
      </template>
      <p v-if="action.startsWith('remove')">
        Проверьте зависимости и изменения перед удалением.
      </p>
    </fieldset>
    <template v-if="preview">
      <p class="warn" v-if="blocked">
        Строгий режим. Устраните предупреждения на вкладке «Диагностика» перед
        сохранением.
      </p>
      <p v-if="preview.changes.breaking" class="warn">
        <b>Нарушается совместимость</b>
      </p>
      <p v-for="line in preview.changes.comparison">{{ line }}</p>
      <label class="confirm" v-if="preview.changes.breaking"
        ><input type="checkbox" required v-model="accepted" /> Разрешить
        несовместимые изменения</label
      >
      <button
        class="primary"
        :disabled="blocked || (preview.changes.breaking && !accepted)"
      >
        <Check />Применить
      </button>
      <button type="button" @click="emit('edit')">Вернуться к правке</button>
    </template>
    <button
      v-else
      class="primary"
      :disabled="action.startsWith('rename') && name === short(target)"
    >
      <GitCompare />Предпросмотр
    </button>
    <button type="button" @click="emit('cancel')">Отмена</button>
  </form>
  <p v-if="problem">{{ problem }}</p>
  <section v-if="impact" class="impact">
    <h4>Прямые ссылки · {{ impact.references.length }}</h4>
    <button
      v-for="[kind, pos] in impact.references"
      :title="pos.file"
      @click="emit('jump', pos)"
    >
      {{ kind }} · {{ base(pos.file) }}:{{ pos.line }}
    </button>
    <h4>Зависимые объявления · {{ impact.consumers.length }}</h4>
    <button
      v-for="entry in impact.consumers"
      :title="entry.location.file"
      @click="emit('jump', entry.location)"
    >
      {{ entry.name }} · {{ base(entry.location.file) }}:{{
        entry.location.line
      }}
    </button>
  </section>
</template>
