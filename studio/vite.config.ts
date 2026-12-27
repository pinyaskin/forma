import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import { readFileSync } from "node:fs";

const notices = ["vue", "@lucide/vue", "@xyflow/vue", "@xyflow/system"].map(
  (pkg) => readFileSync(`node_modules/${pkg}/LICENSE`, "utf8").trim(),
);

export default defineConfig({
  plugins: [
    vue(),
    {
      name: "studio-notices",
      generateBundle(_, bundle) {
        const js = bundle["studio.js"];
        if (js.type === "chunk") {
          // Keep spaces at the ends of lines in Vue Flow's multiline diagnostics escaped.
          js.code = js.code.replace(
            /} +(?=\n)/g,
            (value) => "}" + "\\x20".repeat(value.length - 1),
          );
          js.code = `/*!\n${notices.join("\n\n")}\n*/\n${js.code}`;
        }
      },
    },
  ],
  build: {
    rolldownOptions: {
      output: {
        entryFileNames: "studio.js",
        assetFileNames: "studio[extname]",
      },
    },
  },
});
