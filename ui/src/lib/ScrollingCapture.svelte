<script lang="ts">
  /**
   * Captura de página completa (HU-04).
   *
   * La ventana se elige de una lista y no señalándola en un overlay, como en
   * HU-02 y HU-03: aquellos congelan el escritorio para recortar sobre una
   * imagen fija, y aquí hace falta justo lo contrario —la ventana viva, para
   * poder desplazarla.
   */
  import Icono from './icons/Icono.svelte'
  import { captureScrolling, listWindows } from './ipc'
  import { toAppError, type AppError, type CaptureOutcome, type WindowInfo } from './types'

  interface Props {
    oncapture: (outcome: CaptureOutcome) => void
    onerror: (error: AppError) => void
  }

  let { oncapture, onerror }: Props = $props()

  let windows = $state<WindowInfo[]>([])
  let chosen = $state<number | null>(null)
  let busy = $state(false)
  let open = $state(false)

  async function refresh() {
    try {
      windows = await listWindows()
      chosen ??= windows[0]?.id ?? null
    } catch (failure) {
      onerror(toAppError(failure))
    }
  }

  async function run() {
    if (chosen === null) return

    busy = true
    try {
      const outcome = await captureScrolling(chosen)
      if (outcome) oncapture(outcome)
      open = false
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      busy = false
    }
  }

  /** Etiqueta de una ventana: el título, o la aplicación si no lo tiene. */
  function labelOf(window: WindowInfo): string {
    const title = window.title.trim()
    return title === '' ? window.appName : `${title} — ${window.appName}`
  }
</script>

{#if open}
  <div class="picker">
    <select class="campo" bind:value={chosen} aria-label="Ventana a capturar">
      {#each windows as window (window.id)}
        <option value={window.id}>{labelOf(window)}</option>
      {/each}
    </select>

    <button
      type="button"
      class="btn btn-primario btn-compacto"
      disabled={busy || chosen === null}
      onclick={run}
    >
      <Icono nombre="pagina-completa" />
      {busy ? 'Recorriendo…' : 'Capturar página'}
    </button>
    <button type="button" class="btn btn-compacto" onclick={() => (open = false)}>
      <Icono nombre="cerrar" />
      Cancelar
    </button>

    <p class="hint">
      Snat recorre la ventana mandándole la rueda del ratón. Las aplicaciones que
      dibujan su propio desplazamiento —los navegadores basados en Chromium,
      entre ellas— no responden, y en ese caso se obtiene solo lo visible.
    </p>
  </div>
{:else}
  <button
    type="button"
    class="btn"
    onclick={() => {
      open = true
      void refresh()
    }}
  >
    <Icono nombre="pagina-completa" />
    Página completa…
  </button>
{/if}

<style>
  .picker {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
    width: 100%;
  }

  /* El aspecto del campo lo pone `.campo`; aquí solo cuánto sitio ocupa en la fila. */
  select {
    flex: 1;
    min-width: 16ch;
    max-width: 48ch;
  }

  .hint {
    flex-basis: 100%;
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }
</style>
