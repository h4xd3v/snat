<script lang="ts">
  /**
   * Ventana principal de Snat.
   *
   * Tres vistas —capturar, presets, ajustes— y una capa de cuenta regresiva que
   * las tapa cuando hay un temporizador en marcha.
   */
  import Countdown from './lib/Countdown.svelte'
  import Editor from './lib/editor/Editor.svelte'
  import Library from './lib/Library.svelte'
  import MonitorMap from './lib/MonitorMap.svelte'
  import Panorama from './lib/Panorama.svelte'
  import Presets from './lib/Presets.svelte'
  import Recorder from './lib/Recorder.svelte'
  import ScrollingCapture from './lib/ScrollingCapture.svelte'
  import Preview from './lib/Preview.svelte'
  import Settings from './lib/Settings.svelte'
  import {
    captureDesktop,
    captureScreen,
    getConfig,
    listLogos,
    listMonitors,
    saveConfig,
    startRegionCapture,
    startWindowCapture,
    subscribe,
  } from './lib/ipc'
  import {
    toAppError,
    type AppError,
    type CaptureOutcome,
    type Config,
    type Logo,
    type MonitorInfo,
  } from './lib/types'

  type View = 'capture' | 'library' | 'presets' | 'settings'

  const VIEWS: { id: View; label: string }[] = [
    { id: 'capture', label: 'Capturar' },
    { id: 'library', label: 'Biblioteca' },
    { id: 'presets', label: 'Presets' },
    { id: 'settings', label: 'Ajustes' },
  ]

  let view = $state<View>('capture')
  let monitors = $state<MonitorInfo[]>([])
  let selectedId = $state<number | null>(null)
  let config = $state<Config | null>(null)
  let outcome = $state<CaptureOutcome | null>(null)
  let error = $state<AppError | null>(null)
  let busy = $state(false)
  /** `true` mientras el editor de anotaciones ocupa la ventana (HU-15). */
  let editing = $state(false)
  /**
   * Cuántas veces se ha cerrado el editor; la galería lo usa para releer (HU-35).
   *
   * Mientras se anota, las vistas de debajo **se quedan montadas y ocultas**,
   * no se desmontan. Es lo que hace que cerrar el editor devuelva al usuario a
   * la misma pestaña, la misma captura abierta y la misma búsqueda que dejó:
   * antes el editor sustituía toda la ventana, la galería se volvía a montar de
   * cero al volver y parecía que Snat lo mandaba a la portada.
   */
  let refresco = $state(0)

  /** Termina la edición y avisa a lo que estaba debajo de que releea. */
  function cierraElEditor() {
    editing = false
    refresco += 1
  }
  /** Segundos que quedan de temporizador, o `null` si no hay ninguno en marcha. */
  let countdown = $state<number | null>(null)

  const selected = $derived(monitors.find((m) => m.id === selectedId) ?? null)

  /**
   * Los logos guardados, para resolver la ruta del que usa la marca (HU-32).
   *
   * Se resuelve **aquí y una sola vez** porque lo necesitan dos pantallas —la
   * galería y el editor— y la lista es la misma. Con cada una pidiéndola por su
   * cuenta, abrir la biblioteca con sesenta miniaturas disparaba una consulta
   * por pantalla y las dos podían discrepar un instante.
   */
  let logos = $state<Logo[]>([])
  const logoDeLaMarca = $derived(
    config?.watermark.logo == null
      ? null
      : (logos.find((each) => each.name === config?.watermark.logo)?.path ?? null),
  )

  $effect(() => {
    // Se relee al cambiar de logo: uno recién subido no estaría en la lista.
    void config?.watermark.logo
    void listLogos()
      .then((lista) => (logos = lista))
      .catch(() => (logos = []))
  })

  $effect(() => {
    void load()

    // La bandeja y los atajos capturan sin pasar por esta ventana; los eventos
    // son la única forma de enterarse.
    const subscription = subscribe({
      onCapture: (result) => {
        outcome = result
        error = null
        countdown = null
        // Con el editor abierto, la pestaña no se toca (HU-35). Este mismo
        // evento lo emite «Guardar» del editor —exporta un archivo nuevo y el
        // backend lo anuncia como cualquier captura—, y cambiar aquí a
        // «Capturar» era lo que sacaba de la biblioteca a quien había abierto
        // el editor desde ella. Con el editor cerrado sí: la captura llegó de
        // un atajo o de la bandeja y el resultado es lo que hay que ver.
        if (!editing) view = 'capture'
        // La captura llegó de un atajo o de la bandeja; si el usuario pidió
        // editarlas, el editor es lo que tiene que encontrarse al mirar.
        //
        // Solo **abre**, nunca cierra. Antes ponía el valor del ajuste tal cual,
        // así que con «abrir el editor» desactivado una captura que llegara
        // mientras se estaba anotando cerraba el editor y se perdía lo hecho.
        // Cerrarlo es cosa del usuario, con su botón.
        if (config?.output.openEditor) editing = true
      },
      // Un atajo pidió abrir el editor con algo (HU-33): la imagen del
      // portapapeles o la última captura. Aquí no se consulta el ajuste de
      // «abrir el editor tras capturar», porque esto no es una captura: es una
      // orden directa del usuario, y desobedecerla por un ajuste que habla de
      // otra cosa sería desconcertante.
      onOpenEditor: (result) => {
        outcome = result
        error = null
        countdown = null
        // Igual que arriba: la pestaña de debajo se respeta si ya se estaba
        // anotando; el editor la tapa de todos modos.
        if (!editing) view = 'capture'
        editing = true
      },
      onFailure: (failure) => {
        error = failure
        countdown = null
      },
      onCountdown: (secondsLeft) => {
        countdown = secondsLeft > 0 ? secondsLeft : null
      },
      onCountdownCancelled: () => (countdown = null),
      onConfigChanged: (next) => (config = next),
      // La grabación puede arrancar o pararse desde otra ventana; la barra de
      // controles se entera por aquí.
      onRecording: () => {},
    })

    return () => {
      void subscription.then((unlisten) => unlisten.forEach((off) => off()))
    }
  })

  async function load() {
    try {
      ;[monitors, config] = await Promise.all([listMonitors(), getConfig()])
      selectedId ??= (monitors.find((m) => m.isPrimary) ?? monitors[0])?.id ?? null
      error = null
    } catch (failure) {
      error = toAppError(failure)
    }
  }

  /** Ejecuta una captura de la ventana principal y refleja su resultado. */
  async function capture(run: () => Promise<CaptureOutcome | null | void>) {
    busy = true
    try {
      const result = await run()
      // Los overlays no devuelven nada: su resultado llega luego por evento.
      if (result) {
        outcome = result
        // Igual que arriba: abrir sí, cerrar no.
        if (config?.output.openEditor) editing = true
      }
      error = null
    } catch (failure) {
      error = toAppError(failure)
    } finally {
      busy = false
      countdown = null
    }
  }

  /** Guarda la configuración y la adopta; si el backend la rechaza, no cambia nada. */
  async function commit(next: Config) {
    const previous = config
    config = next
    try {
      await saveConfig(next)
      error = null
    } catch (failure) {
      config = previous
      error = toAppError(failure)
    }
  }
</script>

{#if editing && outcome}
  <div class="shell editor-shell">
    <Editor
      {outcome}
      marca={config?.watermark ?? null}
      logo={logoDeLaMarca}
      onexported={(result) => {
        // Solo llega al **guardar**: el editor ya no avisa por aquí al copiar,
        // que era lo que sacaba al usuario al menú. Guardar sí termina la
        // edición, así que se adopta el resultado y se cierra.
        outcome = result
        cierraElEditor()
      }}
      onedition={(edits, edited) => {
        // La captura actual se entera de que ahora tiene —o ya no tiene— una
        // versión editada, para que la vista de resultado ofrezca «Copiar
        // editado» nada más cerrar el editor (HU-34).
        if (outcome) outcome = { ...outcome, edits, edited }
      }}
      onerror={(failure) => (error = failure)}
      onclose={cierraElEditor}
    />
  </div>

  {#if error}
    <div class="error floating" role="alert">
      <p class="headline">{error.message}</p>
      {#each error.causes as cause (cause)}
        <p class="cause">{cause}</p>
      {/each}
      <button type="button" onclick={() => (error = null)}>Descartar</button>
    </div>
  {/if}
{/if}

<!--
  Las vistas de siempre no se desmontan mientras el editor está delante: se
  esconden (HU-35). Ver `refresco`.
-->
<div class="shell" class:oculta={editing && outcome !== null}>
  <header>
    <div class="brand">
      <svg class="mark" viewBox="0 0 256 256" aria-hidden="true">
        <rect width="256" height="256" rx="56" fill="var(--surface-2)" />
        <path
          d="M 178 88 C 178 68, 154 56, 124 56 C 94 56, 74 70, 74 92 C 74 114, 96 123, 126 128
             C 156 133, 182 143, 182 167 C 182 189, 158 202, 128 202 C 98 202, 76 190, 73 170"
          fill="none"
          stroke="var(--snat-red)"
          stroke-width="24"
          stroke-linecap="round"
        />
      </svg>
      <h1>Snat</h1>
    </div>

    <nav>
      {#each VIEWS as item (item.id)}
        <button
          type="button"
          class="tab"
          class:active={view === item.id}
          aria-current={view === item.id ? 'page' : undefined}
          onclick={() => (view = item.id)}
        >
          {item.label}
        </button>
      {/each}
    </nav>
  </header>

  {#if error}
    <div class="error" role="alert">
      <p class="headline">{error.message}</p>
      {#each error.causes as cause (cause)}
        <p class="cause">{cause}</p>
      {/each}
      <button type="button" onclick={() => (error = null)}>Descartar</button>
    </div>
  {/if}

  {#if view === 'capture'}
    <section class="monitors">
      <div class="section-head">
        <p class="eyebrow">Escritorio</p>
        <button type="button" class="refresh" onclick={load}>Volver a detectar</button>
      </div>

      {#if monitors.length > 0}
        <MonitorMap {monitors} {selectedId} onselect={(id) => (selectedId = id)} />
      {:else}
        <p class="empty">Sin monitores detectados. Conecta una pantalla y vuelve a detectar.</p>
      {/if}

      <div class="actions">
        <button
          type="button"
          class="primary"
          disabled={busy || monitors.length === 0}
          onclick={() => capture(() => captureScreen(selectedId ?? undefined))}
        >
          {selected ? `Capturar ${selected.name}` : 'Capturar pantalla completa'}
        </button>
        <button
          type="button"
          disabled={busy}
          onclick={() => capture(startRegionCapture)}
        >
          Región…
        </button>
        <button
          type="button"
          disabled={busy}
          onclick={() => capture(startWindowCapture)}
        >
          Ventana…
        </button>
        {#if monitors.length > 1}
          <button type="button" disabled={busy} onclick={() => capture(captureDesktop)}>
            Todos los monitores
          </button>
        {/if}

        <ScrollingCapture
          oncapture={(result) => {
            outcome = result
            editing = config?.output.openEditor ?? false
          }}
          onerror={(failure) => (error = failure)}
        />

        <Panorama
          oncapture={(result) => {
            outcome = result
            editing = config?.output.openEditor ?? false
          }}
          onerror={(failure) => (error = failure)}
        />
      </div>

      {#if config && config.capture.delaySeconds > 0}
        <p class="delay-note data">Temporizador: {config.capture.delaySeconds} s</p>
      {/if}
    </section>

    <section class="record">
      <p class="eyebrow">Vídeo</p>
      <Recorder onerror={(failure) => (error = failure)} />
    </section>

    <section class="result">
      <div class="section-head">
        <p class="eyebrow">Última captura</p>
        {#if outcome}
          <button type="button" class="refresh" onclick={() => (editing = true)}>
            Anotar…
          </button>
        {/if}
      </div>
      {#if outcome}
        <Preview {outcome} onerror={(failure) => (error = failure)} />
      {:else}
        <div class="placeholder">
          <p>Todavía no has capturado nada.</p>
          <p class="hint">
            Usa los botones de arriba, un atajo global, o el icono de Snat en la bandeja
            del sistema sin abrir esta ventana.
          </p>
        </div>
      {/if}
    </section>
  {:else if view === 'library'}
    <section class="panel">
      <Library
        marca={config?.watermark ?? null}
        logo={logoDeLaMarca}
        {refresco}
        onerror={(failure) => (error = failure)}
        onedit={(result) => {
          // Anotar una captura vieja pasa por el mismo sitio que anotar una
          // recién hecha: se pone como la actual y se abre el editor.
          outcome = result
          editing = true
        }}
      />
    </section>
  {:else if view === 'presets'}
    <section class="panel">
      {#if config}
        <Presets {config} onchange={commit} />
      {/if}
    </section>
  {:else}
    <section class="panel">
      {#if config}
        <Settings {config} onchange={commit} />
      {/if}
    </section>
  {/if}
</div>

{#if countdown !== null}
  <Countdown secondsLeft={countdown} />
{/if}

<style>
  .shell {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    height: 100%;
    padding: var(--space-6) var(--space-8) var(--space-8);
    overflow-y: auto;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    align-items: center;
    justify-content: space-between;
  }

  .brand {
    display: flex;
    gap: var(--space-3);
    align-items: center;
  }

  .mark {
    width: 28px;
    height: 28px;
  }

  h1 {
    margin: 0;
    font-size: var(--text-lg);
    font-weight: 600;
    letter-spacing: -0.02em;
  }

  nav {
    display: flex;
    gap: var(--space-1);
  }

  .tab {
    position: relative;
    padding: var(--space-2) var(--space-3);
    background: none;
    border: none;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .tab:hover {
    color: var(--text-primary);
  }

  .tab.active {
    color: var(--text-primary);
  }

  /* Subrayado rojo en la pestaña activa: el rojo marca lo que está en juego. */
  .tab.active::after {
    content: '';
    position: absolute;
    right: var(--space-3);
    bottom: 0;
    left: var(--space-3);
    height: 2px;
    background: var(--snat-red);
  }

  .section-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-bottom: var(--space-3);
  }

  .record {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .monitors,
  .result,
  .panel {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .result {
    flex: 1;
    gap: var(--space-3);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }

  .actions button {
    padding: var(--space-3) var(--space-4);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-sm);
    transition:
      background-color 120ms ease,
      border-color 120ms ease;
  }

  .actions button:hover:not(:disabled) {
    border-color: var(--snat-red);
  }

  .actions .primary {
    background: var(--action);
    border-color: transparent;
    color: var(--snat-bone);
    font-weight: 600;
  }

  .actions .primary:hover:not(:disabled) {
    background: var(--action-hover);
  }

  .actions .primary:active:not(:disabled) {
    background: var(--action-press);
  }

  .actions button:disabled {
    background: var(--surface-1);
    border-color: var(--line);
    color: var(--text-muted);
    cursor: not-allowed;
  }

  .delay-note {
    margin: var(--space-3) 0 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .refresh {
    padding: 0;
    background: none;
    border: none;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .refresh:hover {
    color: var(--text-primary);
  }

  .error {
    padding: var(--space-3) var(--space-4);
    background: color-mix(in srgb, var(--snat-red) 12%, transparent);
    border-left: 3px solid var(--snat-red);
    border-radius: var(--radius);
  }

  .error .headline {
    margin: 0;
    font-weight: 600;
  }

  .error .cause {
    margin: var(--space-1) 0 0;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .error button {
    margin-top: var(--space-2);
    padding: 0;
    background: none;
    border: none;
    color: var(--snat-red-text);
    font-size: var(--text-sm);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  /* El editor necesita toda la ventana: sin cabecera y sin desplazamiento. */
  .editor-shell {
    padding: var(--space-4);
    overflow: hidden;
  }

  /*
   * Las vistas de debajo, mientras el editor está delante. `display: none` y
   * no `visibility`: siguen montadas con su estado —qué captura está abierta,
   * qué se buscaba, hasta dónde se había bajado—, pero no ocupan sitio ni
   * reciben el teclado, que es del editor.
   */
  .shell.oculta {
    display: none;
  }

  .error.floating {
    position: fixed;
    right: var(--space-4);
    bottom: var(--space-4);
    left: var(--space-4);
    background: var(--surface-2);
  }

  .empty,
  .placeholder {
    padding: var(--space-6);
    background: var(--surface-1);
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-lg);
    color: var(--text-secondary);
  }

  .placeholder {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    align-items: center;
    justify-content: center;
    flex: 1;
    text-align: center;
  }

  .placeholder p {
    margin: 0;
  }

  .placeholder .hint {
    max-width: 46ch;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }
</style>
