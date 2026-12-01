import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

// Tauri expects a fixed dev port and serves the built files itself.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: { target: "es2022", sourcemap: false },
  test: {
    environment: "jsdom",
    globals: false,
    setupFiles: ["src/test/setup.ts"],
    // CSS is skipped in tests, except the stylesheet whose contrast is checked.
    css: { include: [/src\/ui\/ui\.css/] },
    // This package's ESM files import each other without extensions, which
    // Node refuses; letting Vite transform it resolves them as the build does.
    server: { deps: { inline: ["@material/material-color-utilities"] } },
  },
});
