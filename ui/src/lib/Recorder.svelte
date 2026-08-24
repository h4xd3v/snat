<script lang="ts">
  /**
   * Controles de grabación de pantalla (HU-08).
   *
   * El cronómetro se pide al backend cada segundo en vez de contarse aquí: es
   * el backend quien sabe cuánto tiempo se ha pausado, y dos relojes separados
   * acabarían discrepando en cuanto uno de los dos se retrasara.
   */
  import {
    encoderReady,
    exportGif,
    openScreenDraw,
    exportWebm,
    trimRecording,
    pauseRecording,
    resumeRecording,
    recordingStatus,
    revealInExplorer,
    startRecording,
    stopRecording,
  } from './ipc'
  import { toAppError, type AppError, type FinishedRecording, type RecordingStatus } from './types'

  interface Props {
    /** Índice del monitor a grabar; `undefined` graba el primario. */
    monitorIndex?: number
    onerror: (error: AppError) => void
  }

  let { monitorIndex, onerror }: Props = $props()

  let status = $state<RecordingStatus | null>(null)
  let finished = $state<FinishedRecording | null>(null)
  let busy = $state(false)
  /** `false` mientras FFmpeg no esté descargado. */
  let ready = $state(true)
  /**
   * Formatos a los que se puede convertir una grabación terminada.
   *
   * En una tabla y no en dos botones escritos a mano: los dos hacen lo mismo
   * salvo a quién llaman, y duplicarlo garantiza que uno se quede atrás.
   */
  const FORMATS = [
    {
      id: 'gif' as const,
      label: 'Hacer GIF',
      hint: 'Convierte la grabación en un GIF que se puede pegar en un chat',
      run: exportGif,
    },
    {
      id: 'webm' as const,
      label: 'Hacer WebM',
      hint: 'Convierte la grabación en un WebM para incrustar en una página',
      run: exportWebm,
    },
  ]

  /** Ruta de cada conversión ya hecha, o `null` si aún no se pidió. */
  let converted = $state<Record<'gif' | 'webm', string | null>>({ gif: null, webm: null })
  /** Qué formato se está convirtiendo ahora mismo, si alguno. */
  let converting = $state<'gif' | 'webm' | null>(null)

  // --- Línea de tiempo (HU-12) ---

  /** Principio y final del tramo elegido, en segundos. */
  let from = $state(0)
  let to = $state(0)
  /** Ruta del último recorte, para poder ir a verlo. */
  let trimmed = $state<string | null>(null)
  let trimming = $state(false)

  /** El tramo elegido tiene que tener algo dentro para poder hacer nada con él. */
  const spanIsUsable = $derived(to - from >= 0.5)

  /**
   * Recorta o corta, según lo que se pida.
   *
   * El original no se toca: el resultado sale al lado, así que equivocarse de
   * tramo no cuesta la grabación.
   */
  async function trim(remove: boolean) {
    if (finished === null || !spanIsUsable) return

    trimming = true
    try {
      trimmed = await trimRecording(finished.path, from, to, remove)
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      trimming = false
    }
  }

  async function convert(format: (typeof FORMATS)[number]) {
    if (finished === null) return

    converting = format.id
    try {
      converted[format.id] = await format.run(finished.path)
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      converting = null
    }
  }

  const recording = $derived(status?.state === 'recording')
  const paused = $derived(status?.state === 'paused')
  const active = $derived(status !== null)

  $effect(() => {
    void encoderReady()
      .then((available) => (ready = available))
      .catch(() => (ready = true))

    // Puede haber una grabación en marcha lanzada desde otra ventana.
    void recordingStatus()
      .then((current) => (status = current))
      .catch(() => {})
  })

  $effect(() => {
    if (!active) return

    // Un segundo es la resolución del contador; pedirlo más a menudo no
    // cambiaría lo que se ve.
    const timer = setInterval(() => {
      void recordingStatus()
        .then((current) => (status = current))
        .catch(() => {})
    }, 1000)

    return () => clearInterval(timer)
  })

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
    finished = null
    // Las conversiones son de la grabación anterior; conservarlas ofrecería
    // «ver en la carpeta» de un archivo que no tiene nada que ver con esta.
    converted = { gif: null, webm: null }
    void run(async () => {
      status = await startRecording(monitorIndex)
    })
  }

  function finish() {
    void run(async () => {
      finished = await stopRecording()
      // De partida se elige el vídeo entero: mover un extremo es más natural
      // que tener que crear la selección desde cero.
      from = 0
      to = finished?.duration ?? 0
      trimmed = null
      status = null
    })
  }

  function sizeOf(bytes: number): string {
    const mb = bytes / 1024 / 1024
    return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(bytes / 1024)} KB`
  }

  function lengthOf(seconds: number): string {
    const total = Math.round(seconds)
    return `${String(Math.floor(total / 60)).padStart(2, '0')}:${String(total % 60).padStart(2, '0')}`
  }
</script>

<div class="recorder">
  {#if active && status}
    <div class="live" class:paused>
      <span class="dot" aria-hidden="true"></span>
      <span class="clock data">{status.elapsed}</span>
      <span class="size data">{status.width} × {status.height}</span>
    </div>

    <div class="controls">
      {#if recording}
        <button type="button" disabled={busy} onclick={() => run(async () => (status = await pauseRecording()))}>
          Pausar
        </button>
      {:else}
        <button type="button" disabled={busy} onclick={() => run(async () => (status = await resumeRecording()))}>
          Reanudar
        </button>
      {/if}
      <button type="button" class="stop" disabled={busy} onclick={finish}>Detener</button>
    </div>
  {:else}
    <button type="button" class="start" disabled={busy} onclick={begin}>
      {busy ? 'Preparando…' : 'Grabar pantalla'}
    </button>

    {#if !ready}
      <p class="hint">
        La primera grabación descargará FFmpeg (unos 80 MB); a partir de ahí
        arranca al instante.
      </p>
    {/if}
  {/if}

    <button
    type="button"
    class="link draw"
    title="Dibuja sobre la pantalla mientras grabas; el trazo se desvanece solo (HU-13)"
    onclick={() => run(() => openScreenDraw())}
  >
    Dibujar en pantalla
  </button>

  {#if finished}
    <p class="done">
      Grabado <span class="data">{lengthOf(finished.duration)}</span> ·
      <span class="data">{sizeOf(finished.bytes)}</span>
      <button type="button" class="link" onclick={() => run(() => revealInExplorer(finished!.path))}>
        Ver en la carpeta
      </button>
      {#each FORMATS as format (format.id)}
        {@const hecho = converted[format.id]}
        {#if hecho === null}
          <button
            type="button"
            class="link"
            disabled={converting !== null}
            title={format.hint}
            onclick={() => convert(format)}
          >
            {converting === format.id ? 'Convirtiendo…' : format.label}
          </button>
        {:else}
          <button type="button" class="link" onclick={() => run(() => revealInExplorer(hecho))}>
            {format.id.toUpperCase()} listo — ver en la carpeta
          </button>
        {/if}
      {/each}
    </p>

    <div class="timeline">
      <label>
        <span>Desde <span class="data">{lengthOf(from)}</span></span>
        <input
          type="range"
          min="0"
          max={finished.duration}
          step="0.1"
          value={from}
          oninput={(e) => {
            from = Math.min(Number(e.currentTarget.value), to)
          }}
        />
      </label>
      <label>
        <span>Hasta <span class="data">{lengthOf(to)}</span></span>
        <input
          type="range"
          min="0"
          max={finished.duration}
          step="0.1"
          value={to}
          oninput={(e) => {
            to = Math.max(Number(e.currentTarget.value), from)
          }}
        />
      </label>

      <div class="trim-actions">
        <button
          type="button"
          class="link"
          disabled={trimming || !spanIsUsable}
          title="Se queda con el tramo elegido y descarta el resto, sin recodificar"
          onclick={() => trim(false)}
        >
          {trimming ? 'Recortando…' : 'Quedarme con el tramo'}
        </button>
        <button
          type="button"
          class="link"
          disabled={trimming || !spanIsUsable}
          title="Quita el tramo elegido y pega lo que queda a los lados"
          onclick={() => trim(true)}
        >
          Quitar el tramo
        </button>
        {#if trimmed}
          {@const hecho = trimmed}
          <button type="button" class="link" onclick={() => run(() => revealInExplorer(hecho))}>
            Recorte listo — ver en la carpeta
          </button>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .draw {
    align-self: flex-start;
  }

  .timeline {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-3);
    background: var(--surface-1);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }

  .timeline label {
    display: grid;
    grid-template-columns: 12ch 1fr;
    gap: var(--space-2);
    align-items: center;
    color: var(--text-secondary);
    font-size: var(--text-xs);
  }

  .timeline input {
    width: 100%;
    accent-color: var(--snat-red);
  }

  .trim-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  .recorder {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
  }

  .live {
    display: flex;
    gap: var(--space-3);
    align-items: center;
    padding: var(--space-2) var(--space-3);
    background: color-mix(in srgb, var(--snat-red) 14%, transparent);
    border: 1px solid var(--snat-red);
    border-radius: var(--radius);
  }

  /* El punto late mientras se graba y se queda quieto en pausa: se distingue
     de un vistazo sin leer nada. */
  .dot {
    width: 10px;
    height: 10px;
    background: var(--snat-red);
    border-radius: 50%;
    animation: pulse 1.6s ease-in-out infinite;
  }

  .live.paused .dot {
    background: var(--text-muted);
    animation: none;
  }

  @keyframes pulse {
    50% {
      opacity: 0.25;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .dot {
      animation: none;
    }
  }

  .clock {
    font-size: var(--text-lg);
    font-variant-numeric: tabular-nums;
  }

  .size {
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .controls {
    display: flex;
    gap: var(--space-2);
  }

  button {
    padding: var(--space-2) var(--space-4);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  button:hover:not(:disabled) {
    border-color: var(--snat-red);
  }

  .start,
  .stop {
    background: var(--action);
    border-color: transparent;
    color: var(--snat-bone);
    font-weight: 600;
  }

  .start:hover:not(:disabled),
  .stop:hover:not(:disabled) {
    background: var(--action-hover);
  }

  button:disabled {
    background: var(--surface-1);
    border-color: var(--line);
    color: var(--text-muted);
    cursor: not-allowed;
  }

  .hint,
  .done {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .done {
    display: flex;
    gap: var(--space-2);
    align-items: baseline;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .link {
    padding: 0;
    background: none;
    border: none;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
</style>
