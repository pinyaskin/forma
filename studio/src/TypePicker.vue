<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { primitives, short, type FieldType } from "./schema";
const props = defineProps<{ types: string[] }>();
const type = defineModel<FieldType>({ required: true });
const list = ref(type.value.depth > 0);
watch(type, (value) => (list.value = value.depth > 0));
const choices = computed(() => {
  const result = new Map<string, string[]>();
  for (const name of props.types) {
    const key = short(name);
    if (!result.has(key)) result.set(key, []);
    result.get(key)!.push(name);
  }
  return Array.from(result);
});
</script>
<template>
  <label
    >Тип данных
    <select v-model="type.name" required>
      <optgroup label="Встроенные">
        <option v-for="item in primitives" :key="item">{{ item }}</option>
      </optgroup>
      <optgroup v-if="choices.length" label="Из проекта">
        <option
          v-for="[key, names] in choices"
          :key="key"
          :value="key"
          :title="names.join(', ')"
        >
          {{ names.length === 1 ? names[0] : key + " · по области видимости" }}
        </option>
      </optgroup>
    </select>
  </label>
  <label class="confirm"
    ><input
      type="checkbox"
      v-model="list"
      @change="type.depth = list ? 1 : 0"
    />
    Список</label
  >
  <label v-if="list"
    >Вложенность списка<input
      type="number"
      min="1"
      max="85"
      required
      v-model.number="type.depth"
  /></label>
  <label class="confirm"
    ><input type="checkbox" v-model="type.optional" /> Необязательное
    поле</label
  >
</template>
