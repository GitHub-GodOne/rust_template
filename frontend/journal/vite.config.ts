import { defineConfig, loadEnv } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig(({ mode }) => {
  const backend =
    loadEnv(mode, ".", "JOURNAL_").JOURNAL_BACKEND || "http://127.0.0.1:5160";
  const proxy = { "/api": backend, "/feed.xml": backend };
  return {
    plugins: [react(), tailwindcss()],
    server: { proxy },
    preview: { proxy },
  };
});
