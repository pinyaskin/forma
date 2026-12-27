<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  Plus,
  Check,
  Copy,
  GitCompare,
  Undo2,
  Workflow,
  Braces,
} from "@lucide/vue";
import {
  api,
  type AlgorithmView,
  type Context,
  type Preview,
  type Project,
} from "./api";
import type { AlgorithmSpec, StepSpec, Batch } from "./commands";
import { list, catalog, type Slot } from "./algorithm";
import { base } from "./schema";
import Steps from "./Steps.vue";
import StepForm from "./StepForm.vue";
import Diagram from "./Diagram.vue";

const props = defineProps<{ model: Project }>();
const emit = defineEmits<{ updated: [model: Project] }>();
const opened = ref<AlgorithmView>();
const spec = ref<AlgorithmSpec>();
const file = ref("");
const creating = ref(false);
const scenario = ref(true);
const title = ref("");
const origin = ref("");
const operations = computed(() => catalog(props.model));
const tab = ref<"steps" | "code" | "sequence" | "flowchart" | "diff">("steps");
const preview = ref<Preview>();
const accepted = ref(false);
const moving = ref<Slot>();
const editing = ref<{ slot: Slot; step?: StepSpec; context: Context }>();
const undo = ref<string[]>([]);
const busy = ref(false);
const error = ref("");
const copied = ref(false);
const revision = ref(0);
const dirty = computed(
  () =>
    !!spec.value &&
    (!opened.value ||
      JSON.stringify(spec.value) !== JSON.stringify(opened.value.algorithm)),
);
const code = computed(() => opened.value?.source ?? "");
const name = computed(() => spec.value?.scenario || spec.value?.operation);
function reset() {
  preview.value = undefined;
  accepted.value = false;
  editing.value = undefined;
  moving.value = undefined;
  tab.value = "steps";
  error.value = "";
  copied.value = false;
}
function select(view: AlgorithmView | undefined, force = false) {
  if (
    !force &&
    (dirty.value || editing.value) &&
    !confirm("Закрыть несохранённый черновик?")
  )
    return;
  reset();
  undo.value = [];
  revision.value = props.model.revision;
  opened.value = view;
  spec.value = view ? structured(view.algorithm) : undefined;
  creating.value = !view;
  title.value = "";
  origin.value = "";
  file.value = view?.location.file ?? Object.keys(props.model.files)[0];
}
function structured<T>(data: T): T {
  return JSON.parse(JSON.stringify(data));
}
select(props.model.algorithms[0], true);
watch(
  () => props.model.revision,
  () => {
    if (revision.value === props.model.revision) return;
    if (dirty.value || editing.value || title.value) {
      preview.value = undefined;
      tab.value = "steps";
      error.value =
        "Проект изменился. Черновик сохранён в памяти. Откройте актуальную версию перед записью.";
      return;
    }
    select(
      props.model.algorithms.find((a) => a.name === opened.value?.name) ??
        props.model.algorithms[0],
      true,
    );
  },
);
function create() {
  reset();
  spec.value = {
    scenario: scenario.value ? title.value : null,
    operation: origin.value,
    steps: [],
  };
  creating.value = false;
}
async function run(fn: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await fn();
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    busy.value = false;
  }
}
function batch(): Batch {
  return {
    version: 1,
    commands: [
      { kind: "save_algorithm", file: file.value, algorithm: spec.value! },
    ],
  };
}
function change(fn: () => void) {
  undo.value.push(JSON.stringify(spec.value));
  fn();
  reset();
}
function commit(step: StepSpec) {
  const { slot, step: old } = editing.value!;
  change(() =>
    list(spec.value!.steps, slot.path).splice(slot.index, old ? 1 : 0, step),
  );
}
function act(action: string, slot: Slot) {
  const { path, index } = slot;
  const steps = list(spec.value!.steps, path);
  if (action === "insert" || action === "edit") {
    reset();
    run(async () => {
      const context = await api.context(
        revision.value,
        file.value,
        spec.value!,
        path,
        index,
      );
      editing.value = {
        slot,
        step: action === "edit" ? steps[index] : undefined,
        context,
      };
    });
    return;
  }
  if (action === "move") {
    reset();
    moving.value = slot;
    return;
  }
  if (action === "remove") {
    change(() => steps.splice(index, 1));
    return;
  }
  const from = action === "drop" ? moving.value! : slot;
  if (
    path.length > from.path.length &&
    from.path.every((p, i) => path[i] === p) &&
    path[from.path.length] === from.index
  ) {
    error.value = "Нельзя перенести шаг внутрь себя";
    return;
  }
  const source = list(spec.value!.steps, from.path);
  const to =
    action === "up"
      ? index - 1
      : action === "down"
        ? index + 1
        : index - Number(steps === source && from.index < index);
  change(() => {
    const [step] = source.splice(from.index, 1);
    steps.splice(to, 0, step);
  });
  run(async () => {
    await api.validate(revision.value, batch());
  });
}
function plan() {
  run(async () => {
    const data = await api.plan(revision.value, batch());
    if (!data.changes.diff) {
      select(opened.value, true);
      return;
    }
    reset();
    preview.value = data;
    tab.value = "diff";
  });
}
async function apply() {
  await run(async () => {
    const data = await api
      .apply(preview.value!.id, accepted.value)
      .catch((e) => {
        reset();
        throw e;
      });
    const view = data.algorithms.find(
      (v) =>
        v.location.file === file.value &&
        v.algorithm.operation === spec.value!.operation &&
        v.algorithm.scenario === spec.value!.scenario,
    );
    emit("updated", data);
    select(view, true);
    revision.value = data.revision;
  });
}
function copy() {
  run(async () => {
    await navigator.clipboard.writeText(code.value);
    copied.value = true;
  });
}
defineExpose({
  source: computed(() => ({
    file: file.value,
    location: opened.value?.location,
    pending: dirty.value || !!editing.value || !!title.value,
    preview: preview.value,
  })),
});
</script>
<template>
  <main class="algorithms" :inert="busy">
    <nav>
      <h3><Workflow />Алгоритмы</h3>
      <button
        class="primary"
        :disabled="!model.valid"
        @click="select(undefined)"
      >
        <Plus />Новый алгоритм
      </button>
      <template v-for="mode in [true, false]">
        <h4>{{ mode ? "Сценарии" : "Реализации" }}</h4>
        <button
          v-for="a in model.algorithms.filter(
            (a) => !!a.algorithm.scenario === mode,
          )"
          class="row"
          :class="{ active: a.name === opened?.name }"
          @click="select(a)"
          :title="a.name"
        >
          <span>{{ a.name }}</span>
        </button>
      </template>
    </nav>
    <section class="workspace">
      <section class="builder">
        <div v-if="error" role="alert">{{ error }}</div>
        <div class="empty" v-if="!model.valid">
          Исправьте ошибки проекта и обновите его.
        </div>
        <div class="empty" v-else-if="creating">
          <Workflow />
          <h2>Новый алгоритм</h2>
          <p>Выберите файл и операцию в панели справа.</p>
        </div>
        <template v-else-if="spec">
          <div class="line">
            <div class="title">
              <small
                >{{ spec.scenario ? "Сценарий" : "Реализация" }} ·
                {{ base(file) }}{{ dirty ? " · Черновик" : "" }}</small
              >
              <h1>{{ name }}</h1>
              <p v-if="spec.scenario">{{ spec.operation }}</p>
            </div>
            <button
              v-if="undo.length && !preview"
              @click="
                spec = JSON.parse(undo.pop()!);
                reset();
              "
            >
              <Undo2 />Назад
            </button>
            <button
              v-if="dirty && !preview"
              class="primary"
              :disabled="!!editing || !!moving"
              @click="plan"
            >
              <GitCompare />Предпросмотр
            </button>
          </div>
          <div class="tabs">
            <button :class="{ chosen: tab === 'steps' }" @click="tab = 'steps'">
              Шаги
            </button>
            <template v-if="!dirty">
              <button :class="{ chosen: tab === 'code' }" @click="tab = 'code'">
                <Braces />Forma
              </button>
              <button
                :class="{ chosen: tab === 'sequence' }"
                @click="tab = 'sequence'"
              >
                Sequence
              </button>
              <button
                :class="{ chosen: tab === 'flowchart' }"
                @click="tab = 'flowchart'"
              >
                Flowchart
              </button>
            </template>
            <button
              v-if="preview"
              :class="{ chosen: tab === 'diff' }"
              @click="tab = 'diff'"
            >
              Изменения
            </button>
          </div>
          <Steps
            v-if="tab === 'steps'"
            :inert="!!preview"
            :steps="spec.steps"
            :path="[]"
            :fragments="opened?.fragments ?? {}"
            :moving="moving"
            @act="act"
          />
          <div v-if="tab === 'diff' && preview" class="output">
            <pre><span v-for="line in preview.changes.diff.split('\n')" class="codeLine" :class="{added:line.startsWith('+'),removed:line.startsWith('-')}">{{line}}</span></pre>
          </div>
          <template v-if="tab === 'code'"
            ><button @click="copy">
              <Copy />{{ copied ? "Скопировано" : "Копировать Forma" }}
            </button>
            <pre>{{ code }}</pre>
          </template>
          <Diagram
            v-if="opened && (tab === 'sequence' || tab === 'flowchart')"
            :view="opened"
            :revision="revision"
            :flowchart="tab === 'flowchart'"
          />
        </template>
      </section>
      <slot />
    </section>
    <aside v-if="model.valid">
      <template v-if="creating">
        <h3>Новый алгоритм</h3>
        <form @submit.prevent="create">
          <label
            >Вид<select v-model="scenario" @change="origin = ''">
              <option :value="true">Сценарий</option>
              <option :value="false">Реализация</option>
            </select></label
          >
          <label
            >Файл<select v-model="file" required>
              <option
                v-for="(pkg, path) in model.files"
                :value="path"
                :title="path"
              >
                {{ pkg }} · {{ base(path) }}
              </option>
            </select></label
          >
          <label v-if="scenario"
            >Имя сценария<input
              v-model.trim="title"
              required
              placeholder="own_transfer"
          /></label>
          <label
            >Операция<select v-model="origin" required>
              <option value="" disabled>Выберите операцию</option>
              <option
                v-for="o in operations.filter(
                  (o) =>
                    scenario ||
                    (o.signature &&
                      !model.algorithms.some(
                        (a) =>
                          !a.algorithm.scenario &&
                          a.algorithm.operation === o.key,
                      )),
                )"
              >
                {{ o.key }}
              </option>
            </select></label
          >
          <button class="primary">Создать черновик</button>
        </form>
      </template>
      <template v-else-if="preview">
        <h3>Подтверждение</h3>
        <p v-for="line in preview.changes.comparison">{{ line }}</p>
        <p class="warn" v-for="d in preview.changes.diagnostics">
          {{ d.code }} · {{ d.message }}
        </p>
        <label v-if="preview.changes.breaking" class="confirm"
          ><input type="checkbox" v-model="accepted" />Разрешить несовместимые
          изменения</label
        >
        <button
          class="primary"
          :disabled="
            (model.strict && !!preview.changes.diagnostics.length) ||
            (preview.changes.breaking && !accepted)
          "
          @click="apply"
        >
          <Check />Применить
        </button>
        <button @click="reset">Вернуться к правке</button>
      </template>
      <StepForm
        v-else-if="editing && spec"
        :key="JSON.stringify(editing.slot)"
        :context="editing.context"
        :file="file"
        :slot="editing.slot"
        :model="model"
        :algorithm="spec"
        :step="editing.step"
        @commit="commit"
        @cancel="reset"
      />
      <template v-else-if="moving"
        ><h3>Перенос шага</h3>
        <p>Выберите место на схеме.</p>
        <button @click="reset">Отмена</button></template
      >
      <template v-else>
        <h3>Параметры операции</h3>
        <template
          v-for="op in operations.filter((o) => o.key === spec?.operation)"
        >
          <p class="target">{{ op.key }}</p>
          <template v-if="op.signature">
            <h4>Вход</h4>
            <p v-for="p in op.signature.input">{{ p.name }} · {{ p.ty }}</p>
            <h4>Выход</h4>
            <p v-for="p in op.signature.output">{{ p.name }} · {{ p.ty }}</p>
          </template>
        </template>
        <button
          v-if="dirty"
          @click="
            select(
              model.algorithms.find((a) => a.name === opened?.name),
              true,
            )
          "
        >
          Отменить изменения
        </button>
        <p v-if="dirty">После сохранения будут доступны код и диаграммы.</p>
      </template>
    </aside>
  </main>
</template>
