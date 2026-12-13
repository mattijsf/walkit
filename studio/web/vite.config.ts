// SPDX-License-Identifier: GPL-3.0-or-later
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    fs: {
      allow: ["..", "../.."],
    },
  },
  optimizeDeps: {
    exclude: ["walkit_studio"],
  },
  build: {
    target: "es2022",
    emptyOutDir: true,
  },
});
