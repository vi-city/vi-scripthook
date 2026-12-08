import { defineConfig } from "vite";

export default defineConfig({
  // The built pages are loaded from inside the exe, where there is no site root to count from.
  base: "./",
  server: { port: 5173, strictPort: true },
  build: { target: "es2022", chunkSizeWarningLimit: 6000 },
});
