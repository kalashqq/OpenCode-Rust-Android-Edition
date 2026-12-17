import { defineConfig } from "vite"
import solid from "vite-plugin-solid"
export default defineConfig({
  plugins: [solid()],
  build: { target: "chrome90", modulePreload: { polyfill: false }, reportCompressedSize: false },
})
