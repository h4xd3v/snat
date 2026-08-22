<script lang="ts">
  /**
   * Editor de anotaciones (HU-15).
   *
   * El documento vive en `model.ts` y este componente solo lo pinta y lo edita.
   * Cada cambio confirmado pasa por el historial, así que deshacer y rehacer
   * funcionan igual para todo sin código específico por herramienta.
   *
   * La capa de anotaciones se reconstruye entera en cada cambio en lugar de
   * sincronizarse nodo a nodo. Con unas decenas de objetos cuesta menos de un
   * fotograma y elimina de raíz los desajustes entre modelo y lienzo.
   */
  import Konva from 'konva'

  import { assetUrl, exportEdited, type ExportTargets } from '../ipc'
  import { toAppError, type AppError, type CaptureOutcome } from '../types'
  import * as model from './model'
  import { applyMaskFilter, isResizable, toNode } from './shapes'
  import Toolbar from './Toolbar.svelte'

  interface Props {
    outcome: CaptureOutcome
    /** La edición se guardó o se copió; el resultado sustituye a la captura. */
    onexported: (outcome: CaptureOutcome) => void
    onerror: (error: AppError) => void
    onclose: () => void
  }

  let { outcome, onexported, onerror, onclose }: Props = $props()

  let history = $state<model.History>(model.startHistory())
  let tool = $state<model.Tool>('select')
  let style = $state<model.Style>(model.defaultStyle())
  let selectedId = $state<string | null>(null)
  let busy = $state(false)
  /** Factor de ajuste de la imagen a la ventana; 1 = tamaño real. */
  let scale = $state(1)
  /** Texto en curso de escritura, con su ancla en píxeles de la imagen. */
  let typing = $state<{ at: model.Point; value: string } | null>(null)

  let host = $state<HTMLDivElement | null>(null)
  let typingField = $state<HTMLInputElement | null>(null)

  // El campo aparece justo donde el usuario hizo clic para escribir, así que
  // enfocarlo es exactamente lo que espera. Se hace desde aquí y no con el
  // atributo del mismo nombre, que mueve el foco también en situaciones que el
  // usuario no ha pedido y que por eso el linter de accesibilidad desaconseja.
  $effect(() => {
    if (typing !== null) typingField?.focus()
  })

  // Konva no es reactivo y no debe serlo: son objetos con identidad que se
  // mutan, no valores que se reemplazan.
  let stage: Konva.Stage | null = null
  let shapeLayer: Konva.Layer | null = null
  let uiLayer: Konva.Layer | null = null
  let transformer: Konva.Transformer | null = null
  let picture: HTMLImageElement | null = null

  let drawingFrom: model.Point | null = null
  let draftNode: Konva.Shape | null = null

  const doc = $derived(history.present)
  const selected = $derived(model.find(doc, selectedId))
  const canUndo = $derived(model.canUndo(history))
  const canRedo = $derived(model.canRedo(history))
  const empty = $derived(doc.annotations.length === 0)

  /** Registra un documento nuevo en el historial. */
  function commit(next: model.Doc) {
    history = model.commit(history, next)
  }

  // --- Montaje del escenario ---

  $effect(() => {
    const element = host
    if (element === null) return

    const image = new Image()
    // Sin esto el lienzo queda «contaminado» y `toBlob` lanzaría al exportar: la
    // vista previa se sirve por el protocolo `asset:`, que es otro origen. El
    // protocolo devuelve la cabecera CORS correspondiente, así que pedir la
    // imagen en modo anónimo basta. Hay que fijarlo antes de asignar `src`.
    image.crossOrigin = 'anonymous'
    image.src = assetUrl(outcome.previewPath)

    let observer: ResizeObserver | null = null

    image.onload = () => {
      picture = image

      stage = new Konva.Stage({ container: element, width: image.naturalWidth, height: image.naturalHeight })

      const background = new Konva.Layer({ listening: false })
      background.add(new Konva.Image({ image, x: 0, y: 0 }))
      stage.add(background)

      shapeLayer = new Konva.Layer()
      stage.add(shapeLayer)

      uiLayer = new Konva.Layer()
      transformer = new Konva.Transformer({
        rotateEnabled: false,
        borderStroke: '#E63946',
        anchorStroke: '#E63946',
        anchorFill: '#F1FAEE',
        anchorSize: 10,
        // Una anotación de menos de 5 px no se puede volver a agarrar.
        boundBoxFunc: (previous, next) =>
          next.width < 5 || next.height < 5 ? previous : next,
      })
      uiLayer.add(transformer)
      stage.add(uiLayer)

      attachStageHandlers(stage)
      fit()
      render()

      observer = new ResizeObserver(fit)
      observer.observe(element)
    }

    image.onerror = () => {
      onerror({
        kind: 'preview',
        message: 'no se pudo cargar la imagen de la captura en el editor',
        causes: [outcome.previewPath],
      })
    }

    return () => {
      observer?.disconnect()
      stage?.destroy()
      stage = null
      shapeLayer = null
      uiLayer = null
      transformer = null
      picture = null
    }
  })

  /** Ajusta el escenario al espacio disponible sin ampliar más allá del tamaño real. */
  function fit() {
    if (stage === null || picture === null || host === null) return

    const width = picture.naturalWidth
    const height = picture.naturalHeight
    if (width === 0 || height === 0) return

    const next = Math.min(host.clientWidth / width, host.clientHeight / height, 1)
    scale = next > 0 ? next : 1

    stage.width(width * scale)
    stage.height(height * scale)
    stage.scale({ x: scale, y: scale })
    stage.batchDraw()
  }

  // --- Dibujo ---

  function attachStageHandlers(target: Konva.Stage) {
    target.on('mousedown touchstart', (event) => {
      // Pulsar el fondo con la herramienta de selección deselecciona.
      if (tool === 'select') {
        if (event.target === target || event.target.getLayer()?.listening() === false) {
          selectedId = null
        }
        return
      }

      const point = target.getRelativePointerPosition()
      if (point === null) return

      if (tool === 'text') {
        typing = { at: point, value: '' }
        return
      }
      drawingFrom = point
    })

    target.on('mousemove touchmove', () => {
      if (drawingFrom === null || tool === 'select' || tool === 'text') return

      const point = target.getRelativePointerPosition()
      if (point === null) return

      draftNode?.destroy()
      draftNode = toNode(
        model.createAnnotation(tool, style, drawingFrom, point, 'draft'),
        picture ?? undefined,
      )
      draftNode.listening(false)
      uiLayer?.add(draftNode)
      uiLayer?.batchDraw()
    })

    target.on('mouseup touchend', () => {
      if (drawingFrom === null || tool === 'select' || tool === 'text') return

      const point = target.getRelativePointerPosition()
      const from = drawingFrom
      drawingFrom = null
      draftNode?.destroy()
      draftNode = null
      uiLayer?.batchDraw()

      if (point === null) return

      const annotation = model.createAnnotation(tool, style, from, point, model.nextId(doc))
      // Un clic sin arrastre no debe dejar una forma invisible en el documento.
      if (!model.isSubstantial(annotation)) return

      commit(model.add(doc, annotation))
      selectedId = annotation.id
      tool = 'select'
    })
  }

  /** Confirma el texto que se estaba escribiendo, si tiene contenido. */
  function commitText() {
    const draft = typing
    typing = null
    if (draft === null) return

    const note: model.Annotation = {
      id: model.nextId(doc),
      kind: 'text',
      style,
      at: draft.at,
      text: draft.value,
    }
    if (!model.isSubstantial(note)) return

    commit(model.add(doc, note))
    selectedId = note.id
    tool = 'select'
  }

  // --- Pintado ---

  $effect(() => {
    // Estas lecturas son las que hacen que el efecto vuelva a correr.
    void doc
    void selectedId
    void tool
    render()
  })

  function render() {
    if (shapeLayer === null || transformer === null) return

    shapeLayer.destroyChildren()

    for (const annotation of doc.annotations) {
      const node = toNode(annotation, picture ?? undefined)
      node.draggable(tool === 'select')

      node.on('click tap', () => {
        if (tool === 'select') selectedId = annotation.id
      })
      node.on('dragend transformend', () => absorb(annotation, node))

      // Una ocultación enseña los píxeles de debajo, así que al arrastrarla hay
      // que volver a recortar en cada paso. Sin esto, la zona difuminada
      // viajaría con el ratón en vez de revelar lo que va tapando.
      if (model.isMask(annotation) && node instanceof Konva.Image) {
        node.on('dragmove transform', () => recrop(annotation, node))
      }

      shapeLayer.add(node)
    }

    const node = selectedId === null ? undefined : shapeLayer.findOne(`#${CSS.escape(selectedId)}`)
    if (node !== undefined && selected !== null && isResizable(selected)) {
      transformer.nodes([node])
    } else {
      transformer.nodes([])
    }

    shapeLayer.batchDraw()
    uiLayer?.batchDraw()
  }

  /** Vuelve a recortar y filtrar una ocultación que se está moviendo. */
  function recrop(annotation: model.Mask, node: Konva.Image) {
    const width = Math.max(1, node.width() * node.scaleX())
    const height = Math.max(1, node.height() * node.scaleY())

    node.crop({ x: node.x(), y: node.y(), width, height })
    applyMaskFilter(node, annotation)
  }

  /** Traslada al modelo lo que el usuario le hizo al nodo arrastrándolo. */
  function absorb(annotation: model.Annotation, node: Konva.Node) {
    const placement = {
      x: node.x(),
      y: node.y(),
      scaleX: node.scaleX(),
      scaleY: node.scaleY(),
    }
    const moved = model.applyTransform(annotation, model.transformFromNode(annotation, placement))

    // El modelo ya absorbió la escala; dejarla en el nodo la aplicaría dos veces
    // en cuanto el siguiente arrastre volviera a leerla.
    node.scale({ x: 1, y: 1 })
    commit(model.replace(doc, moved))
  }

  // --- Acciones de la barra ---

  function removeSelected() {
    if (selectedId === null) return
    commit(model.remove(doc, selectedId))
    selectedId = null
  }

  /** Aplica un estilo nuevo, y también a la anotación seleccionada si la hay. */
  function restyle(next: model.Style) {
    style = next
    if (selected === null) return
    commit(model.replace(doc, { ...selected, style: next }))
  }

  async function exportTo(targets: ExportTargets) {
    if (stage === null || uiLayer === null) return

    busy = true
    // Los tiradores de selección no forman parte de la imagen.
    uiLayer.visible(false)
    try {
      // El escenario está reducido para caber en la ventana; se exporta a la
      // resolución real de la captura deshaciendo ese factor.
      const canvas = stage.toCanvas({ pixelRatio: 1 / scale })
      const blob = await new Promise<Blob | null>((resolve) => {
        canvas.toBlob((result) => resolve(result), 'image/png')
      })
      if (blob === null) throw new Error('el lienzo no devolvió ninguna imagen')


      onexported(await exportEdited(new Uint8Array(await blob.arrayBuffer()), targets))
    } catch (failure) {
      onerror(
        failure instanceof DOMException && failure.name === 'SecurityError'
          ? {
              kind: 'export',
              message: 'el navegador bloqueó la lectura del lienzo al exportar',
              causes: [
                'la imagen de fondo se cargó sin permiso de origen cruzado',
                failure.message,
              ],
            }
          : toAppError(failure),
      )
    } finally {
      uiLayer.visible(true)
      uiLayer.batchDraw()
      busy = false
    }
  }

  // --- Teclado ---

  function onkeydown(event: KeyboardEvent) {
    // Mientras se escribe una nota, el teclado es de la nota.
    if (typing !== null) return

    const control = event.ctrlKey || event.metaKey

    if (control && event.key.toLowerCase() === 'z') {
      event.preventDefault()
      history = event.shiftKey ? model.redo(history) : model.undo(history)
      return
    }
    if (control && event.key.toLowerCase() === 'y') {
      event.preventDefault()
      history = model.redo(history)
      return
    }
    if (event.key === 'Delete' || event.key === 'Backspace') {
      if (selectedId === null) return
      event.preventDefault()
      removeSelected()
      return
    }
    if (event.key === 'Escape') {
      if (selectedId !== null) selectedId = null
      else onclose()
      return
    }

    // Atajos de herramienta. Van con la tecla suelta, sin modificador, como en
    // cualquier editor gráfico; por eso se descartan las combinaciones antes.
    if (control || event.altKey) return

    const shortcut = SHORTCUTS[event.key.toLowerCase()]
    if (shortcut !== undefined) {
      event.preventDefault()
      tool = shortcut
      if (shortcut !== 'select') selectedId = null
    }
  }

  /** Tecla suelta que activa cada herramienta. Coincide con lo que anuncia la barra. */
  const SHORTCUTS: Record<string, model.Tool> = {
    v: 'select',
    a: 'arrow',
    l: 'line',
    r: 'rect',
    e: 'ellipse',
    t: 'text',
    b: 'blur',
    p: 'pixelate',
    x: 'redact',
  }
</script>

<svelte:window {onkeydown} />

<div class="editor">
  <Toolbar
    {tool}
    {style}
    {busy}
    {canUndo}
    {canRedo}
    hasSelection={selected !== null}
    {empty}
    ontool={(next) => {
      tool = next
      if (next !== 'select') selectedId = null
    }}
    onstyle={restyle}
    onundo={() => (history = model.undo(history))}
    onredo={() => (history = model.redo(history))}
    ondelete={removeSelected}
    onexport={exportTo}
    {onclose}
  />

  <div class="canvas" class:drawing={tool !== 'select'}>
    <div class="stage" bind:this={host}></div>

    {#if typing !== null}
      <!-- El campo se coloca sobre el lienzo en el punto donde se hizo clic. -->
      <input
        class="typing"
        style="left: {typing.at.x * scale}px; top: {typing.at.y * scale}px;
               font-size: {style.fontSize * scale}px; color: {style.color}"
        placeholder="Escribe y pulsa Intro"
        bind:this={typingField}
        bind:value={typing.value}
        onblur={commitText}
        onkeydown={(event) => {
          event.stopPropagation()
          if (event.key === 'Enter') commitText()
          if (event.key === 'Escape') typing = null
        }}
      />
    {/if}
  </div>
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    flex: 1;
    min-height: 0;
  }

  .canvas {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    flex: 1;
    min-height: 0;
    padding: var(--space-3);
    background: var(--surface-1);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    overflow: hidden;
  }

  /* El cursor dice qué va a pasar al pulsar: cruz para dibujar, flecha para elegir. */
  .canvas.drawing :global(canvas) {
    cursor: crosshair;
  }

  .stage {
    display: flex;
    max-width: 100%;
    max-height: 100%;
  }

  .typing {
    position: absolute;
    min-width: 12ch;
    padding: 0;
    background: color-mix(in srgb, var(--snat-navy) 70%, transparent);
    border: 1px dashed var(--snat-red);
    font-family: inherit;
    font-weight: 600;
    line-height: 1.2;
  }
</style>
