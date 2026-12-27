<script setup lang="ts">
import { computed, ref, watch, onUnmounted } from "vue";
import { Plus, Server, Waypoints } from "@lucide/vue";
import { api, type Project, type DeploymentView, type Preview } from "./api";
import type { Command, DeploymentSpec, TransportSpec } from "./commands";
import { catalog } from "./algorithm";
import { base } from "./schema";
const props = defineProps<{ model: Project; initial: string }>();
const emit = defineEmits<{
  updated: [data: Project];
  dirty: [value: boolean];
  code: [file: string];
}>();
const services = computed(() =>
  props.model.deployment.filter((v) => v.item.kind === "service"),
);
const contracts = computed(() =>
  props.model.deployment.filter((v) => v.item.kind === "contract"),
);
const operations = computed(() =>
  catalog(props.model).filter(
    (o) =>
      !contracts.value.some(
        (c) => c.item.kind === "contract" && c.item.operation === o.key,
      ),
  ),
);
const files = computed(() => Object.keys(props.model.files));
const item = ref<DeploymentSpec>(),
  file = ref(""),
  original = ref<DeploymentView>();
const revision = ref(0),
  busy = ref(false),
  error = ref(""),
  accepted = ref(false);
const preview = ref<Preview>();
const warnings = ref<Project["diagnostics"]>([]);
const stale = computed(
  () => !!item.value && revision.value !== props.model.revision,
);
function owner(name: string) {
  const service = services.value.find(
    (v) => v.item.kind === "service" && v.item.modules.includes(name),
  )?.item;
  return service?.kind === "service" ? service.name : "";
}
function clear() {
  preview.value = undefined;
  accepted.value = false;
  error.value = "";
}
watch([item, file], clear, { deep: true });
const dirty = computed(
  () =>
    !!item.value &&
    JSON.stringify(item.value) !== JSON.stringify(original.value?.item),
);
watch(dirty, (v) => emit("dirty", v));
defineExpose({
  source: computed(() => ({
    file:
      file.value ||
      services.value[0]?.location.file ||
      contracts.value[0]?.location.file ||
      props.initial,
    location: original.value?.location,
    pending: dirty.value,
    preview: preview.value,
  })),
});
let generation = 0;
watch(
  () => props.model.revision,
  async () => {
    clear();
    if (!dirty.value && original.value) {
      const previous = original.value.item;
      const current = props.model.deployment.find(({ item: v }) =>
        previous.kind === "service"
          ? v.kind === "service" && previous.name === v.name
          : v.kind === "contract" && previous.operation === v.operation,
      );
      start(current?.item.kind, current);
    }
    const id = ++generation;
    try {
      const data = await api.check("deployment");
      if (id === generation && data.revision === props.model.revision)
        warnings.value = data.diagnostics;
    } catch (e) {
      if (id === generation) error.value = String(e);
    }
  },
  { immediate: true },
);
function start(kind?: "service" | "contract", view?: DeploymentView) {
  if (dirty.value && !confirm("Закрыть черновик размещения?")) return;
  original.value = view;
  file.value =
    view?.location.file ??
    (files.value.includes(props.initial) ? props.initial : files.value[0]);
  revision.value = props.model.revision;
  item.value = view
    ? JSON.parse(JSON.stringify(view.item))
    : kind === "service"
      ? { kind, name: "", owner: "", modules: [] }
      : kind === "contract"
        ? {
            kind,
            operation: operations.value[0]?.key ?? "",
            protocol: protocol("http"),
          }
        : undefined;
}
function protocol(kind: string): TransportSpec {
  if (kind === "http") return { kind, verb: "POST", path: "/", status: 200 };
  if (kind === "grpc") return { kind, path: "/" };
  return {
    kind: "kafka",
    bus: props.model.buses[0] ?? "",
    request: "",
    key: "",
    response: "",
    response_key: "",
    correlation: "",
    header: "",
    delivery: "at_least_once",
  };
}
function commands(): [Command, ...Command[]] {
  const spec = item.value!;
  const result: Command[] = [];
  if (spec.kind === "service") {
    const pkg = props.model.files[file.value];
    const full = pkg ? pkg + "." + spec.name : spec.name;
    if (
      !original.value &&
      (spec.name.includes(".") ||
        services.value.some(
          (v) => v.item.kind === "service" && v.item.name === full,
        ))
    )
      throw Error(
        "Укажите новое короткое имя сервиса или выберите существующий сервис слева.",
      );
    for (const v of services.value) {
      const other = v.item;
      if (
        other.kind !== "service" ||
        other.name === spec.name ||
        !other.modules.some((m) => spec.modules.includes(m))
      )
        continue;
      result.push({
        kind: "save_deployment",
        file: v.location.file,
        item: {
          ...other,
          modules: other.modules.filter((m) => !spec.modules.includes(m)),
        },
      });
    }
  }
  const save: Command = {
    kind: "save_deployment",
    file: file.value,
    item:
      spec.kind === "service"
        ? { ...spec, owner: spec.owner || null }
        : { ...spec, idempotent: spec.idempotent || null },
  };
  const first = result.shift();
  return first ? [first, ...result, save] : [save];
}
async function save() {
  busy.value = true;
  error.value = "";
  try {
    if (preview.value) {
      const data = await api.apply(preview.value.id, accepted.value);
      item.value = undefined;
      original.value = undefined;
      emit("updated", data);
    } else {
      const result = await api.plan(
        revision.value,
        { version: 1, commands: commands() },
        "deployment",
      );
      if (!result.changes.diff) throw Error("Изменений нет");
      if (!stale.value) preview.value = result;
    }
  } catch (e) {
    clear();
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
window.addEventListener("beforeunload", guard);
onUnmounted(() => window.removeEventListener("beforeunload", guard));
</script>
<template>
  <main class="deployment" :inert="busy">
    <nav>
      <h3><Server />Сервисы</h3>
      <button class="row" v-for="v in services" @click="start('service', v)">
        <span v-if="v.item.kind === 'service'">{{ v.item.name }}</span>
      </button>
      <button :disabled="!model.valid" @click="start('service')">
        <Plus />Создать сервис
      </button>
      <h3><Waypoints />Контракты</h3>
      <button class="row" v-for="v in contracts" @click="start('contract', v)">
        <span v-if="v.item.kind === 'contract'">{{ v.item.operation }}</span>
      </button>
      <button :disabled="!operations.length" @click="start('contract')">
        <Plus />Создать контракт
      </button>
    </nav>
    <section class="workspace">
      <article>
        <div v-if="error" role="alert">{{ error }}</div>
        <p v-if="stale" role="alert">
          Проект изменился. Черновик сохранён в памяти. Сверьте его с актуальной
          версией перед повторным редактированием.
        </p>
        <template v-if="!item">
          <h1>Размещение модулей</h1>
          <p v-if="!model.architecture.modules.length">
            Добавьте модуль на вкладке «Архитектура» или проверьте исходник.
          </p>
          <div v-for="v in services" class="card">
            <template v-if="v.item.kind === 'service'">
              <div class="line">
                <button class="service-name" @click="start('service', v)">
                  {{ v.item.name }}
                </button>
                <code>{{ v.item.owner || "Без владельца" }}</code>
              </div>
              <p v-for="m in v.item.modules">{{ m }}</p>
            </template>
          </div>
          <h3>Без сервиса</h3>
          <p
            v-for="m in model.architecture.modules.filter(
              (m) => !owner(m.name),
            )"
          >
            {{ m.name }}
          </p>
          <h3>Контракты операций</h3>
          <p v-if="!contracts.length">
            Для контракта выберите операцию модуля и протокол.
          </p>
          <template v-for="v in contracts"
            ><button
              class="transport"
              @click="start('contract', v)"
              v-if="v.item.kind === 'contract'"
            >
              <code>{{ v.item.protocol.kind }}</code> {{ v.item.operation }}
            </button></template
          >
        </template>
        <template v-else>
          <div class="line">
            <h1>
              {{ item.kind === "service" ? "Сервис" : "Контракт операции" }}
            </h1>
            <button @click="start()">Закрыть</button>
          </div>
          <p v-if="original?.custom_input">
            Параметры HTTP заданы явно. Измените этот контракт в коде.
          </p>
          <button v-if="original?.custom_input" @click="emit('code', file)">
            Открыть код
          </button>
          <form v-else @submit.prevent="save">
            <label
              >Файл<select v-model="file" :disabled="!!original">
                <option v-for="f in files" :value="f">
                  {{ base(f) }} · {{ model.files[f] }}
                </option>
              </select></label
            >
            <template v-if="item.kind === 'service'">
              <label
                >Имя сервиса<input
                  v-model.trim="item.name"
                  required
                  :disabled="!!original"
              /></label>
              <label
                >Владелец<input
                  v-model.trim="item.owner"
                  placeholder="core_team"
              /></label>
              <b>Модули</b>
              <label class="confirm" v-for="m in model.architecture.modules"
                ><input
                  type="checkbox"
                  v-model="item.modules"
                  :value="m.name"
                />
                {{ m.name }}
                <small v-if="owner(m.name) && owner(m.name) !== item.name"
                  >· перенос из {{ owner(m.name) }}</small
                ></label
              >
            </template>
            <template v-else>
              <label
                >Операция<select
                  required
                  v-model="item.operation"
                  :disabled="!!original"
                >
                  <option v-if="original">{{ item.operation }}</option>
                  <option v-for="op in operations">{{ op.key }}</option>
                </select></label
              >
              <label
                >Протокол<select
                  :value="item.protocol.kind"
                  @change="
                    item.protocol = protocol(
                      ($event.target as HTMLSelectElement).value,
                    )
                  "
                >
                  <option value="http">HTTP</option>
                  <option value="grpc">gRPC</option>
                  <option value="kafka">Kafka</option>
                </select></label
              >
              <template v-if="item.protocol.kind === 'kafka'">
                <label
                  >Шина Kafka<select required v-model="item.protocol.bus">
                    <option v-for="b in model.buses">{{ b }}</option>
                  </select></label
                >
                <p v-if="!model.buses.length">
                  Добавьте ресурс Kafka в исходнике.
                </p>
                <label
                  >Топик запроса<input required v-model="item.protocol.request"
                /></label>
                <label
                  >Ключ запроса<input required v-model="item.protocol.key"
                /></label>
                <label
                  >Топик ответа<input required v-model="item.protocol.response"
                /></label>
                <label
                  >Заголовок ключа ответа<input
                    required
                    v-model="item.protocol.response_key"
                /></label>
                <label
                  >Поле корреляции<input
                    required
                    v-model="item.protocol.correlation"
                /></label>
                <label
                  >Заголовок корреляции<input
                    required
                    v-model="item.protocol.header"
                /></label>
                <label
                  >Доставка<select v-model="item.protocol.delivery">
                    <option>at_least_once</option>
                    <option>at_most_once</option>
                    <option>exactly_once</option>
                  </select></label
                >
              </template>
              <template v-else>
                <label
                  >Путь<input required v-model="item.protocol.path"
                /></label>
                <template v-if="item.protocol.kind === 'http'">
                  <label
                    >Метод<select v-model="item.protocol.verb">
                      <option>GET</option>
                      <option>POST</option>
                    </select></label
                  >
                  <label
                    >Код ответа<input
                      required
                      type="number"
                      v-model.number="item.protocol.status"
                  /></label>
                </template>
              </template>
              <label
                >Ключ идемпотентности<input
                  v-model.trim="item.idempotent"
                  placeholder="order.id"
              /></label>
            </template>
            <template v-if="preview">
              <pre>{{ preview.changes.diff }}</pre>
              <p v-for="line in preview.changes.comparison">{{ line }}</p>
              <label class="confirm" v-if="preview.changes.breaking"
                ><input type="checkbox" v-model="accepted" /> Подтверждаю риск
                несовместимости</label
              >
            </template>
            <button
              class="primary"
              :disabled="
                stale ||
                (!!preview &&
                  ((preview.changes.breaking && !accepted) ||
                    (model.strict && !!preview.changes.diagnostics.length)))
              "
            >
              {{ preview ? "Применить" : "Предпросмотр" }}
            </button>
          </form>
        </template>
      </article>
      <slot />
    </section>
    <aside>
      <h3>Проверка · deployment</h3>
      <p v-if="!(preview?.changes.diagnostics ?? warnings).length">
        Предупреждений нет
      </p>
      <p v-for="d in preview?.changes.diagnostics ?? warnings">
        <b>{{ d.code }} · {{ base(d.file) }}:{{ d.line }}</b
        ><br />{{ d.message }}
      </p>
    </aside>
  </main>
</template>
<style scoped>
.service-name {
  font-size: 16px;
  border: 0;
  background: none;
  padding: 0;
  white-space: normal;
  text-align: left;
  overflow-wrap: anywhere;
}
.service-name:hover {
  color: var(--blue);
}
.transport {
  margin-bottom: 8px;
  white-space: normal;
  overflow-wrap: anywhere;
}
nav .row span {
  white-space: normal;
  overflow-wrap: anywhere;
}

.card,
pre {
  padding: 16px;
  border: 1px solid var(--border);
  border-radius: 10px;
  margin-top: 14px;
  overflow: auto;
  background: #fafbfd;
}
form {
  min-width: 0;
  grid-template-columns: minmax(0, 1fr);
}
aside p {
  margin-bottom: 14px;
}
article {
  overflow-wrap: anywhere;
}
</style>
