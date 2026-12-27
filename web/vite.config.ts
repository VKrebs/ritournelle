import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  build: {
    // The server will refuse inline scripts and `data:` files, so every file stays a file.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
});
