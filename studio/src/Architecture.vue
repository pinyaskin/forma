<script setup lang="ts">
import { ref } from "vue";
import {
  VueFlow,
  Background,
  Controls,
  Handle,
  Position,
  MarkerType,
  type Node,
  type Edge,
} from "@xyflow/vue";
import "@xyflow/vue/style.css";
import { Boxes, Plus, RotateCcw } from "@lucide/vue";
import type { Project, Module, Positions } from "./api";
import { base, short } from "./schema";

const props = defineProps<{
  model: Project;
  positions: Positions;
  selected: string;
}>();
const emit = defineEmits<{
  select: [module: Module, operation?: string];
  create: [];
  save: [positions: Positions];
}>();
const { modules, calls } = props.model.architecture;
const owner = (op: string) => op.slice(0, op.lastIndexOf("."));
const links = new Map<string, Edge>();
for (const call of calls) {
  if (!call.caller) continue;
  const id = call.caller + "→" + call.callee;
  if (links.has(id)) continue;
  links.set(id, {
    id,
    source: owner(call.caller),
    target: owner(call.callee),
    sourceHandle: "out-" + short(call.caller),
    targetHandle: "in-" + short(call.callee),
    type: "smoothstep",
    markerEnd: {
      type: MarkerType.ArrowClosed,
      color: "#6274bd",
      width: 17,
      height: 17,
    },
    style: { stroke: "#6274bd", strokeWidth: 1.7 },
  });
}
const edges = ref<Edge[]>([...links.values()]);
// Assign callers to the first column and put their callees one level further right.
function arrange(saved: Positions) {
  const layer = new Map<string, number>();
  const targets = new Set(edges.value.map((e) => e.target));
  const queue = modules.filter((m) => !targets.has(m.name)).map((m) => m.name);
  for (const root of queue) layer.set(root, 0);
  for (const root of modules) {
    if (!layer.has(root.name) && !queue.length) {
      queue.push(root.name);
      layer.set(root.name, 0);
    }
    while (queue.length) {
      const from = queue.shift()!;
      for (const edge of edges.value) {
        if (edge.source === from && !layer.has(edge.target)) {
          layer.set(edge.target, layer.get(from)! + 1);
          queue.push(edge.target);
        }
      }
    }
  }
  const heights = new Map<number, number>();
  const cards = modules.map((m, i) => {
    const col = links.size
      ? (layer.get(m.name) ?? 0)
      : i % Math.ceil(Math.sqrt(modules.length));
    const y = heights.get(col) ?? 0;
    heights.set(col, y + 122 + Math.max(1, m.operations.length) * 40);
    return {
      id: m.name,
      type: "module" as const,
      position: { x: col * 346, y },
      data: { module: m },
      col,
    };
  });
  const height = Math.max(0, ...heights.values());
  return cards.map(({ col, ...node }) => {
    node.position.y += (height - heights.get(col)!) / 2;
    if (Object.hasOwn(saved, node.id)) node.position = { ...saved[node.id] };
    return node;
  });
}
const nodes = ref<Node<{ module: Module }, "module">[]>(
  arrange(props.positions),
);
const generation = ref(0);
function reset() {
  nodes.value = arrange({});
  generation.value++;
  emit("save", {});
}
function save() {
  emit(
    "save",
    Object.fromEntries(
      nodes.value.map((n) => [n.id, { x: n.position.x, y: n.position.y }]),
    ),
  );
}
</script>
<template>
  <section class="architecture">
    <div class="graphbar">
      <b>Модули · {{ modules.length }}</b
      ><small>Вызовы · {{ calls.length }}</small>
      <span class="spacer" />
      <button
        title="Автоматическая раскладка"
        aria-label="Автоматическая раскладка"
        @click="reset"
      >
        <RotateCcw />
      </button>
      <button class="primary" :disabled="!model.valid" @click="emit('create')">
        <Plus />Создать модуль
      </button>
    </div>
    <VueFlow
      v-if="nodes.length"
      :key="generation"
      v-model:nodes="nodes"
      v-model:edges="edges"
      fit-view
      :fit-view-options="{ maxZoom: 1.15, padding: 0.16 }"
      :min-zoom="0.1"
      :nodes-connectable="false"
      :delete-key-code="null"
      @node-drag-stop="save"
      @node-click="({ node }) => emit('select', node.data.module)"
    >
      <Background color="#cfd7e9" :gap="18" />
      <Controls :show-interactive="false" />
      <template #node-module="{ data: { module: m } }">
        <div class="module-card" :class="{ picked: selected === m.name }">
          <div class="module-title">
            <Boxes />
            <div>
              <b>{{ short(m.name) }}</b
              ><small>{{
                model.files[m.location.file] || base(m.location.file)
              }}</small>
            </div>
          </div>
          <div v-for="op in m.operations" :key="op.name" class="operation">
            <Handle
              :id="'in-' + op.name"
              type="target"
              :position="Position.Left"
            />
            <button class="nodrag" @click.stop="emit('select', m, op.name)">
              <span>ƒ</span> {{ op.name
              }}<small>{{
                op.signature
                  ? op.signature.input.length +
                    " → " +
                    op.signature.output.length
                  : "черновик"
              }}</small>
            </button>
            <Handle
              :id="'out-' + op.name"
              type="source"
              :position="Position.Right"
            />
          </div>
          <small v-if="!m.operations.length" class="no-ops">Нет операций</small>
        </div>
      </template>
    </VueFlow>
    <div v-else class="empty">
      <Boxes />
      <h2>
        {{
          model.valid ? "Создайте первый модуль" : "Исправьте ошибки проекта"
        }}
      </h2>
      <p>Связи появятся при вызовах в сценариях и реализациях.</p>
    </div>
  </section>
</template>
