import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import { folderIcons } from "./scripts/folder-icons.mjs";
import { pdfAssets } from "./scripts/pdf-assets.mjs";

// Tauri expects a fixed dev port and serves the built files itself.
export default defineConfig({
  // The folder icon catalogs come from the icon packages, checked and turned
  // into plain data at build time (scripts/folder-icons.mjs); the PDF
  // reader's data files are served from the app (scripts/pdf-assets.mjs).
  plugins: [react(), folderIcons(), pdfAssets()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "es2022",
    sourcemap: false,
    // Two pages: the app, and the hidden frame Mermaid draws in
    // (src/code/mermaidFrame.ts), which needs a window of its own.
    rollupOptions: { input: { main: "index.html", mermaid: "mermaid-frame.html" } },
  },
  test: {
    environment: "jsdom",
    globals: false,
    setupFiles: ["src/test/setup.ts"],
    // CSS is skipped in tests, except the stylesheets whose rules are checked.
    css: { include: [/src\/ui\/ui\.css/, /src\/styles\.css/, /src\/brand\/brand\.css/, /src\/pdf\/reader\.css/, /pdfjs-dist\/web\/pdf_viewer\.css/] },
    // This package's ESM files import each other without extensions, which
    // Node refuses; letting Vite transform it resolves them as the build does.
    server: { deps: { inline: ["@material/material-color-utilities"] } },
  },
});
