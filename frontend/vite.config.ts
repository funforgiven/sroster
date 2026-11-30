import { fileURLToPath, URL } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const backend = process.env.SROSTER_API_ORIGIN ?? "http://127.0.0.1:8001";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  server: {
    host: "localhost",
    port: 8000,
    strictPort: true,
    // Editors and formatters can issue several writes for one saved module.
    watch: { awaitWriteFinish: { stabilityThreshold: 180, pollInterval: 30 } },
    proxy: {
      "/api": { target: backend, ws: true },
      "/auth": { target: backend },
      "/healthz": { target: backend },
    },
  },
});
