<script setup lang="ts">
import { computed } from "vue";
import type { Operand, OperandKind } from "./commands";
import type { Context } from "./api";
import { kinds } from "./algorithm";
const props = defineProps<{
  context: Context;
  label: string;
  expected?: string;
  condition?: boolean;
}>();
const operand = defineModel<Operand>({ required: true });
const options = computed(() => Object.entries(props.context.references));
const type = computed(() => props.expected?.replace(/\?$/, ""));
const choices = computed<OperandKind[]>(() =>
  props.condition
    ? ["present", "missing", "not", "reference", "bool"]
    : [
        "reference",
        "string",
        "number",
        "bool",
        "present",
        "missing",
        "not",
        "null",
        ...(props.context.variants[type.value ?? ""] ||
        operand.value.kind === "variant"
          ? ["variant" as const]
          : []),
      ],
);
function change() {
  operand.value.value = operand.value.kind === "bool" ? "true" : "";
}
</script>
<template>
  <div class="operand">
    <label
      >{{ label }} <span>{{ expected }}</span>
      <select v-model="operand.kind" @change="change">
        <option v-for="kind in choices" :value="kind">{{ kinds[kind] }}</option>
      </select>
    </label>
    <select
      v-if="['reference', 'present', 'missing', 'not'].includes(operand.kind)"
      :aria-label="'Значение · ' + label"
      v-model="operand.value"
      required
    >
      <option disabled value="">Выберите значение</option>
      <option
        v-for="[key, ty] in options"
        :value="key"
        :disabled="operand.kind === 'reference' && !!type && ty !== type"
      >
        {{ key }} · {{ ty }}
      </option>
    </select>
    <select
      v-else-if="operand.kind === 'bool'"
      v-model="operand.value"
      :aria-label="'Значение · ' + label"
    >
      <option>true</option>
      <option>false</option>
    </select>
    <select
      v-else-if="operand.kind === 'variant'"
      v-model="operand.value"
      required
      :aria-label="'Значение · ' + label"
    >
      <option v-for="v in context.variants[type ?? ''] ?? [operand.value]">
        {{ v }}
      </option>
    </select>
    <input
      v-else-if="operand.kind !== 'null'"
      :aria-label="'Значение · ' + label"
      v-model="operand.value"
      :required="operand.kind === 'number'"
    />
  </div>
</template>
