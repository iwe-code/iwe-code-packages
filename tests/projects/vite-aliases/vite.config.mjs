import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
const dir = (name) => fileURLToPath(new URL(name, import.meta.url));
export default defineConfig({
  resolve: {alias: {'@only': dir('./runtime'), '@collision': dir('./runtime'), '@shared': dir('./typed')}},
  build: {lib: {entry: dir('./entry.ts'), formats: ['es'], fileName: 'probe'}},
});
