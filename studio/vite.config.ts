import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import { readFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

const notices = [
  "vue",
  "@lucide/vue",
  "@xyflow/vue",
  "@xyflow/system",
  "@codemirror/commands",
  "@codemirror/language",
  "@codemirror/search",
  "@codemirror/state",
  "@codemirror/view",
  "@lezer/common",
  "@lezer/highlight",
  "@lezer/lr",
  "crelt",
  "style-mod",
  "w3c-keyname",
].map((pkg) => readFileSync(`node_modules/${pkg}/LICENSE`, "utf8").trim());

export default defineConfig({
  plugins: [
    vue(),
    {
      name: "studio-notices",
      generateBundle(_, bundle) {
        const tiny = "node_modules/@mermaid-js/tiny/";
        const mermaidNotices = ["LICENSE", "THIRD_PARTY_NOTICES"]
          .map((file) => readFileSync(tiny + file, "utf8"))
          .join("\n");
        const script = readFileSync(tiny + "dist/mermaid.tiny.js");
        this.emitFile({
          type: "asset",
          fileName: "mermaid.js.gz",
          source: gzipSync(
            Buffer.concat([
              Buffer.from(
                "/*!\n" + mermaidNotices.replaceAll("*/", "* /") + "\n*/\n",
              ),
              script,
            ]),
          ),
        });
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
