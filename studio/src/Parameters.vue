<script setup lang="ts">
import { Plus, Trash2, ArrowUp } from "@lucide/vue";
import { fieldType, type FieldType } from "./schema";
import TypePicker from "./TypePicker.vue";
const props = defineProps<{ types: string[]; label: string }>();
const rows = defineModel<{ name: string; type: FieldType }[]>({
  required: true,
});
function up(i: number) {
  const [row] = rows.value.splice(i, 1);
  rows.value.splice(i - 1, 0, row);
}
</script>
<template>
  <div v-for="(field, i) in rows" :key="i" class="initial">
    <div class="line">
      <b>{{ props.label }} {{ i + 1 }}</b>
      <div class="actions">
        <button
          v-if="i"
          type="button"
          :aria-label="'Выше ' + label + ' ' + (i + 1)"
          @click="up(i)"
        >
          <ArrowUp />
        </button>
        <button
          type="button"
          :aria-label="'Убрать ' + label.toLowerCase() + ' ' + (i + 1)"
          @click="rows.splice(i, 1)"
        >
          <Trash2 />
        </button>
      </div>
    </div>
    <label
      >{{ label === "Поле" ? "Имя поля" : "Имя · " + label
      }}<input v-model.trim="field.name" required
    /></label>
    <TypePicker v-model="field.type" :types="types" />
  </div>
  <button type="button" @click="rows.push({ name: '', type: fieldType() })">
    <Plus />Добавить {{ label.toLowerCase() }}
  </button>
</template>
