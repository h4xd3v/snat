<script lang="ts">
  /**
   * Ventana donde se dibuja (HU-13).
   *
   * Es transparente y a pantalla completa. Cuando el lápiz está apagado, el
   * backend le dice al sistema que pase los clics, así que esta ventana deja de
   * existir para el ratón y el escritorio se usa con normalidad; lo ya dibujado
   * se sigue viendo hasta que se desvanece.
   *
   * El lienzo se repinta entero en cada fotograma porque los trazos cambian de
   * opacidad con el tiempo. Son unas pocas decenas de líneas: cuesta menos que
   * llevar la cuenta de qué hay que redibujar.
   */
  import { listen } from '@tauri-apps/api/event'

  import { isDrawable, opacityOf, prune, type Point, type Stroke } from './model'

  interface Props {
    desktop: { x: number; y: number; width: number; height: number }
  }

  let { desktop }: Props = $props()

  let host = $state<HTMLCanvasElement | null>(null)

  /** Trazos vivos. Fuera del estado reactivo: cambian en cada movimiento. */
  let strokes: Stroke[] = []
  let drawing: Stroke | null = null

  let color = '#E63946'
  let width = 6

  $effect(() => {
    const canvas = host
    if (canvas === null) return

    canvas.width = desktop.width
    canvas.height = desktop.height

    const context = canvas.getContext('2d')
    if (context === null) return

    let frame = 0
    const paint = () => {
      const now = performance.now()
      strokes = prune(strokes, now)

      context.clearRect(0, 0, canvas.width, canvas.height)
      context.lineCap = 'round'
      context.lineJoin = 'round'

      for (const stroke of [...strokes, ...(drawing === null ? [] : [drawing])]) {
        if (!isDrawable(stroke)) continue

        context.globalAlpha = opacityOf(stroke, now)
        context.strokeStyle = stroke.color
        context.lineWidth = stroke.width

        context.beginPath()
        const [first, ...rest] = stroke.points
        if (first === undefined) continue
        context.moveTo(first.x, first.y)
        for (const point of rest) context.lineTo(point.x, point.y)
        context.stroke()
      }

      frame = requestAnimationFrame(paint)
    }
    frame = requestAnimationFrame(paint)

    return () => cancelAnimationFrame(frame)
  })

  // Los mandos viven en otra ventana, así que el color y el grosor llegan por
  // evento en vez de por props.
  $effect(() => {
    const pending = [
      listen<{ color: string; width: number }>('snat://draw-style', (event) => {
        color = event.payload.color
        width = event.payload.width
      }),
      listen('snat://draw-clear', () => {
        strokes = []
        drawing = null
      }),
    ]

    return () => {
      for (const unlisten of pending) void unlisten.then((stop) => stop())
    }
  })

  function at(event: PointerEvent): Point {
    return { x: event.clientX, y: event.clientY }
  }

  function start(event: PointerEvent) {
    host?.setPointerCapture(event.pointerId)
    drawing = { points: [at(event)], color, width, finishedAt: null }
  }

  function extend(event: PointerEvent) {
    if (drawing === null) return
    drawing.points.push(at(event))
  }

  function end() {
    if (drawing === null) return

    // Un clic suelto no deja nada; guardarlo solo llenaría la lista.
    if (isDrawable(drawing)) {
      drawing.finishedAt = performance.now()
      strokes.push(drawing)
    }
    drawing = null
  }
</script>

<canvas
  bind:this={host}
  onpointerdown={start}
  onpointermove={extend}
  onpointerup={end}
  onpointercancel={end}
></canvas>

<style>
  canvas {
    display: block;
    width: 100vw;
    height: 100vh;
    /* El desvanecido lo lleva el propio trazo; la ventana no se atenúa. */
    background: transparent;
    /* Sin esto el navegador se queda el gesto para desplazar la página. */
    touch-action: none;
    cursor: crosshair;
  }
</style>
