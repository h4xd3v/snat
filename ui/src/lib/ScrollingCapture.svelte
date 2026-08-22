<script lang="ts">
  /**
   * Captura de página completa (HU-04).
   *
   * La ventana se elige de una lista y no señalándola en un overlay, como en
   * HU-02 y HU-03: aquellos congelan el escritorio para recortar sobre una
   * imagen fija, y aquí hace falta justo lo contrario —la ventana viva, para
   * poder desplazarla.
   */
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
    <select bind:value={chosen} aria-label="Ventana a capturar">
      {#each windows as window (window.id)}
        <option value={window.id}>{labelOf(window)}</option>
      {/each}
    </select>

    <button type="button" class="primary" disabled={busy || chosen === null} onclick={run}>
      {busy ? 'Recorriendo…' : 'Capturar página'}
    </button>
    <button type="button" onclick={() => (open = false)}>Cancelar</button>

    <p class="hint">
      Snat recorre la ventana mandándole la rueda del ratón. Las aplicaciones que
      dibujan su propio desplazamiento —los navegadores basados en Chromium,
      entre ellas— no responden, y en ese caso se obtiene solo lo visible.
    </p>
  </div>
{:else}
  <button
    type="button"
    onclick={() => {
      open = true
      void refresh()
    }}
  >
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

  select {
    flex: 1;
    min-width: 16ch;
    max-width: 48ch;
    padding: var(--space-2);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  button {
    padding: var(--space-2) var(--space-3);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  button:hover:not(:disabled) {
    border-color: var(--snat-red);
  }

  .primary {
    background: var(--action);
    border-color: transparent;
    color: var(--snat-bone);
    font-weight: 600;
  }

  .primary:hover:not(:disabled) {
    background: var(--action-hover);
  }

  button:disabled {
    background: var(--surface-1);
    border-color: var(--line);
    color: var(--text-muted);
    cursor: not-allowed;
  }

  .hint {
    flex-basis: 100%;
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }
</style>
