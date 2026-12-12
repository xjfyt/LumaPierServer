import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { gzipSync } from "node:zlib";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// Served under /_admin/ inside the single binary; build output is embedded
// into the Rust binary via rust-embed (resources/admin).
export default defineConfig(({ mode }) => ({
  base: mode === "connect" ? "/webclient/ui/" : "/_admin/",
  plugins: [
    react(),
    tailwindcss(),
    {
      name: "lumapier-compressed-assets",
      apply: "build",
      enforce: "post",
      writeBundle({ dir }, bundle) {
        // Vite resolves preload references after generateBundle. Compress only the final bytes.
        if (!dir) return;
        for (const name of Object.keys(bundle)) {
          if (!/^assets\/[^/]+-[a-zA-Z0-9_-]{8}\.(js|css)$/.test(name)) continue;
          const file = join(dir, name);
          writeFileSync(file + ".gz", gzipSync(readFileSync(file), { level: 9 }));
        }
      },
    },
  ],
  build: {
    rollupOptions: { input: mode === "connect" ? "connect.html" : "index.html" },
    outDir: mode === "connect" ? "../resources/admin/connect" : "../resources/admin",
    emptyOutDir: true,
  },
  server: {
    proxy: {
      "/api": "http://127.0.0.1:21114",
    },
  },
}));
