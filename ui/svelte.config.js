import { vitePreprocess } from '@sveltejs/vite-plugin-svelte'

// Vive junto a `index.html` porque vite-plugin-svelte lo busca en la raíz de
// Vite (`ui/`), no en la del repositorio.
export default {
  preprocess: vitePreprocess(),
}
