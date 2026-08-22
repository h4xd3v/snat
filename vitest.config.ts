import { defineConfig } from 'vitest/config'

/**
 * Configuración de las pruebas del frontend.
 *
 * Va aparte de `vite.config.ts` a propósito: aquella fija `root: 'ui'` y monta
 * el plugin de Svelte para servir la aplicación, y nada de eso hace falta para
 * ejecutar funciones puras. Lo que se prueba aquí es el modelo del editor
 * (`ui/src/lib/editor/model.ts`), que no toca el DOM; por eso el entorno es
 * Node y no jsdom, que tardaría más sin aportar nada.
 */
export default defineConfig({
  test: {
    include: ['ui/src/**/*.test.ts'],
    environment: 'node',
  },
})
