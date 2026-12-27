<script setup lang="ts">
import {
  Pencil,
  ArrowUp,
  ArrowDown,
  Trash2,
  Plus,
  Move,
  CornerDownRight,
} from "@lucide/vue";
import type { StepSpec } from "./commands";
import type { AlgorithmView } from "./api";
import { locked, summary, labels, type Slot } from "./algorithm";
const props = defineProps<{
  steps: StepSpec[];
  path: number[];
  fragments: AlgorithmView["fragments"];
  moving?: Slot;
}>();
const emit = defineEmits<{ act: [action: string, slot: Slot] }>();
function act(action: string, index: number) {
  emit("act", action, { path: props.path, index });
}
function relay(action: string, slot: Slot) {
  emit("act", action, slot);
}
function branches(step: StepSpec) {
  return step.kind === "match"
    ? step.arms
    : step.kind === "when"
      ? [{ variant: "Если выполнено", steps: step.body }]
      : [];
}
</script>
<template>
  <div class="steps">
    <template v-for="(step, i) in steps" :key="i">
      <button v-if="moving" class="drop" @click="act('drop', i)">
        <CornerDownRight />Перенести сюда
      </button>
      <section class="step" :data-kind="step.kind">
        <div class="step-head">
          <b>{{ i + 1 }} · {{ labels[step.kind] }}</b>
          <div v-if="!moving" class="actions">
            <button
              v-if="step.kind !== 'original'"
              title="Изменить"
              :aria-label="'Изменить шаг ' + (i + 1)"
              @click="act('edit', i)"
            >
              <Pencil />
            </button>
            <button
              title="Вставить перед"
              :aria-label="'Вставить перед ' + (i + 1)"
              @click="act('insert', i)"
            >
              <Plus />
            </button>
            <template v-if="!locked(step)">
              <button
                :disabled="!i"
                title="Выше"
                :aria-label="'Выше ' + (i + 1)"
                @click="act('up', i)"
              >
                <ArrowUp />
              </button>
              <button
                :disabled="i === steps.length - 1"
                title="Ниже"
                :aria-label="'Ниже ' + (i + 1)"
                @click="act('down', i)"
              >
                <ArrowDown />
              </button>
              <button
                title="Перенести"
                :aria-label="'Перенести шаг ' + (i + 1)"
                @click="act('move', i)"
              >
                <Move />
              </button>
              <button
                class="danger"
                title="Удалить"
                :aria-label="'Удалить шаг ' + (i + 1)"
                @click="act('remove', i)"
              >
                <Trash2 />
              </button>
            </template>
          </div>
        </div>
        <pre v-if="step.kind === 'original'">{{
          fragments[step.key]?.source
        }}</pre>
        <div v-else class="summary">{{ summary(step) }}</div>
        <div
          v-for="(branch, j) in branches(step)"
          :data-arm="branch.variant"
          :key="j"
          class="arm"
        >
          <strong>{{ branch.variant }}</strong>
          <Steps
            :steps="branch.steps"
            :fragments="fragments"
            :path="[...path, i, j]"
            :moving="moving"
            @act="relay"
          />
        </div>
      </section>
    </template>
    <button class="drop" @click="act(moving ? 'drop' : 'insert', steps.length)">
      <Plus />{{ moving ? "Перенести сюда" : "Добавить шаг" }}
    </button>
  </div>
</template>
