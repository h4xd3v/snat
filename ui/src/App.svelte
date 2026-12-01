<script lang="ts">
  /**
   * Ventana principal de Snat.
   *
   * Tres vistas —capturar, presets, ajustes— y una capa de cuenta regresiva que
   * las tapa cuando hay un temporizador en marcha.
   */
  import { getVersion } from '@tauri-apps/api/app'

  import Countdown from './lib/Countdown.svelte'
  import Editor from './lib/editor/Editor.svelte'
  import Icono from './lib/icons/Icono.svelte'
  import Nerd from './lib/icons/Nerd.svelte'
  import Sprite from './lib/icons/SpriteGenerado.svelte'
  import type { NombreDeIcono } from './lib/icons/nombres.generated'
  import Codigo from './lib/codigo/Codigo.svelte'
  import { leeFragmento, type Fragmento } from './lib/codigo/fragmento'
  import Library from './lib/Library.svelte'
  import MenuBuscable from './lib/MenuBuscable.svelte'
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
    listWorkspaces,
    saveConfig,
    setActiveWorkspace,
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
    type Workspace,
  } from './lib/types'

  type View = 'capture' | 'library' | 'codigo' | 'presets' | 'settings'

  /**
   * Las pestañas en el orden del trabajo: hacer, guardar, configurar.
   *
   * Capturar y Código son las dos formas de **producir** una imagen, así que
   * van juntas; Biblioteca es donde acaban las dos; Presets y Ajustes
   * configuran. Código se añadió detrás de Biblioteca —era el hueco— y dejaba
   * a las dos que crean separadas por la que archiva.
   */
  const VIEWS: { id: View; label: string; icono: NombreDeIcono }[] = [
    { id: 'capture', label: 'Capturar', icono: 'capturar' },
    { id: 'codigo', label: 'Código', icono: 'codigo' },
    { id: 'library', label: 'Biblioteca', icono: 'biblioteca' },
    { id: 'presets', label: 'Presets', icono: 'presets' },
    { id: 'settings', label: 'Ajustes', icono: 'ajustes' },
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
  /**
   * El fragmento que la pantalla de código tiene abierto (HU-39).
   *
   * Vive aquí y no dentro de la pantalla porque quien lo elige es la galería:
   * pulsar «Editar código» en una ficha tiene que llevar a la pestaña de código
   * con ese fragmento puesto.
   */
  let fragmentoDeCodigo = $state<Fragmento | null>(null)
  /** La imagen de la biblioteca que se está reescribiendo, si es que alguna. */
  let codigoDe = $state<number | null>(null)

  /** Abre la pantalla de código con el fragmento de una imagen de la galería. */
  function editaElCodigo(id: number, snippet: string) {
    const leido = leeFragmento(snippet)
    if (leido === null) {
      error = {
        kind: 'library',
        message: 'el código guardado de esa imagen no se puede leer',
        causes: [],
      }
      return
    }

    fragmentoDeCodigo = leido
    codigoDe = id
    view = 'codigo'
  }

  /** Termina la edición y avisa a lo que estaba debajo de que releea. */
  function cierraElEditor() {
    editing = false
    refresco += 1
  }
  /** Segundos que quedan de temporizador, o `null` si no hay ninguno en marcha. */
  let countdown = $state<number | null>(null)

  /**
   * Los espacios de trabajo y cuál está activo (HU-31).
   *
   * Viven aquí y no en la galería porque el espacio activo no es un filtro de
   * la biblioteca: es **dónde caen las capturas que se hagan ahora**, vengan de
   * esta ventana, de un atajo o de la bandeja. Por eso el selector va en la
   * cabecera, a la vista desde cualquier pestaña, y la galería recibe la lista
   * hecha en vez de pedirla por su cuenta.
   */
  let espacios = $state<Workspace[]>([])
  const espacioActivo = $derived(espacios.find((each) => each.active) ?? null)

  async function cargaEspacios() {
    try {
      espacios = await listWorkspaces()
    } catch {
      // Sin biblioteca no hay espacios; la galería ya lo explica por su lado.
      espacios = []
    }
  }

  /** Cambia el espacio en el que se trabaja; `null` es trabajar en ninguno. */
  async function cambiaEspacio(id: number | null) {
    try {
      await setActiveWorkspace(id)
      await cargaEspacios()
    } catch (failure) {
      error = toAppError(failure)
    }
  }

  const selected = $derived(monitors.find((m) => m.id === selectedId) ?? null)

  /**
   * Versión instalada, leída del propio ejecutable.
   *
   * Se enseña en la cabecera para que se sepa qué Snat se está usando: con
   * varios instaladores seguidos y todos «0.1.0», no había forma de saber si
   * una corrección ya estaba puesta. La fuente es `Cargo.toml`; ver
   * CHANGELOG.md.
   */
  let version = $state<string | null>(null)
  $effect(() => {
    void getVersion()
      .then((v) => (version = v))
      .catch(() => (version = null))
  })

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
    void cargaEspacios()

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
        // La captura entró en el espacio activo: el contador de la cabecera
        // tiene que reflejarlo.
        void cargaEspacios()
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

<!--
  El sprite de iconos, una sola vez en la ventana y fuera de cualquier rama: los
  `<use>` de toda la interfaz apuntan a sus `<symbol>`, así que tiene que estar
  montado tanto si el editor está delante como si no. Montarlo dos veces duplicaría
  los id. No pinta nada por sí mismo.
-->
<Sprite />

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
      <Icono nombre="error" />
      <div class="error-texto">
        <p class="headline">{error.message}</p>
        {#each error.causes as cause (cause)}
          <p class="cause">{cause}</p>
        {/each}
      </div>
      <button type="button" class="btn btn-sutil" onclick={() => (error = null)}>
        <Icono nombre="cerrar" />
        Descartar
      </button>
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
      {#if version !== null}
        <span class="pastilla data" title="Versión instalada">v{version}</span>
      {/if}
    </div>

    <!--
      El espacio de trabajo activo (HU-31). Está en la cabecera porque manda
      sobre lo que pase en cualquier pestaña: lo que se capture, importe o
      dibuje mientras está puesto cae dentro. Volver a elegir el activo lo quita
      y se pasa a trabajar en ninguno.
    -->
    <div class="espacio" title="Lo que captures ahora caerá en este espacio de trabajo">
      <!-- Un maletín y no una carpeta: un espacio es trabajo, no un sitio (ADR 0022). -->
      <Nerd nombre={espacioActivo === null ? 'espacio' : 'espacio-activo'} tamanyo="18px" />
      <MenuBuscable
        label="Sin espacio de trabajo"
        placeholder="Buscar espacio…"
        vacio="Crea un espacio en la biblioteca"
        opciones={espacios.map((e) => ({ id: String(e.id), label: e.name, count: e.total }))}
        selectedId={espacioActivo === null ? null : String(espacioActivo.id)}
        onelegir={(id) => void cambiaEspacio(id === null ? null : Number(id))}
      />
    </div>

    <nav>
      {#each VIEWS as item (item.id)}
        <!--
          El icono se rellena en la pestaña activa. Es la segunda señal, junto al
          subrayado: quien no distingue el rojo sigue viendo cuál está abierta.
        -->
        <button
          type="button"
          class="btn btn-sutil tab"
          class:active={view === item.id}
          aria-current={view === item.id ? 'page' : undefined}
          onclick={() => (view = item.id)}
        >
          <Icono nombre={item.icono} relleno={view === item.id} />
          {item.label}
        </button>
      {/each}
    </nav>
  </header>

  {#if error}
    <div class="error" role="alert">
      <Icono nombre="error" />
      <div class="error-texto">
        <p class="headline">{error.message}</p>
        {#each error.causes as cause (cause)}
          <p class="cause">{cause}</p>
        {/each}
      </div>
      <button type="button" class="btn btn-sutil" onclick={() => (error = null)}>
        <Icono nombre="cerrar" />
        Descartar
      </button>
    </div>
  {/if}

  {#if view === 'capture'}
    <section class="monitors">
      <div class="cabecera-seccion">
        <p class="eyebrow">Escritorio</p>
        <button type="button" class="btn btn-sutil" onclick={load}>
          <Icono nombre="recargar" />
          Volver a detectar
        </button>
      </div>

      {#if monitors.length > 0}
        <MonitorMap {monitors} {selectedId} onselect={(id) => (selectedId = id)} />
      {:else}
        <div class="vacio">
          <Icono nombre="pantalla-grande" />
          <p>Sin monitores detectados.</p>
          <p class="pista">Conecta una pantalla y vuelve a detectar.</p>
        </div>
      {/if}

      <div class="actions">
        <button
          type="button"
          class="btn btn-primario"
          disabled={busy || monitors.length === 0}
          onclick={() => capture(() => captureScreen(selectedId ?? undefined))}
        >
          <Icono nombre="pantalla" />
          {selected ? `Capturar ${selected.name}` : 'Capturar pantalla completa'}
        </button>
        <button
          type="button"
          class="btn"
          disabled={busy}
          onclick={() => capture(startRegionCapture)}
        >
          <Icono nombre="region" />
          Región…
        </button>
        <button
          type="button"
          class="btn"
          disabled={busy}
          onclick={() => capture(startWindowCapture)}
        >
          <Icono nombre="ventana" />
          Ventana…
        </button>
        {#if monitors.length > 1}
          <button type="button" class="btn" disabled={busy} onclick={() => capture(captureDesktop)}>
            <Icono nombre="monitores" />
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
        <p class="delay-note">
          <Icono nombre="temporizador-chico" />
          <span class="data">Temporizador: {config.capture.delaySeconds} s</span>
        </p>
      {/if}
    </section>

    <section class="record">
      <p class="eyebrow">Vídeo</p>
      <Recorder onerror={(failure) => (error = failure)} />
    </section>

    <section class="result">
      <div class="cabecera-seccion">
        <p class="eyebrow">Última captura</p>
        {#if outcome}
          <button type="button" class="btn btn-sutil" onclick={() => (editing = true)}>
            <Icono nombre="editar" />
            Anotar…
          </button>
        {/if}
      </div>
      {#if outcome}
        <Preview {outcome} onerror={(failure) => (error = failure)} />
      {:else}
        <div class="vacio placeholder">
          <Icono nombre="capturar-grande" />
          <p>Todavía no has capturado nada.</p>
          <p class="pista">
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
        {espacios}
        oncambiaespacios={cargaEspacios}
        onerror={(failure) => (error = failure)}
        oneditcode={(id, snippet) => editaElCodigo(id, snippet)}
        onedit={(result) => {
          // Anotar una captura vieja pasa por el mismo sitio que anotar una
          // recién hecha: se pone como la actual y se abre el editor.
          outcome = result
          editing = true
        }}
      />
    </section>
  {:else if view === 'codigo'}
    <section class="panel">
      <Codigo
        inicial={fragmentoDeCodigo}
        editando={codigoDe}
        onerror={(failure) => (error = failure)}
        onguardado={() => {
          // La imagen entró o cambió en la biblioteca: la galería tiene que
          // releer, igual que al cerrar el editor.
          refresco += 1
        }}
        onnueva={() => {
          fragmentoDeCodigo = null
          codigoDe = null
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

  /* El selector del espacio, entre la marca y las pestañas: el icono dice qué
     es y el color apagado lo deja como contexto, no como una acción más. */
  .espacio {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    color: var(--text-muted);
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

  /* El relleno, los colores y el hover los pone `.btn-sutil`. Aquí queda solo lo
     que es propio de una pestaña: sitio para el subrayado y el color de la activa. */
  .tab {
    position: relative;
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

  /*
   * La fila de acciones: la principal primero, y detrás las alternativas del mismo
   * acto —capturar de otra manera—, todas con el mismo peso entre sí.
   *
   * Lo que cambia la fila no es el reparto, que ya era este, sino que ahora cada
   * botón lleva su icono: eran seis rótulos de aspecto idéntico y había que leerlos
   * uno a uno para encontrar el que se buscaba.
   */
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }

  .delay-note {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    margin: var(--space-3) 0 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .error {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
    padding: var(--space-3) var(--space-4);
    background: color-mix(in srgb, var(--snat-red) 12%, transparent);
    border-left: 3px solid var(--snat-red);
    border-radius: var(--radius);
    /* El icono del error en rojo legible, no en el rojo de marca: 6.1:1. */
    color: var(--snat-red-text);
  }

  /* El texto ocupa lo que quede y empuja «Descartar» al extremo. */
  .error-texto {
    flex: 1;
    min-width: 0;
    color: var(--text-primary);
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

  /* El aspecto del estado vacío lo pone `.vacio`. Lo único propio de este es que
     ocupa el hueco que queda bajo la cabecera, en vez de ceñirse a su contenido. */
  .placeholder {
    flex: 1;
  }
</style>
