<script lang="ts">
  /**
   * Captura panorámica manual (HU-05).
   *
   * A diferencia de «Página completa…», aquí desplaza el usuario. Por eso
   * funciona también en las aplicaciones que ignoran la rueda sintética —los
   * navegadores basados en Chromium, entre ellas— donde HU-04 se queda en un
   * solo fotograma.
   *
   * Mientras la sesión está abierta se pide un fotograma cada poco. Se puede
   * preguntar sin miedo: los que no aportan nada se descartan solos, así que el
   * usuario solo tiene que desplazar a su ritmo y pulsar «Terminar».
   */
  import Icono from './icons/Icono.svelte'
  import {
    cancelPanorama,
    finishPanorama,
    listWindows,
    panoramaStep,
    panoramaUndo,
    startPanorama,
  } from './ipc'
  import {
    toAppError,
    type AppError,
    type CaptureOutcome,
    type PanoramaStatus,
    type WindowInfo,
  } from './types'

  interface Props {
    oncapture: (outcome: CaptureOutcome) => void
    onerror: (error: AppError) => void
  }

  let { oncapture, onerror }: Props = $props()

  let windows = $state<WindowInfo[]>([])
  let chosen = $state<number | null>(null)
  let status = $state<PanoramaStatus | null>(null)
  let picking = $state(false)
  let busy = $state(false)

  const active = $derived(status !== null)

  $effect(() => {
    if (!active) return

    // Medio segundo es más rápido de lo que nadie desplaza a mano y más lento
    // que el coste de una captura de ventana.
    const timer = setInterval(() => {
      void panoramaStep()
        .then((current) => (status = current))
        .catch(() => {})
    }, 500)

    return () => clearInterval(timer)
  })

  async function refresh() {
    try {
      windows = await listWindows()
      chosen ??= windows[0]?.id ?? null
    } catch (failure) {
      onerror(toAppError(failure))
    }
  }

  async function run(action: () => Promise<unknown>) {
    busy = true
    try {
      await action()
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      busy = false
    }
  }

  function begin() {
    if (chosen === null) return
    void run(async () => {
      status = await startPanorama(chosen!)
      picking = false
    })
  }

  function finish() {
    void run(async () => {
      const outcome = await finishPanorama()
      status = null
      oncapture(outcome)
    })
  }

  function labelOf(window: WindowInfo): string {
    const title = window.title.trim()
    return title === '' ? window.appName : `${title} — ${window.appName}`
  }
</script>

{#if active && status}
  <div class="live">
    <div class="progress">
      <span class="count data">{status.frames}</span>
      <span class="unit">fotogramas</span>
      {#if status.last === 'jumped'}
        <span class="warn">El contenido saltó; desplaza menos de golpe.</span>
      {:else if !status.tracking}
        <span class="hint">Desplaza la ventana para empezar a seguirla.</span>
      {:else}
        <span class="hint">Sigue desplazando; Snat va uniendo.</span>
      {/if}
    </div>

    <div class="controls">
      <button
        type="button"
        disabled={busy || status.frames < 3}
        title="Quita el último fotograma sin empezar de cero"
        class="btn btn-compacto"
        onclick={() => run(async () => (status = await panoramaUndo()))}
      >
        <Icono nombre="deshacer" />
        Quitar el último
      </button>
      <button
        type="button"
        disabled={busy}
        onclick={() =>
          run(async () => {
            await cancelPanorama()
            status = null
          })}
        class="btn btn-compacto"
      >
        <Icono nombre="cerrar" />
        Cancelar
      </button>
      <button
        type="button"
        class="btn btn-primario btn-compacto"
        disabled={busy}
        onclick={finish}
      >
        <Icono nombre="hecho" />
        {busy ? 'Uniendo…' : 'Terminar'}
      </button>
    </div>
  </div>
{:else if picking}
  <div class="picker">
    <select class="campo" bind:value={chosen} aria-label="Ventana de la panorámica">
      {#each windows as window (window.id)}
        <option value={window.id}>{labelOf(window)}</option>
      {/each}
    </select>
    <button
      type="button"
      class="btn btn-primario btn-compacto"
      disabled={busy || chosen === null}
      onclick={begin}
    >
      <Icono nombre="panoramica" />
      Empezar
    </button>
    <button type="button" class="btn btn-compacto" onclick={() => (picking = false)}>
      <Icono nombre="cerrar" />
      Cancelar
    </button>

    <p class="hint wide">
      Tú desplazas y Snat va uniendo. Funciona donde «Página completa…» no llega,
      como en los navegadores basados en Chromium.
    </p>
  </div>
{:else}
  <button
    type="button"
    class="btn"
    onclick={() => {
      picking = true
      void refresh()
    }}
  >
    <Icono nombre="panoramica" />
    Panorámica…
  </button>
{/if}

<style>
  .live,
  .picker {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
    width: 100%;
  }

  .live {
    padding: var(--space-2) var(--space-3);
    background: color-mix(in srgb, var(--snat-red) 12%, transparent);
    border: 1px solid var(--snat-red);
    border-radius: var(--radius);
  }

  .progress {
    display: flex;
    gap: var(--space-2);
    align-items: baseline;
    flex: 1;
  }

  .count {
    font-size: var(--text-lg);
    font-variant-numeric: tabular-nums;
  }

  .unit {
    color: var(--text-secondary);
    font-size: var(--text-xs);
  }

  .controls {
    display: flex;
    gap: var(--space-2);
  }

  /* El aspecto del campo lo pone `.campo`; aquí solo cuánto sitio ocupa en la fila. */
  select {
    flex: 1;
    min-width: 16ch;
    max-width: 48ch;
  }

  .hint {
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .hint.wide {
    flex-basis: 100%;
    margin: 0;
  }

  .warn {
    color: var(--snat-red-text);
    font-size: var(--text-xs);
  }
</style>
