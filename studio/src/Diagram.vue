<script setup lang="ts">
import { onUnmounted, ref, watch } from "vue";
import { api, type AlgorithmView } from "./api";

declare global {
  interface Window {
    mermaid?: {
      initialize: (options: object) => void;
      render: (id: string, text: string) => Promise<{ svg: string }>;
    };
  }
}
const props = defineProps<{
  view: AlgorithmView;
  revision: number;
  flowchart: boolean;
}>();
const markdown = ref("");
const error = ref("");
const image = ref("");
function release() {
  if (image.value) URL.revokeObjectURL(image.value);
  image.value = "";
}
onUnmounted(release);
watch(
  () => [props.view, props.flowchart],
  async (_, __, cleanup) => {
    let active = true;
    cleanup(() => (active = false));
    release();
    markdown.value = "";
    error.value = "";
    try {
      const result = await api.diagram(
        props.revision,
        props.view,
        props.flowchart,
      );
      if (!active) return;
      markdown.value = result.markdown;
      const diagram = result.markdown
        .split("```mermaid")[1]
        ?.split("```")[0]
        .trim();
      if (!diagram) throw Error("Нет данных для диаграммы");
      if (!window.mermaid)
        await new Promise<void>((resolve, reject) => {
          const script = document.createElement("script");
          script.src = "/mermaid.js";
          script.onload = () => resolve();
          script.onerror = () => reject(Error("Не удалось загрузить Mermaid"));
          document.head.append(script);
        });
      if (!active) return;
      window.mermaid!.initialize({
        startOnLoad: false,
        securityLevel: "strict",
        htmlLabels: false,
        flowchart: { htmlLabels: false },
        suppressErrorRendering: true,
      });
      const { svg } = await window.mermaid!.render(
        "diagram" + Date.now(),
        diagram,
      );
      if (active)
        image.value = URL.createObjectURL(
          new Blob([svg], { type: "image/svg+xml" }),
        );
    } catch (e) {
      if (active) error.value = String(e);
    }
  },
  { immediate: true },
);
function download() {
  const link = document.createElement("a");
  link.download =
    props.view.name + (props.flowchart ? "-flowchart" : "-sequence") + ".md";
  link.href = URL.createObjectURL(
    new Blob([markdown.value], { type: "text/markdown;charset=utf-8" }),
  );
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}
</script>
<template>
  <div class="diagram">
    <button :disabled="!markdown" @click="download">Скачать Markdown</button>
    <p v-if="error" role="alert">{{ error }}</p>
    <img v-if="image" :src="image" alt="Диаграмма алгоритма" />
    <p v-else-if="!error">Построение диаграммы…</p>
    <details v-if="markdown">
      <summary>Markdown и Mermaid</summary>
      <pre>{{ markdown }}</pre>
    </details>
  </div>
</template>
