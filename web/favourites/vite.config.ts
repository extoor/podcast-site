// One plain script for the page, as the site's other modules: `window.Favourites`.
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { readFileSync } from "node:fs";
import { defineConfig } from "vite";

// what of others is in the script: their licenses ask to be named
const LICENSES = `/*! With Svelte's runtime, MIT License, ${readFileSync(new URL("node_modules/svelte/LICENSE.md", import.meta.url), "utf8").match(/^Copyright.*$/m)?.[0]} */`;

const { version } = JSON.parse(readFileSync(new URL("package.json", import.meta.url), "utf8"));

export default defineConfig({
  plugins: [svelte({ compilerOptions: { css: "external", runes: true } })],
  define: { __VERSION__: JSON.stringify(version) },
  build: {
    target: "es2023",
    rolldownOptions: { output: { postBanner: LICENSES } },
    lib: {
      entry: "src/main.ts",
      name: "Favourites",
      formats: ["iife"],
      fileName: () => "favourites.js",
    },
  },
});
