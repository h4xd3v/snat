<script lang="ts">
  /**
   * Overlay de selección: región (HU-02) y ventana (HU-03).
   *
   * # Sistemas de coordenadas
   *
   * Conviven dos y confundirlos es la fuente de casi todo error aquí:
   *
   * - **Escritorio**: píxeles físicos, origen en el monitor primario, puede ser
   *   negativo. Es lo que entiende el backend y lo que mide la imagen de fondo.
   * - **CSS**: lo que ve el ratón dentro del WebView, ya dividido por el
   *   escalado de Windows.
   *
   * `toDesktop` y `toCss` son el único puente entre ambos. Todo lo que se envía
   * al backend va en coordenadas de escritorio; todo lo que se pinta, en CSS.
   */
  import Nerd from './icons/Nerd.svelte'
  import { nerdDeAplicacion } from './icons/origen'
  import { cancelOverlay, finishRegionCapture, finishWindowCapture } from './ipc'
  import { assetUrl } from './ipc'
  import type { OverlayContext, Rect, WindowInfo } from './types'

  interface Props {
    context: OverlayContext
  }

  let { context }: Props = $props()

  // El contexto es inmutable: el backend lo inyecta al crear la ventana y no
  // vuelve a tocarlo, así que se lee una sola vez. Svelte avisaría de que solo
  // se captura el valor inicial; aquí eso es exactamente lo que se quiere.
  /* svelte-ignore state_referenced_locally */
  const { desktop, mode, windows } = context
  /* svelte-ignore state_referenced_locally */
  const background = assetUrl(context.backgroundPath)

  /** Tamaño del viewport en píxeles CSS. Cambia si Windows reescala en caliente. */
  let viewport = $state({ width: window.innerWidth, height: window.innerHeight })

  /** Píxeles físicos por píxel CSS, en cada eje. */
  const scale = $derived({
    x: desktop.width / Math.max(viewport.width, 1),
    y: desktop.height / Math.max(viewport.height, 1),
  })

  /** Posición del cursor en CSS. */
  let cursor = $state({ x: 0, y: 0 })
  /** Punto donde empezó el arrastre, en CSS. `null` si no se está arrastrando. */
  let anchor = $state<{ x: number; y: number } | null>(null)
  /** `true` cuando el cursor ya entró en el overlay: hasta entonces no se pinta nada. */
  let engaged = $state(false)
  /** Evita enviar dos veces la selección si el usuario suelta y pulsa rápido. */
  let submitting = $state(false)

  const dragging = $derived(anchor !== null)

  /** Selección actual en CSS, o `null` si no hay arrastre. */
  const selection = $derived.by(() => {
    if (!anchor) return null
    return {
      left: Math.min(anchor.x, cursor.x),
      top: Math.min(anchor.y, cursor.y),
      width: Math.abs(cursor.x - anchor.x),
      height: Math.abs(cursor.y - anchor.y),
    }
  })

  /** Ventana bajo el cursor en modo ventana, ya en CSS. */
  const hovered = $derived.by(() => {
    if (mode !== 'window') return null

    const point = toDesktop(cursor.x, cursor.y)
    const match = windows.find(
      (w) =>
        point.x >= w.bounds.x &&
        point.x < w.bounds.x + w.bounds.width &&
        point.y >= w.bounds.y &&
        point.y < w.bounds.y + w.bounds.height,
    )
    return match ?? null
  })

  /** Rectángulo resaltado en CSS: la selección en curso o la ventana señalada. */
  const highlight = $derived.by(() => {
    if (selection) return selection
    if (hovered) {
      const box = toCss(hovered.bounds)
      return { left: box.x, top: box.y, width: box.width, height: box.height }
    }
    return null
  })

  /** Dimensiones que se muestran al usuario, siempre en píxeles reales. */
  const measured = $derived.by(() => {
    if (!highlight) return null
    return {
      width: Math.round(highlight.width * scale.x),
      height: Math.round(highlight.height * scale.y),
    }
  })

  /** Convierte un punto CSS a coordenadas del escritorio. */
  function toDesktop(x: number, y: number) {
    return {
      x: Math.round(desktop.x + x * scale.x),
      y: Math.round(desktop.y + y * scale.y),
    }
  }

  /** Convierte un rectángulo del escritorio a CSS. */
  function toCss(rect: Rect) {
    return {
      x: (rect.x - desktop.x) / scale.x,
      y: (rect.y - desktop.y) / scale.y,
      width: rect.width / scale.x,
      height: rect.height / scale.y,
    }
  }

  /**
   * Deja el punto dentro del overlay.
   *
   * Con el puntero capturado los eventos siguen llegando aunque el ratón se
   * salga por un borde de la pantalla, y entonces traen coordenadas de fuera.
   * Una selección no puede medir más que el escritorio, así que se recortan.
   */
  function clamp(x: number, y: number) {
    return {
      x: Math.min(Math.max(x, 0), viewport.width),
      y: Math.min(Math.max(y, 0), viewport.height),
    }
  }

  function onPointerDown(event: PointerEvent) {
    if (event.button !== 0) return
    engaged = true

    if (mode === 'window') {
      if (hovered) void chooseWindow(hovered)
      return
    }

    // El arrastre se queda con el puntero hasta que se suelte (incidencia
    // 0008): si el ratón sale del overlay —por un borde de la pantalla, o por
    // cualquier franja que otra ventana tenga encima— la selección sigue y se
    // cierra donde se suelte, en vez de quedarse colgada a medias.
    event.currentTarget instanceof Element && event.currentTarget.setPointerCapture(event.pointerId)
    anchor = clamp(event.clientX, event.clientY)
  }

  function onPointerMove(event: PointerEvent) {
    engaged = true
    cursor = clamp(event.clientX, event.clientY)
  }

  function onPointerUp(event: PointerEvent) {
    if (mode === 'window' || !selection) return

    // El último punto cuenta: el arrastre pudo terminar fuera del overlay.
    cursor = clamp(event.clientX, event.clientY)
    const region = selection
    anchor = null

    // Un clic suelto sin arrastre no es una selección: mide menos de un píxel
    // real y produciría una captura vacía.
    if (region.width * scale.x < 2 || region.height * scale.y < 2) return

    const origin = toDesktop(region.left, region.top)
    const end = toDesktop(region.left + region.width, region.top + region.height)

    void chooseRegion({
      x: origin.x,
      y: origin.y,
      width: end.x - origin.x,
      height: end.y - origin.y,
    })
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault()
      void cancelOverlay()
    }
  }

  async function chooseRegion(region: Rect) {
    if (submitting) return
    submitting = true
    try {
      await finishRegionCapture(region)
    } catch {
      // El backend ya avisó a la ventana principal por evento; el overlay solo
      // tiene que apartarse.
      void cancelOverlay()
    }
  }

  async function chooseWindow(window: WindowInfo) {
    if (submitting) return
    submitting = true
    try {
      await finishWindowCapture(window.id)
    } catch {
      void cancelOverlay()
    }
  }

  /** Lado de la lupa en píxeles CSS. */
  const LOUPE_SIZE = 132
  /** Aumento de la lupa: cada píxel real ocupa 8 px en pantalla. */
  const LOUPE_ZOOM = 8

  /** Estilo de la lupa: la imagen de fondo ampliada y centrada en el cursor. */
  const loupeStyle = $derived.by(() => {
    const point = toDesktop(cursor.x, cursor.y)
    // Posición del píxel señalado dentro de la imagen de fondo, en sus píxeles.
    const px = point.x - desktop.x
    const py = point.y - desktop.y

    const offsetX = LOUPE_SIZE / 2 - (px + 0.5) * LOUPE_ZOOM
    const offsetY = LOUPE_SIZE / 2 - (py + 0.5) * LOUPE_ZOOM

    return [
      `background-image: url("${background}")`,
      `background-size: ${desktop.width * LOUPE_ZOOM}px ${desktop.height * LOUPE_ZOOM}px`,
      `background-position: ${offsetX}px ${offsetY}px`,
    ].join('; ')
  })

  /** La lupa se aparta del cursor para no taparle lo que está midiendo. */
  const loupePosition = $derived.by(() => {
    const margin = 24
    const flipX = cursor.x + LOUPE_SIZE + margin * 2 > viewport.width
    const flipY = cursor.y + LOUPE_SIZE + margin * 2 > viewport.height

    return {
      left: flipX ? cursor.x - LOUPE_SIZE - margin : cursor.x + margin,
      top: flipY ? cursor.y - LOUPE_SIZE - margin : cursor.y + margin,
    }
  })

  const cursorPoint = $derived(toDesktop(cursor.x, cursor.y))
</script>

<svelte:window
  on:resize={() => (viewport = { width: window.innerWidth, height: window.innerHeight })}
  on:keydown={onKeyDown}
/>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="stage"
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onpointerleave={() => {
    // En mitad de un arrastre el puntero está capturado y sigue siendo del
    // overlay aunque salga: apagar la selección aquí la escondía justo cuando
    // el usuario estaba llevándola hasta el borde (incidencia 0008).
    if (!dragging) engaged = false
  }}
>
  <img class="frozen" src={background} alt="" draggable="false" />

  <!-- Velo oscuro con un agujero: lo que se va a capturar se ve a plena luz. -->
  <div class="scrim" class:has-hole={highlight !== null}></div>

  {#if highlight}
    <div
      class="hole"
      style="left:{highlight.left}px; top:{highlight.top}px; width:{highlight.width}px; height:{highlight.height}px"
    >
      <img
        class="frozen"
        src={background}
        alt=""
        draggable="false"
        style="margin-left:{-highlight.left}px; margin-top:{-highlight.top}px; width:{viewport.width}px; height:{viewport.height}px"
      />
    </div>

    <div
      class="marquee"
      class:window-mode={mode === 'window' && !dragging}
      style="left:{highlight.left}px; top:{highlight.top}px; width:{highlight.width}px; height:{highlight.height}px"
    >
      {#if measured}
        <span class="dims">{measured.width} × {measured.height}</span>
      {/if}
      {#if mode === 'window' && hovered && !dragging}
        <!-- El logotipo de la aplicación delante del título (ADR 0022): el overlay
             no monta el sprite de Fluent, así que aquí solo pintan glifos. -->
        <span class="window-name">
          <Nerd nombre={nerdDeAplicacion(hovered.appName)} />
          {hovered.title.trim() || hovered.appName}
        </span>
      {/if}
    </div>
  {/if}

  {#if engaged && !dragging}
    <!-- Guías de página completa: sitúan el cursor respecto a todo el escritorio. -->
    <div class="guide vertical" style="left:{cursor.x}px"></div>
    <div class="guide horizontal" style="top:{cursor.y}px"></div>
  {/if}

  {#if engaged}
    <div
      class="loupe"
      style="left:{loupePosition.left}px; top:{loupePosition.top}px; width:{LOUPE_SIZE}px; height:{LOUPE_SIZE}px"
    >
      <div class="lens" style={loupeStyle}></div>
      <div class="reticle"></div>
      <span class="coords">{cursorPoint.x}, {cursorPoint.y}</span>
    </div>
  {/if}

  {#if !dragging}
    <p class="hint">
      {#if mode === 'window'}
        Señala una ventana y haz clic para capturarla
      {:else}
        Arrastra para elegir una región
      {/if}
      <span class="key">Esc</span> para cancelar
    </p>
  {/if}
</div>

<style>
  .stage {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
  }

  .frozen {
    display: block;
    width: 100%;
    height: 100%;
    /* La imagen es del tamaño exacto del escritorio; escalarla suavemente la
       emborronaría respecto a lo que el usuario tiene delante. */
    image-rendering: pixelated;
    pointer-events: none;
  }

  .scrim {
    position: absolute;
    inset: 0;
    background: rgb(6 12 20 / 55%);
    pointer-events: none;
    transition: background-color 120ms ease;
  }

  /* Con selección activa el velo se oscurece: el contraste entre lo elegido y
     lo descartado es lo que hace legible el encuadre. */
  .scrim.has-hole {
    background: rgb(6 12 20 / 68%);
  }

  .hole {
    position: absolute;
    overflow: hidden;
    pointer-events: none;
  }

  .marquee {
    position: absolute;
    border: 1px solid var(--snat-red);
    pointer-events: none;
    /* Halo tenue para que el borde se lea igual sobre fondo claro y oscuro. */
    box-shadow:
      0 0 0 1px rgb(0 0 0 / 45%),
      inset 0 0 0 1px rgb(255 255 255 / 18%);
  }

  /* En modo ventana no hay arrastre: el marco es un blanco, no una medida. */
  .marquee.window-mode {
    border-style: dashed;
  }

  .dims {
    position: absolute;
    top: -26px;
    left: 0;
    padding: 2px 7px;
    background: var(--snat-red);
    border-radius: 3px;
    color: var(--snat-bone);
    font-family: var(--font-data);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .window-name {
    position: absolute;
    top: -26px;
    left: 0;
    display: inline-flex;
    gap: 6px;
    align-items: center;
    max-width: 100%;
    padding: 2px 7px;
    overflow: hidden;
    background: rgb(13 27 42 / 92%);
    border-radius: 3px;
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .guide {
    position: absolute;
    background: rgb(230 57 70 / 45%);
    pointer-events: none;
  }

  .guide.vertical {
    top: 0;
    width: 1px;
    height: 100%;
  }

  .guide.horizontal {
    left: 0;
    width: 100%;
    height: 1px;
  }

  /* La lupa: el elemento que convierte esto en una herramienta de precisión y
     no en un recorte aproximado. */
  .loupe {
    position: absolute;
    overflow: hidden;
    border: 1px solid rgb(255 255 255 / 25%);
    border-radius: 8px;
    box-shadow: 0 10px 30px rgb(0 0 0 / 55%);
    pointer-events: none;
  }

  .lens {
    width: 100%;
    height: 100%;
    background-repeat: no-repeat;
    image-rendering: pixelated;
  }

  /* Retícula: marca el píxel exacto bajo el cursor, con el tamaño del aumento. */
  .reticle {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 8px;
    height: 8px;
    border: 1px solid var(--snat-red);
    transform: translate(-50%, -50%);
    box-shadow: 0 0 0 1px rgb(0 0 0 / 60%);
  }

  .coords {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    padding: 2px 0;
    background: rgb(6 12 20 / 88%);
    font-family: var(--font-data);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
    text-align: center;
  }

  .hint {
    position: absolute;
    bottom: 40px;
    left: 50%;
    display: flex;
    gap: 10px;
    align-items: center;
    margin: 0;
    padding: 8px 16px;
    background: rgb(13 27 42 / 88%);
    border: 1px solid rgb(255 255 255 / 10%);
    border-radius: 999px;
    font-size: 13px;
    transform: translateX(-50%);
    pointer-events: none;
  }

  .key {
    padding: 1px 6px;
    border: 1px solid rgb(255 255 255 / 25%);
    border-radius: 4px;
    font-family: var(--font-data);
    font-size: 11px;
  }
</style>
