import { resolve } from 'node:path'

import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

// Tauri lo define cuando se desarrolla contra un dispositivo en red.
const host = process.env.TAURI_DEV_HOST

export default defineConfig({
  root: 'ui',
  plugins: [svelte()],

  // Tauri ya imprime sus propios errores; que Vite no los borre de la consola.
  clearScreen: false,

  server: {
    port: 1420,
    // Si el puerto está ocupado hay que fallar, no saltar a otro: `devUrl` en
    // tauri.conf.json apunta a 1420 y quedaría mirando a la nada.
    strictPort: true,
    host: host ?? false,
    hmr: host ? { protocol: 'ws', host, port: 1421 } : undefined,
    watch: {
      ignored: ['**/src-tauri/**', '**/target/**'],
    },
  },

  build: {
    outDir: 'dist',
    emptyOutDir: true,
    rollupOptions: {
      // El overlay y el lápiz de pantalla son páginas aparte: se abren en sus
      // propias ventanas y no deben arrastrar el bundle de la interfaz
      // principal.
      input: {
        main: resolve(import.meta.dirname, 'ui/index.html'),
        overlay: resolve(import.meta.dirname, 'ui/overlay.html'),
        draw: resolve(import.meta.dirname, 'ui/draw.html'),
      },
    },
    // WebView2 es Chromium permanentemente actualizado; no hace falta
    // transpilar para navegadores antiguos.
    target: 'chrome120',
    sourcemap: Boolean(process.env.TAURI_ENV_DEBUG),
    // `true` deja elegir al minificador que trae el propio empaquetador. Nombrar
    // aquí «esbuild» rompía la compilación: Vite 8 va sobre Rolldown y ese
    // minificador vendría en un paquete que no está entre las dependencias.
    minify: !process.env.TAURI_ENV_DEBUG,
  },
})
