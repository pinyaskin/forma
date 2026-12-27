<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { api, type Context, type Project } from "./api";
import type { StepSpec, Operand, AlgorithmSpec } from "./commands";
import { catalog, labels, type Slot } from "./algorithm";
import OperandPicker from "./OperandPicker.vue";

const props = defineProps<{
  slot: Slot;
  file: string;
  step?: StepSpec;
  model: Project;
  algorithm: AlgorithmSpec;
  context: Context;
}>();
const emit = defineEmits<{ commit: [step: StepSpec]; cancel: [] }>();
const existing = props.step
  ? (JSON.parse(JSON.stringify(props.step)) as StepSpec)
  : undefined;
const kind = ref<StepSpec["kind"]>(existing?.kind ?? "call");
const operations = catalog(props.model);
const result = ref(
  existing?.kind === "call"
    ? (existing.result ?? "")
    : existing?.kind === "let"
      ? existing.name
      : "",
);
const target = ref(existing?.kind === "call" ? existing.operation : "");
const op = computed(() => operations.find((o) => o.key === target.value));
const draft = ref(existing?.kind === "call" && !existing.result);
const typed = computed(
  () => !!op.value?.signature && (!props.algorithm.scenario || !draft.value),
);
const inputs = computed(() => op.value?.signature?.input ?? []);
const outputs =
  operations.find((o) => o.key === props.algorithm.operation)?.signature
    ?.output ?? [];
const entries = Object.entries(props.context.references);
function initial(ty?: string): Operand {
  const options = entries.filter(([, t]) => !ty || t === ty.replace(/\?$/, ""));
  return {
    kind: "reference",
    value: options.length === 1 ? options[0][0] : "",
  };
}
const args = ref<Operand[]>(existing?.kind === "call" ? existing.args : []);
const mandatory = computed(() =>
  inputs.value.reduce((last, p, i) => (p.ty.endsWith("?") ? last : i + 1), 0),
);
watch(target, () => {
  draft.value = false;
  args.value = inputs.value.slice(0, mandatory.value).map((p) => initial(p.ty));
});
const value = ref<Operand>(
  existing?.kind === "let" ? existing.value : initial(),
);
watch(typed, (enabled) => {
  if (enabled && args.value.length < mandatory.value)
    args.value = inputs.value
      .slice(0, mandatory.value)
      .map((p) => initial(p.ty));
});
const inferred = ref("");
watch(
  [kind, value],
  (_, __, cleanup) => {
    inferred.value = "";
    if (kind.value !== "let") return;
    let active = true;
    const delay = setTimeout(async () => {
      try {
        const c = await api.context(
          props.model.revision,
          props.file,
          props.algorithm,
          props.slot.path,
          props.slot.index,
          value.value,
        );
        if (active) inferred.value = c.expression_type ?? "";
      } catch {
        /* Preview reports validation and revision errors. */
      }
    }, 160);
    cleanup(() => {
      active = false;
      clearTimeout(delay);
    });
  },
  { immediate: true, deep: true },
);
const condition = ref<Operand>(
  existing?.kind === "when"
    ? existing.condition
    : { kind: "present", value: initial().value },
);
const reference = ref(existing?.kind === "match" ? existing.reference : "");
const variants = computed(
  () => props.context.variants[props.context.references[reference.value]] ?? [],
);
const fields = ref(
  outputs.map((p) => ({
    name: p.name,
    value:
      existing?.kind === "return"
        ? (existing.fields.find((f) => f.name === p.name)?.value ??
          initial(p.ty))
        : initial(p.ty),
    include:
      existing?.kind === "return"
        ? existing.fields.some((f) => f.name === p.name)
        : !p.ty.endsWith("?"),
  })),
);
function submit() {
  switch (kind.value) {
    case "call":
      emit("commit", {
        kind: "call",
        operation: target.value,
        result: typed.value ? result.value : null,
        args: typed.value ? args.value : [],
      });
      break;
    case "let":
      emit("commit", { kind: "let", name: result.value, value: value.value });
      break;
    case "when":
      emit("commit", {
        kind: "when",
        condition: condition.value,
        body: existing?.kind === "when" ? existing.body : [],
      });
      break;
    case "match":
      emit("commit", {
        kind: "match",
        reference: reference.value,
        arms: variants.value.map((variant) => ({
          variant,
          steps:
            existing?.kind === "match"
              ? (existing.arms.find((a) => a.variant === variant)?.steps ?? [])
              : [],
        })),
      });
      break;
    case "return":
      emit("commit", {
        kind: "return",
        fields: fields.value
          .filter((f) => f.include)
          .map(({ name, value }) => ({ name, value })),
      });
      break;
  }
}
</script>
<template>
  <h3>{{ existing ? "Изменить шаг" : "Новый шаг" }}</h3>
  <form @submit.prevent="submit">
    <label
      >Действие<select v-model="kind" :disabled="!!existing">
        <option value="call">{{ labels.call }}</option>
        <option value="let">{{ labels.let }}</option>
        <option value="match">{{ labels.match }}</option>
        <template v-if="!algorithm.scenario"
          ><option value="when">{{ labels.when }}</option>
          <option value="return">{{ labels.return }}</option></template
        >
      </select></label
    >
    <template v-if="kind === 'call'">
      <label
        >Вызвать операцию<select v-model="target" required>
          <option disabled value="">Выберите операцию</option>
          <option v-for="key in context.operations">{{ key }}</option>
        </select></label
      >
      <label class="confirm" v-if="op?.signature && algorithm.scenario"
        ><input type="checkbox" v-model="draft" />Черновой вызов без
        аргументов</label
      >
      <template v-if="typed">
        <OperandPicker
          v-for="(arg, i) in args"
          :key="target + i"
          :label="inputs[i].name"
          :expected="inputs[i].ty"
          :context="context"
          v-model="args[i]"
        />
        <button
          v-if="args.length < inputs.length"
          type="button"
          @click="args.push(initial(inputs[args.length].ty))"
        >
          Передать {{ inputs[args.length].name }}
        </button>
        <button
          v-if="args.length > mandatory"
          type="button"
          @click="args.pop()"
        >
          Убрать последний аргумент
        </button>
      </template>
    </template>
    <OperandPicker
      v-if="kind === 'let'"
      label="Выражение"
      :context="context"
      v-model="value"
    />
    <p v-if="kind === 'let' && inferred">Тип результата · {{ inferred }}</p>
    <label v-if="kind === 'let' || (kind === 'call' && typed)"
      >Сохранить в<input required v-model.trim="result" placeholder="result"
    /></label>
    <template v-if="kind === 'match'">
      <label
        >Поле выбора<select v-model="reference" required>
          <option disabled value="">Выберите перечисление</option>
          <option
            v-for="[key, ty] in entries.filter(
              ([, ty]) => context.variants[ty],
            )"
            :value="key"
            :disabled="
              existing?.kind === 'match' &&
              ty !== context.references[existing.reference]
            "
          >
            {{ key }} · {{ ty }}
          </option>
        </select></label
      >
      <p v-if="reference">Ветки · {{ variants.join(", ") }}</p>
      <p v-else>Сначала получите значение типа enum.</p>
    </template>
    <OperandPicker
      v-if="kind === 'when'"
      label="Условие"
      :context="context"
      v-model="condition"
      condition
    />
    <template v-if="kind === 'return'">
      <p v-if="!fields.length">Завершить операцию без данных</p>
      <template v-for="(field, i) in fields" :key="i">
        <label class="confirm" v-if="outputs[i].ty.endsWith('?')"
          ><input type="checkbox" v-model="field.include" />Вернуть
          {{ field.name }}</label
        >
        <OperandPicker
          v-if="field.include"
          :label="field.name"
          :expected="outputs[i].ty"
          :context="context"
          v-model="field.value"
        />
      </template>
    </template>
    <button class="primary">
      {{ existing ? "Сохранить шаг" : "Вставить шаг" }}
    </button>
    <button type="button" @click="emit('cancel')">Отмена</button>
  </form>
</template>
