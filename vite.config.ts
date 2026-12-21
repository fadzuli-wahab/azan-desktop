import { defineConfig } from "vite";
import pkg from "./package.json";

export default defineConfig({
  clearScreen: false,
  define: { __APP_VERSION__: JSON.stringify(pkg.version) },
  server: { port: 1420, strictPort: true },
  build: { target: "es2021" },
});
