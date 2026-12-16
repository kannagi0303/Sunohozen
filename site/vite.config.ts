import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";

function contentVersion(path: string) {
  return createHash("sha256").update(readFileSync(path)).digest("hex").slice(0, 12);
}

function cacheBustStaticAssets() {
  return {
    name: "cache-bust-static-assets",
    apply: "build" as const,
    closeBundle() {
      const outputRoot = resolve(import.meta.dirname, "template");
      const htmlPath = resolve(outputRoot, "index.html");
      const jsVersion = contentVersion(resolve(outputRoot, "assets/app.js"));
      const cssVersion = contentVersion(resolve(outputRoot, "assets/app.css"));
      const html = readFileSync(htmlPath, "utf8")
        .replace("./assets/app.js", `./assets/app.js?v=${jsVersion}`)
        .replace("./assets/app.css", `./assets/app.css?v=${cssVersion}`);
      writeFileSync(htmlPath, html, "utf8");
    },
  };
}

export default defineConfig({
  base: "./",
  plugins: [vue(), cacheBustStaticAssets()],
  build: {
    outDir: "template",
    emptyOutDir: true,
    target: "es2022",
    rollupOptions: {
      output: {
        entryFileNames: "assets/app.js",
        chunkFileNames: "assets/chunk-[name].js",
        assetFileNames: (assetInfo) =>
          assetInfo.names?.some((name) => name.endsWith(".css"))
            ? "assets/app.css"
            : "assets/[name][extname]",
      },
    },
  },
});
