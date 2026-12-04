import { defineConfig } from "vite";

// The build is committed to ../assets/dashboard and embedded in the binary.
export default defineConfig({
  build: {
    outDir: "../assets/dashboard",
    emptyOutDir: true,
  },
});
