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

  import {
    assetUrl,
    copyCapture,
    copyOriginal,
    copyText,
    discardEdits,
    exportEdited,
    saveEdits,
    saveEditedImage,
    healCapture,
    simplifyCapture,
    type ExportTargets,
  } from '../ipc'
  import {
    toAppError,
    type AppError,
    type CaptureOutcome,
    type SimplifyDetail,
    type WatermarkConfig,
  } from '../types'
  import { backdropNode } from './backdrop'
  import * as model from './model'
  import {
    anchorsFor,
    applyMaskFilter,
    isResizable,
    isUniform,
    toNode,
    FREE_ANCHORS,
    LIVE_SOURCE,
  } from './shapes'
  import Icono from '../icons/Icono.svelte'
  import { FAMILIA_NERD_UI } from '../icons/nerd-familias'
  import Marca from '../Marca.svelte'
  import Toolbar from './Toolbar.svelte'

  interface Props {
    outcome: CaptureOutcome
    /**
     * La marca de agua configurada, para enseñarla sobre el lienzo (HU-32).
     *
     * El editor carga el archivo del disco, que está **limpio** a propósito, y
     * por eso aquí no se ve nada si no se pinta. Se reportó justamente así:
     * «la marca solo se muestra en la vista previa y al dar anotar no se
     * muestra la configuración que tengo activa».
     */
    marca: WatermarkConfig | null
    /** Ruta del logo de la marca, ya resuelta por `App`. */
    logo: string | null
    /**
     * La edición se **guardó**: el resultado sustituye a la captura y el editor
     * se cierra.
     *
     * Solo se llama al guardar. Copiar al portapapeles no pasa por aquí: es un
     * paso intermedio —copiar, pegar en un chat, seguir anotando— y termina el
     * editor tan poco como dibujar un rectángulo. Que copiar cerrara el editor,
     * a través de este mismo aviso, era el defecto reportado.
     */
    onexported: (outcome: CaptureOutcome) => void
    /**
     * La edición guardada de esta captura cambió (HU-34).
     *
     * Se avisa al guardar la edición y al volver al original, con el documento
     * y la ruta de la imagen aplanada —o `null` en las dos si ya no hay
     * edición—. `App` lo refleja en la captura actual para que, al cerrar el
     * editor, la vista de resultado sepa si puede ofrecer «Copiar editado» sin
     * volver a preguntar a la biblioteca.
     */
    onedition: (edits: string | null, edited: string | null) => void
    onerror: (error: AppError) => void
    onclose: () => void
  }

  let { outcome, marca, logo, onexported, onedition, onerror, onclose }: Props = $props()

  /**
   * El documento con el que se arranca: el que la captura tuviera guardado.
   *
   * Editar no toca el archivo —eso es lo que da la integridad—, así que lo que
   * se dibujó vive en la biblioteca y llega aquí con la captura. Abrir una que
   * ya se editó tiene que devolver el editor donde se dejó, no en blanco.
   *
   * Si el documento guardado no se puede leer se empieza de cero y se dice en
   * la consola: un JSON roto no puede impedir abrir el editor, porque entonces
   * la captura quedaría inaccesible por culpa de una edición.
   */
  function documentoDeEntrada(): model.History {
    if (outcome.edits === null) return model.startHistory()

    try {
      return model.startHistory(JSON.parse(outcome.edits) as model.Doc)
    } catch (failure) {
      console.warn('la edición guardada no se pudo leer; se empieza de cero', failure)
      return model.startHistory()
    }
  }

  let history = $state<model.History>(documentoDeEntrada())
  /**
   * Lo que la captura tenía guardado, para poder volver a ello.
   *
   * Leer `outcome` aquí es a propósito: es el valor **de partida**, y de los
   * cambios posteriores se encarga el efecto de abajo. Un `$derived` no sirve
   * porque esto también se escribe al guardar.
   */
  // svelte-ignore state_referenced_locally
  let guardado = $state<string | null>(outcome.edits)
  /** `true` mientras se guarda o se descarta la edición. */
  let guardando = $state(false)
  /** De qué captura es lo que hay cargado ahora mismo. */
  // svelte-ignore state_referenced_locally
  let cargadaDe = $state<number | null>(outcome.captureId)

  /**
   * Al cambiar de captura, el editor arranca con lo suyo.
   *
   * Hoy `App` monta el editor de nuevo por cada captura, así que esto no se
   * dispara casi nunca. Está porque la alternativa —leer `outcome` una sola vez
   * al construir— deja una trampa esperando: el día que el editor se reutilice
   * sin remontarse, aparecería con las anotaciones de la captura anterior y
   * guardarlas las escribiría en la que no es.
   */
  $effect(() => {
    if (outcome.captureId === cargadaDe) return

    cargadaDe = outcome.captureId
    guardado = outcome.edits
    history = documentoDeEntrada()
    selectedId = null
  })
  let tool = $state<model.Tool>('select')
  let style = $state<model.Style>(model.defaultStyle())
  let selectedId = $state<string | null>(null)
  /**
   * Qué parte de la lupa tiene los tiradores: la copia o la zona de origen.
   *
   * Una lupa son dos recuadros y un solo nodo de Konva —el nodo **es la copia**,
   * y la zona de origen se pinta dentro de su `sceneFunc`—, así que el
   * transformador solo podía rodear la copia y la zona no se podía redimensionar:
   * se elegía qué ampliar al crearla y ya no había vuelta atrás.
   *
   * Se resuelve con el mismo criterio con el que ya se decide qué se mueve al
   * arrastrar: por dónde se pulsa. Sobre la zona de origen, los tiradores van a
   * la zona; sobre la copia, a la copia.
   */
  let lupaParte = $state<'copy' | 'source'>('copy')
  let busy = $state(false)
  /**
   * Aviso breve tras copiar al portapapeles, o `null`.
   *
   * Copiar ya no cierra el editor, así que sin un aviso no habría ninguna señal
   * de que pasó algo y el usuario volvería a pulsar. Se borra solo a los pocos
   * segundos.
   */
  let copiado = $state<string | null>(null)

  $effect(() => {
    if (copiado === null) return
    const id = setTimeout(() => (copiado = null), 2500)
    return () => clearTimeout(id)
  })
  /** Nivel de detalle de la simplificación (HU-19). */
  let detail = $state<SimplifyDetail>('normal')
  /**
   * Identificadores que dejó la última simplificación.
   *
   * Vive fuera del documento a propósito: es memoria de la herramienta, no
   * contenido de la edición, y no tiene por qué viajar con deshacer.
   */
  let sketchIds = $state<string[]>([])
  /** Qué sello se pone al pulsar con la herramienta de sellos (HU-16). */
  let glyph = $state<model.StampGlyph>('tick')
  /**
   * Factor total del escenario: el ajuste a la ventana por la ampliación.
   *
   * Es lo que el lienzo aplica y lo que deshace la exportación, así que
   * incluye las dos cosas; 1 = tamaño real.
   */
  let scale = $state(1)
  /** Factor con el que la imagen entera cabe en la ventana, nunca mayor que 1. */
  let ajuste = $state(1)
  /**
   * Ampliación de la vista sobre el ajuste (HU-36): 1 = la imagen cabe entera.
   *
   * Es de la **vista**, no del documento: no cambia la imagen ni lo exportado,
   * solo cuánto se acerca el usuario para colocar una flecha en un botón de
   * doce píxeles. Por eso no pasa por el historial ni se guarda.
   */
  let vista = $state(1)
  /** El contenedor con desplazamiento del lienzo, para centrar la ampliación. */
  let canvasEl = $state<HTMLDivElement | null>(null)
  /** Texto en curso de escritura, con su ancla en píxeles de la imagen. */
  let typing = $state<{ at: model.Point; value: string } | null>(null)
  /**
   * Qué se está haciendo con la zona que el usuario arrastra, si es que hay algo.
   *
   * Recortar (HU-18) y quitar un objeto (HU-20) piden lo mismo —arrastra un
   * rectángulo sobre la imagen— y se diferencian solo en qué pasa después, así
   * que comparten modo en vez de duplicar el arrastre.
   */
  let regionMode = $state<model.RegionMode | null>(null)
  /** Zona elegida, en coordenadas de lo que se ve ahora. */
  let regionDraft = $state<model.Box | null>(null)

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
  /**
   * Los nodos pintados, por identificador de anotación.
   *
   * Lo llena [`render`] y lo consulta [`syncSelection`]. No es estado reactivo a
   * propósito: cambia como consecuencia de pintar, no al revés.
   */
  const painted = new Map<string, Konva.Node>()
  let picture: HTMLImageElement | null = null

  let drawingFrom: model.Point | null = null
  let draftNode: Konva.Shape | null = null

  const doc = $derived(history.present)
  const selected = $derived(model.find(doc, selectedId))
  const canUndo = $derived(model.canUndo(history))
  const canRedo = $derived(model.canRedo(history))
  const empty = $derived(doc.annotations.length === 0)
  /**
   * `true` si no hay nada que guardar: ni dibujos, ni recorte, ni acabado.
   *
   * Es distinto de `empty`, que habla solo de anotaciones y es lo que la barra
   * necesita para decir si lo exportado lleva algo dibujado. Lo que se guarda
   * es el documento entero: ver [`model.isPristine`].
   */
  const sinEditar = $derived(model.isPristine(doc))
  /** `true` mientras se está eligiendo una zona, sea para lo que sea. */
  const picking = $derived(regionMode !== null)

  /** Registra un documento nuevo en el historial. */
  function commit(next: model.Doc) {
    history = model.commit(history, next)
  }

  // --- La edición se guarda aparte, no dentro de la imagen (HU-15) ---

  /** `true` si esta captura viene de la biblioteca y se le puede guardar la edición. */
  const sePuedeGuardar = $derived(outcome.captureId !== null)
  /** `true` si hay una edición guardada distinta de lo que se ve ahora. */
  const hayGuardadoDistinto = $derived(guardado !== null && guardado !== JSON.stringify(doc))

  /**
   * Guarda lo dibujado **sin tocar el archivo**.
   *
   * Se manda el documento del editor, no la imagen. El archivo de la carpeta
   * sigue siendo el original, y por eso volver a él después es posible.
   */
  async function guardaLaEdicion() {
    const id = outcome.captureId
    if (id === null) return

    guardando = true
    try {
      const json = JSON.stringify(doc)
      await saveEdits(id, json)
      guardado = json

      // Y la imagen ya dibujada, para que «Copiar editado» exista fuera de
      // aquí (HU-34). Va después del documento a propósito: el documento es la
      // verdad y es lo que se reabre; la imagen es una copia derivada, y si
      // fallara, la edición seguiría guardada y solo faltaría poder copiarla
      // desde la galería —que es lo que dice el error—.
      const editada = await saveEditedImage(id, await rasteriza())
      onedition(json, editada)
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      guardando = false
    }
  }

  /**
   * Copia al portapapeles la captura **sin lo dibujado** (HU-34).
   *
   * Si la captura está en la biblioteca, se resuelve allí, para que sea la
   * misma imagen que da «Copiar original» en la galería. Si no —una captura
   * recién hecha con el guardado automático apagado—, la vista previa es lo
   * único que hay, y ya lleva la marca compuesta.
   */
  async function copiaElOriginal() {
    busy = true
    try {
      if (outcome.captureId !== null) await copyOriginal(outcome.captureId)
      else await copyCapture(outcome.previewPath, false)
      copiado = 'Original copiado al portapapeles'
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      busy = false
    }
  }

  /** Copia la ruta del archivo, para pegarla donde haga falta. */
  async function copiaLaRuta() {
    if (!outcome.savedPath) return
    try {
      await copyText(outcome.savedPath)
      copiado = 'Ruta copiada al portapapeles'
    } catch (failure) {
      onerror(toAppError(failure))
    }
  }

  /**
   * Aplana lo que se ve en el lienzo a un PNG a la resolución real de la captura.
   *
   * Lo comparten guardar la edición, copiar y exportar: si cada uno rasterizara
   * por su cuenta, la imagen que se copia y la que se guarda podrían diferir en
   * un detalle, y eso es justo lo que no puede pasar.
   */
  async function rasteriza(): Promise<Uint8Array> {
    if (stage === null || uiLayer === null) throw new Error('el lienzo todavía no existe')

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

      return new Uint8Array(await blob.arrayBuffer())
    } finally {
      uiLayer.visible(true)
      uiLayer.batchDraw()
    }
  }

  /**
   * Deja la captura como se tomó.
   *
   * No restaura una copia: el original nunca dejó de estar ahí, así que esto es
   * olvidar lo dibujado. Se vacía también el historial, porque deshacer después
   * de volver al original devolvería justo lo que se acaba de descartar.
   */
  async function vuelveAlOriginal() {
    const id = outcome.captureId
    if (id === null) return

    const seguro = confirm(
      '¿Quitar todo lo dibujado y dejar la captura como se tomó?\n\n' +
        'La imagen no se ha modificado en ningún momento, así que no se pierde nada de ella.',
    )
    if (!seguro) return

    guardando = true
    try {
      await discardEdits(id)
      guardado = null
      history = model.startHistory()
      selectedId = null
      onedition(null, null)
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      guardando = false
    }
  }

  /**
   * Vuelve a la última edición guardada, descartando lo hecho desde entonces.
   *
   * Es la otra mitad de poder volver: se puede ir al original y se puede
   * regresar a donde se había dejado.
   */
  function recuperaLaEdicion() {
    if (guardado === null) return

    try {
      history = model.startHistory(JSON.parse(guardado) as model.Doc)
      selectedId = null
    } catch (failure) {
      onerror(toAppError(failure))
    }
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
    // Qué imagen es, para no recargarla cuando el documento ya apunta a ella.
    image.dataset.path = outcome.previewPath
    image.src = assetUrl(outcome.previewPath)

    let observer: ResizeObserver | null = null

    image.onload = () => {
      picture = image

      stage = new Konva.Stage({ container: element, width: image.naturalWidth, height: image.naturalHeight })

      // El fondo va en la **misma capa** que las anotaciones, no en una propia.
      // Cada capa de Konva es un lienzo aparte, y un modo de fusión solo alcanza
      // a lo que ya hay en su lienzo: con el fondo en otra capa, el resaltador
      // (HU-22) no tenía con qué multiplicar y acababa siendo pintura opaca.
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

      // Los sellos de glifo se pintan con `fillText`, y un lienzo no espera a
      // la fuente: si aún no ha llegado dibuja el cuadrado de «no existe». El
      // CSS solo la pide cuando algún elemento la usa, y una edición guardada
      // con sellos puede abrirse antes de que eso pase.
      void document.fonts
        .load(`16px '${FAMILIA_NERD_UI}'`)
        .then(() => shapeLayer?.batchDraw())
        .catch(() => {})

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

  /**
   * Cambia la imagen de fondo cuando el documento apunta a otra (HU-20).
   *
   * No reconstruye el escenario: solo sustituye los píxeles del fondo. Así
   * deshacer un «quitar objeto» devuelve la imagen anterior sin perder la
   * selección, el zoom ni nada de lo que hubiera encima.
   */
  $effect(() => {
    const wanted = model.baseOf(doc, outcome.previewPath)
    if (shapeLayer === null || picture === null || picture.dataset.path === wanted) return

    const image = new Image()
    image.crossOrigin = 'anonymous'
    image.dataset.path = wanted
    image.onload = () => {
      picture = image
      render()
    }
    image.onerror = () => {
      onerror({
        kind: 'preview',
        message: 'no se pudo cargar la imagen retocada',
        causes: [wanted],
      })
    }
    image.src = assetUrl(wanted)
  })

  /** Ajusta el escenario al espacio disponible sin ampliar más allá del tamaño real. */
  function fit() {
    if (stage === null || picture === null || host === null) return

    // Lo que se ajusta es el recorte vigente, no la captura entera (HU-18).
    const visible = model.visibleSize(doc, {
      width: picture.naturalWidth,
      height: picture.naturalHeight,
    })
    const { width, height } = visible
    if (width === 0 || height === 0) return

    // El acabado (HU-22) se sale de la imagen: hay que darle sitio o el borde se
    // cortaría por la mitad y la sombra no se vería. Se consigue desplazando el
    // origen del escenario, y no las capas, para que el puntero siga hablando en
    // coordenadas de la imagen.
    const margin = model.frameMargin(doc.effects)
    const total = { width: width + margin * 2, height: height + margin * 2 }

    // Con la vista ampliada el lienzo se desplaza dentro de su contenedor, así
    // que el ajuste se mide contra el contenedor y no contra el propio lienzo,
    // que ya sería más grande que la ventana.
    const room = canvasEl ?? host
    const next = Math.min(room.clientWidth / total.width, room.clientHeight / total.height, 1)
    ajuste = next > 0 ? next : 1
    scale = ajuste * vista

    stage.width(total.width * scale)
    stage.height(total.height * scale)
    stage.offset({ x: -margin, y: -margin })
    stage.scale({ x: scale, y: scale })
    stage.batchDraw()
  }

  // --- Dibujo ---

  /** Tamaño de lo que se ve ahora, o nada si la imagen no ha cargado. */
  function lienzoVisible(): { width: number; height: number } | undefined {
    if (picture === null) return undefined
    return model.visibleSize(doc, { width: picture.naturalWidth, height: picture.naturalHeight })
  }

  function attachStageHandlers(target: Konva.Stage) {
    target.on('mousedown touchstart', (event) => {
      if (picking) {
        drawingFrom = target.getRelativePointerPosition()
        regionDraft = null
        return
      }

      // Seleccionar se resuelve **aquí**, en el escenario, y no en cada nodo.
      //
      // Konva hace burbujear el evento desde la figura, así que `event.target`
      // ya dice qué se ha pulsado: la propia anotación, o el fondo. Con un solo
      // manejador no hay dos sitios que puedan discrepar sobre qué herramienta
      // está activa, que es lo que hacía que pulsar una figura no la
      // seleccionara.
      if (tool === 'select') {
        const golpeado = event.target

        // Los tiradores del transformador viven en la capa de interfaz, y
        // pulsar uno es empezar a redimensionar, no elegir otra cosa.
        //
        // Sin esta salida no se podía cambiar el tamaño de nada: el tirador no
        // es una anotación, así que se tomaba por un clic en el fondo, la
        // selección se soltaba y el transformador se despegaba antes de que el
        // arrastre empezara. Medido: al soltar, la figura seguía midiendo lo
        // mismo y no quedaba nada seleccionado.
        if (golpeado.getLayer() === uiLayer) return

        const anotacion =
          golpeado !== target && golpeado.name() === 'annotation' ? golpeado.id() : null

        selectedId = anotacion === '' ? null : anotacion

        // En una lupa, además de qué se elige importa por dónde: es lo que
        // decide a cuál de sus dos recuadros van los tiradores.
        if (selectedId !== null) {
          const elegida = model.find(doc, selectedId)
          const punto = target.getRelativePointerPosition()
          lupaParte =
            elegida?.kind === 'magnify' && punto !== null && model.contains(elegida.box, punto)
              ? 'source'
              : 'copy'
        }
        return
      }

      const point = target.getRelativePointerPosition()
      if (point === null) return

      if (tool === 'text') {
        // El navegador no debe mover el foco con este clic.
        //
        // Sin esto la nota no se podía escribir, y el motivo era retorcido: el
        // campo se creaba bien, se le daba el foco, y acto seguido el propio
        // clic se lo quitaba al terminar. Eso disparaba su `blur`, que confirma
        // lo escrito; como no había nada escrito, la nota se descartaba y el
        // campo desaparecía. Todo en menos de doscientos milisegundos: parecía
        // que pulsar no hiciera nada.
        event.evt.preventDefault()
        typing = { at: point, value: '' }
        return
      }
      // Un sello y un paso se ponen de un clic, sin arrastrar, y **no quedan
      // seleccionados**.
      //
      // Quedaban, y salía el recuadro de los tiradores encima del que se acababa
      // de poner: al colocar el siguiente, el recuadro saltaba a ese y el
      // anterior volvía a verse normal. Reportado así, y desconcierta con razón
      // —parece que el primer icono se hubiera puesto mal—.
      //
      // Es además el mismo criterio que ya seguían las figuras que se dibujan
      // arrastrando, y que está explicado abajo: dejar algo seleccionado en un
      // modo donde los tiradores no se pueden usar solo estorba. Aquí se había
      // colado la excepción.
      if (tool === 'stamp') {
        const sello = model.createStamp(style, point, glyph, model.nextId(doc))
        commit(model.add(doc, sello))
        return
      }
      if (tool === 'step') {
        const mark = model.createAnnotation('step', style, point, point, model.nextId(doc))
        commit(model.add(doc, mark))
        return
      }
      drawingFrom = point
    })

    target.on('mousemove touchmove', () => {
      if (picking) {
        const point = target.getRelativePointerPosition()
        if (drawingFrom !== null && point !== null) {
          regionDraft = model.boxFrom(drawingFrom, point)
        }
        return
      }

      if (
        drawingFrom === null ||
        tool === 'select' ||
        tool === 'text' ||
        tool === 'step' ||
        tool === 'stamp'
      )
        return

      const point = target.getRelativePointerPosition()
      if (point === null) return

      draftNode?.destroy()
      draftNode = toNode(
        model.createAnnotation(tool, style, drawingFrom, point, 'draft', lienzoVisible()),
        picture ?? undefined,
      )
      draftNode.listening(false)
      uiLayer?.add(draftNode)
      uiLayer?.batchDraw()
    })

    target.on('mouseup touchend', () => {
      if (picking) {
        drawingFrom = null
        // Un recorte de unos pocos píxeles casi siempre es un clic sin querer.
        if (regionDraft !== null && (regionDraft.width < 8 || regionDraft.height < 8)) {
          regionDraft = null
        }
        return
      }

      if (
        drawingFrom === null ||
        tool === 'select' ||
        tool === 'text' ||
        tool === 'step' ||
        tool === 'stamp'
      )
        return

      const point = target.getRelativePointerPosition()
      const from = drawingFrom
      drawingFrom = null
      draftNode?.destroy()
      draftNode = null
      uiLayer?.batchDraw()

      if (point === null) return

      const annotation = model.createAnnotation(
        tool,
        style,
        from,
        point,
        model.nextId(doc),
        lienzoVisible(),
      )
      // Un clic sin arrastre no debe dejar una forma invisible en el documento.
      if (!model.isSubstantial(annotation)) return

      commit(model.add(doc, annotation))
      // Ni la herramienta salta a «seleccionar», ni la figura queda
      // seleccionada.
      //
      // Saltaba, y era lo que más molestaba: dibujar tres rectángulos seguidos
      // obligaba a volver a elegir la herramienta cada vez. Y dejarla
      // seleccionada sin cambiar de herramienta sería peor todavía: saldrían los
      // tiradores de mover y redimensionar en un modo donde no se pueden usar.
      //
      // Quien quiera mover lo que acaba de dibujar tiene el botón de selección a
      // un clic.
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
  }

  // --- Pintado ---

  // Reconstruir la escena y marcar la selección son dos cosas distintas, y
  // separarlas no es una limpieza: es lo que hace que se puedan mover las
  // figuras.
  //
  // Con un solo efecto, pulsar una figura marcaba la selección, eso volvía a
  // disparar el efecto, y `render()` empieza destruyendo todo lo pintado. O sea
  // que el nodo que el usuario tenía bajo el ratón desaparecía en mitad del
  // `mousedown`, y Konva se quedaba sin nada que arrastrar. La figura no se
  // movía. Reproducido: arrastrarla la dejaba exactamente donde estaba.
  //
  // Ahora la escena solo se rehace cuando cambia lo que hay que dibujar.
  $effect(() => {
    void doc
    void picking
    void regionDraft
    render()
  })

  // Y la selección se marca sobre los nodos que ya están, sin tocarlos.
  //
  // Lee `doc` a propósito, para volver a marcarla después de cada
  // reconstrucción: los efectos corren en el orden en que se declaran, así que
  // este va detrás del de arriba y encuentra los nodos ya creados.
  //
  // Lo que **no** puede hacer el de arriba es llamar aquí. Se probó, y volvía a
  // fallar: `syncSelection` lee `selected`, que se deriva de `selectedId`, con
  // lo que la selección volvía a ser una dependencia de la reconstrucción y
  // pulsar una figura seguía destruyéndola bajo el ratón.
  $effect(() => {
    void doc
    void selectedId
    void tool
    syncSelection()
  })

  function render() {
    if (shapeLayer === null || transformer === null) return

    // El fondo enseña solo la región recortada (HU-18) y lleva el acabado
    // (HU-22). Se reconstruye en vez de mutarse porque la silueta la dibuja un
    // `sceneFunc` que se cierra sobre las dos cosas, y las dos viven en el
    // documento: cambian al recortar, al retocar y al deshacer.
    shapeLayer.destroyChildren()

    if (picture !== null) {
      const region = model.sourceRegion(doc, {
        width: picture.naturalWidth,
        height: picture.naturalHeight,
      })

      shapeLayer.add(
        backdropNode(
          picture,
          region,
          doc.effects,
          { turns: doc.turns, zoom: doc.zoom, margin: doc.margin },
          model.visibleSize(doc, {
            width: picture.naturalWidth,
            height: picture.naturalHeight,
          }),
        ),
      )
      fit()
    }

    // Los nodos se guardan por identificador según se crean.
    //
    // Antes se buscaban después con `shapeLayer.findOne('#' + CSS.escape(id))`,
    // y eso **no encontraba nunca nada**: los identificadores son numéricos
    // —«1», «2», «3»— y `CSS.escape('3')` devuelve `\33 `, que es un escape de
    // CSS. El buscador de Konva no entiende escapes: compara la cadena tal cual.
    //
    // Guardando la referencia no hay selector que pueda equivocarse, y además
    // [`syncSelection`] puede marcar la selección sin volver a buscar nada.
    painted.clear()

    for (const annotation of doc.annotations) {
      const node = toNode(
        annotation,
        picture ?? undefined,
        model.stepNumber(doc, annotation.id) ?? undefined,
      )
      painted.set(annotation.id, node)

      // El puntero avisa de que eso se puede coger.
      //
      // Sin esto no hay forma de saber que una figura ya dibujada se puede
      // mover: se ve igual en modo selección que dibujando. Se consulta
      // `draggable()` en el momento y no la herramienta, porque quien la
      // mantiene al día es [`syncSelection`].
      node.on('mouseenter', () => {
        if (node.draggable() && stage !== null) stage.container().style.cursor = 'move'
      })
      node.on('mouseleave', () => {
        if (stage !== null) stage.container().style.cursor = ''
      })

      // La lupa se mueve distinto según por dónde se coja (HU-38): por la
      // zona de origen va entera, por la copia va solo la copia. Se decide al
      // empezar a arrastrar y el nodo lo recuerda, porque al soltar el puntero
      // ya está en otro sitio y el dibujo en vivo también lo necesita.
      if (annotation.kind === 'magnify') {
        node.on('dragstart', () => {
          const point = stage?.getRelativePointerPosition() ?? null
          const grip: model.MagnifierGrip =
            point !== null && model.contains(annotation.box, point) ? 'whole' : 'copy'
          node.setAttr('grip', grip)
        })
      }

      node.on('dragend transformend', () => absorb(annotation, node))

      // Una ocultación enseña los píxeles de debajo, así que al arrastrarla hay
      // que volver a recortar en cada paso. Sin esto, la zona difuminada
      // viajaría con el ratón en vez de revelar lo que va tapando.
      if (model.isMask(annotation) && node instanceof Konva.Image) {
        node.on('dragmove transform', () => recrop(annotation, node))
      }

      shapeLayer.add(node)
    }

    drawRegionOverlay()

    shapeLayer.batchDraw()
  }

  /**
   * Marca qué está seleccionado y qué se puede arrastrar.
   *
   * No toca los nodos: solo les cambia dos banderas y le dice al transformador a
   * cuál agarrarse. Por eso se puede llamar en mitad de un `mousedown` sin que
   * se pierda el arrastre que está empezando.
   */
  function syncSelection() {
    if (transformer === null) return

    for (const node of painted.values()) {
      node.draggable(tool === 'select')
    }

    const node = selectedId === null ? undefined : painted.get(selectedId)

    // El suplente de la zona de origen se rehace en cada sincronización: así
    // sigue a la lupa cuando se mueve o cambia de tamaño, sin un segundo sitio
    // donde guardar su geometría.
    uiLayer?.findOne('#lupa-origen')?.destroy()

    if (selected?.kind === 'magnify' && lupaParte === 'source' && uiLayer !== null) {
      // La zona se estira por donde sea —los ocho tiradores, sin proporción
      // atada—, y la copia la sigue para que lo ampliado no salga deformado.
      // Eso es justo lo que la proporción atada estaba evitando, pero a costa
      // del gesto: ver [`model.resizeMagnifierSource`].
      transformer.keepRatio(false)
      transformer.enabledAnchors(FREE_ANCHORS)
      transformer.nodes([suplenteDelOrigen(selected)])
    } else if (node !== undefined && selected !== null && isResizable(selected)) {
      // Una marca o un sello se escalan por un solo número, así que solo se
      // ofrecen las esquinas y con la proporción atada. El texto suma los
      // tiradores laterales (HU-37): la proporción atada solo rige en las
      // esquinas, y un lado cambia el ancho de la caja sin tocar la letra.
      transformer.keepRatio(isUniform(selected))
      transformer.enabledAnchors(anchorsFor(selected))
      transformer.nodes([node])
    } else {
      transformer.nodes([])
    }

    uiLayer?.batchDraw()
  }

  /**
   * Un rectángulo invisible sobre la zona de origen, para poder agarrarla.
   *
   * Vive en la capa de interfaz y no en la de figuras: no es una anotación, no
   * entra en lo que se exporta y no debe aparecer en el documento. Lo único que
   * aporta es una caja con la geometría de la zona, que es lo que el
   * transformador necesita para colocar sus tiradores.
   *
   * Al soltar, lo que midió el suplente se escribe en `box` y el suplente se
   * rehace desde el modelo. La copia se recalcula a la vez con el mismo
   * aumento: ver [`model.resizeMagnifierSource`].
   */
  function suplenteDelOrigen(lupa: model.Magnifier): Konva.Rect {
    const { box } = lupa
    const suplente = new Konva.Rect({
      id: 'lupa-origen',
      x: box.x,
      y: box.y,
      width: box.width,
      height: box.height,
      // Invisible pero presente: el marco que se ve lo pinta la propia lupa.
      fill: 'transparent',
      draggable: false,
    })

    /** La lupa que describe el suplente tal y como está ahora mismo. */
    const enCurso = (): model.Magnifier =>
      model.resizeMagnifierSource(lupa, {
        x: suplente.x(),
        y: suplente.y(),
        width: suplente.width() * suplente.scaleX(),
        height: suplente.height() * suplente.scaleY(),
      })

    // Mientras el botón sigue pulsado, el dibujo tiene que ir con el ratón.
    //
    // El documento no se toca hasta soltar —si no, cada píxel del gesto
    // entraría en el historial—, así que lo que cambia es el nodo: la zona que
    // pinta y el tamaño de la copia. Sin esto el marco de la zona se quedaba
    // quieto durante todo el arrastre y solo saltaba a su sitio al soltar, que
    // es como se reportó.
    suplente.on('transform', () => {
      const nodo = painted.get(lupa.id)
      if (nodo === undefined) return

      const vivo = enCurso()
      nodo.setAttr(LIVE_SOURCE, vivo.box)
      nodo.position({ x: vivo.inset.x, y: vivo.inset.y })
      nodo.size({ width: vivo.inset.width, height: vivo.inset.height })
      shapeLayer?.batchDraw()
    })

    suplente.on('transformend', () => {
      const vivo = enCurso()
      suplente.scale({ x: 1, y: 1 })
      // El documento manda otra vez; el nodo lo rehace `render` de todas
      // formas, pero dejar el atributo puesto sería un estado a la espera de
      // contradecirlo.
      painted.get(lupa.id)?.setAttr(LIVE_SOURCE, undefined)
      commit(model.replace(doc, vivo))
    })

    uiLayer?.add(suplente)
    return suplente
  }

  /**
   * Dibuja el velo y el marco de la zona elegida.
   *
   * De qué lado va el velo depende de para qué se elige, y no es un detalle
   * estético: al recortar (HU-18) lo que hay que ver con claridad es lo que se
   * queda, así que el velo va por fuera; al quitar un objeto (HU-20) lo que
   * hay que ver es lo que se va, así que va por dentro.
   */
  function drawRegionOverlay() {
    if (uiLayer === null || picture === null) return

    uiLayer.findOne('#crop-veil')?.destroy()
    uiLayer.findOne('#crop-frame')?.destroy()
    if (!picking) return

    const inverted = regionMode === 'heal'

    const visible = model.visibleSize(doc, {
      width: picture.naturalWidth,
      height: picture.naturalHeight,
    })
    const box = regionDraft

    const veil = new Konva.Shape({
      id: 'crop-veil',
      listening: false,
      fill: 'rgba(13, 27, 42, 0.62)',
      sceneFunc: (context, shape) => {
        context.beginPath()
        if (inverted) {
          // Solo la zona elegida: es lo que va a desaparecer.
          if (box !== null) context.rect(box.x, box.y, box.width, box.height)
        } else {
          context.rect(0, 0, visible.width, visible.height)
          if (box !== null) {
            // Un segundo camino en sentido inverso deja el interior sin pintar,
            // por la regla de par e impar: ese hueco es lo que se conserva.
            context.moveTo(box.x, box.y)
            context.lineTo(box.x, box.y + box.height)
            context.lineTo(box.x + box.width, box.y + box.height)
            context.lineTo(box.x + box.width, box.y)
            context.closePath()
          }
        }
        context.fillStrokeShape(shape)
      },
    })
    uiLayer.add(veil)

    if (box !== null) {
      uiLayer.add(
        new Konva.Rect({
          id: 'crop-frame',
          listening: false,
          x: box.x,
          y: box.y,
          width: box.width,
          height: box.height,
          stroke: '#E63946',
          strokeWidth: 2,
          strokeScaleEnabled: false,
          dash: [8, 6],
        }),
      )
    }

    uiLayer.batchDraw()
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
    const placement: model.NodePlacement = {
      x: node.x(),
      y: node.y(),
      scaleX: node.scaleX(),
      scaleY: node.scaleY(),
      // Lo que medía la caja antes del gesto: es de donde sale el ancho nuevo
      // de una nota que nunca lo tuvo fijado (HU-37).
      width: annotation.kind === 'text' ? node.width() : undefined,
    }
    const grip: model.MagnifierGrip = node.getAttr('grip') === 'whole' ? 'whole' : 'copy'
    node.setAttr('grip', undefined)
    const moved = model.applyNodeTransform(
      annotation,
      model.transformFromNode(annotation, placement),
      grip,
    )

    // El modelo ya absorbió la escala; dejarla en el nodo la aplicaría dos veces
    // en cuanto el siguiente arrastre volviera a leerla.
    node.scale({ x: 1, y: 1 })
    commit(model.replace(doc, moved))
  }

  // --- Acciones de la barra ---

  /** Confirma lo que se estaba eligiendo: recortar (HU-18) o quitar (HU-20). */
  function applyRegion() {
    const box = regionDraft
    const mode = regionMode
    cancelRegion()
    if (box === null) return

    selectedId = null
    if (mode === 'crop') commit(model.cropDoc(doc, box))
    else void removeObject(box)
  }

  /** Gira la imagen un cuarto de vuelta (HU-18). */
  function rotate() {
    if (picture === null) return

    selectedId = null
    commit(
      model.rotateDoc(
        doc,
        model.visibleSize(doc, { width: picture.naturalWidth, height: picture.naturalHeight }),
      ),
    )
  }

  function cancelRegion() {
    regionDraft = null
    regionMode = null
  }

  /** Entra en modo de elegir zona, para recortar o para quitar. */
  function startRegion(mode: model.RegionMode) {
    regionMode = mode
    regionDraft = null
    selectedId = null
  }

  /**
   * Quita lo que hay en la zona rellenándola con lo que la rodea (HU-20).
   *
   * El relleno lo calcula Rust y devuelve una **imagen nueva**; el documento
   * pasa a apuntar a ella. Deshacer no necesita nada especial: el documento
   * anterior sigue apuntando a la imagen anterior, que no se ha tocado.
   *
   * La zona llega en coordenadas de lo que se ve, así que hay que sumarle el
   * origen del recorte para hablar en coordenadas de la captura.
   */
  async function removeObject(box: model.Box) {
    if (picture === null) return

    busy = true
    try {
      const origin = model.sourceRegion(doc, {
        width: picture.naturalWidth,
        height: picture.naturalHeight,
      })

      const healed = await healCapture(model.baseOf(doc, outcome.previewPath), {
        x: Math.round(box.x + origin.x),
        y: Math.round(box.y + origin.y),
        width: Math.round(box.width),
        height: Math.round(box.height),
      })

      commit({ ...doc, base: healed })
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      busy = false
    }
  }

  /**
   * Sustituye el contenido por bloques de color (HU-19).
   *
   * El análisis va en Rust; aquí solo se añaden los rectángulos que devuelve.
   * Entran como **un único paso** del historial, así que un deshacer devuelve la
   * captura entera y no bloque a bloque.
   *
   * Van al fondo de la pila: el esquema sustituye a la imagen, no a las flechas
   * y notas que el usuario ya hubiera puesto encima.
   */
  async function simplify() {
    if (picture === null) return

    busy = true
    try {
      const natural = { width: picture.naturalWidth, height: picture.naturalHeight }
      const sketch = await simplifyCapture(outcome.previewPath, doc.crop, detail)
      const blocks = model.sketchAnnotations(
        sketch,
        model.visibleSize(doc, natural),
        Number(model.nextId(doc)),
      )

      selectedId = null
      commit(model.replaceSketch(doc, sketchIds, blocks))
      sketchIds = blocks.map((block) => block.id)
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      busy = false
    }
  }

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

    // Exportar en mitad de un recorte sin confirmar sería ambiguo; se sale del
    // modo y se exporta lo que se ve.
    cancelRegion()

    busy = true
    try {
      const resultado = await exportEdited(await rasteriza(), targets)

      // Guardar termina la edición y sale; copiar no.
      //
      // Los dos comparten `exportTo` porque comparten casi todo —rasterizar el
      // lienzo, mandarlo al backend—, pero significan cosas distintas al acabar.
      // Copiar deja el editor tal cual, con las anotaciones intactas como
      // objetos, y solo confirma con un aviso. Avisar `onexported` al copiar
      // reabría el defecto: cerraba el editor y, de paso, sustituía la captura
      // por la ya aplanada, con lo que se perdía poder seguir editando.
      if (targets.save) {
        onexported(resultado)
      } else if (targets.clipboard) {
        copiado = resultado.copiedToClipboard
          ? 'Versión editada copiada al portapapeles'
          : 'No se pudo copiar; el portapapeles estaba ocupado'
      }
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
      busy = false
    }
  }

  // --- Ampliar la vista (HU-36) ---

  /**
   * Cambia la ampliación manteniendo quieto un punto del lienzo.
   *
   * `focus` va en píxeles de la ventana. Sin él se mantiene el centro de lo
   * que se ve: es lo que espera quien pulsa el botón de la barra. Con él —la
   * rueda— se mantiene lo que hay bajo el puntero, que es donde está mirando.
   */
  function ampliar(next: number, focus?: { x: number; y: number }) {
    const target = model.clampViewZoom(next)
    if (target === vista || canvasEl === null) return

    const rect = canvasEl.getBoundingClientRect()
    const anchor = focus
      ? { x: focus.x - rect.left, y: focus.y - rect.top }
      : { x: canvasEl.clientWidth / 2, y: canvasEl.clientHeight / 2 }
    const before = { x: canvasEl.scrollLeft + anchor.x, y: canvasEl.scrollTop + anchor.y }
    const ratio = target / vista

    vista = target
    fit()

    // El desplazamiento se corrige una vez el lienzo ya mide lo nuevo, que es
    // inmediato: Konva fija el tamaño del contenedor al cambiar el escenario.
    canvasEl.scrollLeft = before.x * ratio - anchor.x
    canvasEl.scrollTop = before.y * ratio - anchor.y
  }

  /** Vuelve a la imagen entera en la ventana. */
  function ajustarVista() {
    ampliar(1)
  }

  /** Ctrl + rueda amplía alrededor del puntero; la rueda sola desplaza. */
  function onwheel(event: WheelEvent) {
    if (!(event.ctrlKey || event.metaKey)) return
    event.preventDefault()

    const direction = event.deltaY < 0 ? 'in' : 'out'
    ampliar(model.stepViewZoom(vista, direction), { x: event.clientX, y: event.clientY })
  }

  // --- Teclado ---

  function onkeydown(event: KeyboardEvent) {
    // Mientras se escribe una nota, el teclado es de la nota.
    if (typing !== null) return

    const control = event.ctrlKey || event.metaKey

    // Ampliar con el teclado, como en un navegador: Ctrl y más, menos o cero.
    if (control && (event.key === '+' || event.key === '=')) {
      event.preventDefault()
      ampliar(model.stepViewZoom(vista, 'in'))
      return
    }
    if (control && event.key === '-') {
      event.preventDefault()
      ampliar(model.stepViewZoom(vista, 'out'))
      return
    }
    if (control && event.key === '0') {
      event.preventDefault()
      ajustarVista()
      return
    }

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
      if (picking) cancelRegion()
      else if (selectedId !== null) selectedId = null
      else onclose()
      return
    }

    // Atajos de herramienta. Van con la tecla suelta, sin modificador, como en
    // cualquier editor gráfico; por eso se descartan las combinaciones antes.
    if (control || event.altKey) return

    // Recortar y quitar no son herramientas de dibujo, así que van aparte del
    // mapa: no crean una anotación, piden una zona y hacen algo con ella.
    const REGIONS: Record<string, model.RegionMode> = { c: 'crop', q: 'heal' }
    const region = REGIONS[event.key.toLowerCase()]
    if (region !== undefined) {
      event.preventDefault()
      startRegion(region)
      return
    }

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
    s: 'step',
    b: 'blur',
    p: 'pixelate',
    x: 'redact',
    h: 'highlight',
    m: 'stamp',
    z: 'magnify',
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
    selectedKind={selected?.kind ?? null}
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
    turns={doc.turns}
    zoom={doc.zoom}
    margin={doc.margin}
    onrotate={rotate}
    onzoom={(next) => commit(model.resizeDoc(doc, next))}
    onmargin={(next) => commit(model.extendDoc(doc, next))}
    {regionMode}
    canApplyRegion={regionDraft !== null}
    onregion={startRegion}
    onapplyregion={applyRegion}
    oncancelregion={cancelRegion}
    effects={doc.effects}
    oneffects={(next) => commit({ ...doc, effects: next })}
    {glyph}
    onglyph={(next) => {
      glyph = next
    }}
    {detail}
    ondetail={(next) => {
      detail = next
    }}
    onsimplify={() => void simplify()}
    oncopyoriginal={() => void copiaElOriginal()}
    {vista}
    onvista={(next) => ampliar(next)}
    onfitview={ajustarVista}
    rutaDelArchivo={outcome.savedPath}
    oncopypath={() => void copiaLaRuta()}
    {onclose}
  />

  <!--
    La edición como algo que se guarda y se deshace, no como una imagen nueva
    (HU-15).

    Va fuera de la barra de herramientas a propósito: aquello son formas de
    dibujar y esto son cosas que le pasan a la captura. Mezclarlas haría que
    «volver al original» pareciera otro lápiz.

    Solo aparece cuando la captura viene de la biblioteca: una recién hecha que
    todavía no se ha guardado no tiene contra qué guardar la edición.
  -->
  {#if sePuedeGuardar}
    <div class="version">
      <span class="rotulo">Esta captura</span>

      <button
        type="button"
        class="btn btn-primario btn-compacto"
        disabled={guardando || sinEditar}
        onclick={() => void guardaLaEdicion()}
      >
        <Icono nombre="guardar" />
        {guardando ? 'Guardando…' : 'Guardar edición'}
      </button>

      {#if hayGuardadoDistinto}
        <button
          type="button"
          class="btn btn-compacto"
          disabled={guardando}
          title="Descarta lo hecho desde la última vez que guardaste"
          onclick={recuperaLaEdicion}
        >
          <Icono nombre="deshacer" />
          Volver a la última edición
        </button>
      {/if}

      {#if guardado !== null || !sinEditar}
        <button
          type="button"
          class="btn btn-compacto btn-peligro"
          disabled={guardando}
          title="Quita todo lo dibujado. El archivo nunca se modificó."
          onclick={() => void vuelveAlOriginal()}
        >
          <Icono nombre="revertir" />
          Volver al original
        </button>
      {/if}

      <span class="nota">
        {guardado === null
          ? 'Lo que dibujes se guarda aparte: el archivo no se modifica.'
          : 'Hay una edición guardada. El archivo sigue siendo el original.'}
      </span>
    </div>
  {/if}

  <div
    class="canvas"
    class:drawing={tool !== 'select' || picking}
    class:ampliada={vista > 1}
    bind:this={canvasEl}
    {onwheel}
  >
    {#if copiado !== null}
      <!-- Confirma que se copió, ya que el editor ya no se cierra al hacerlo. -->
      <p class="copiado" role="status">{copiado}</p>
    {/if}

    <!--
      La marca va **encima del lienzo, no dentro** (HU-32).

      Aquí se ve pero no se dibuja: no entra en el documento ni en lo que Konva
      rasteriza al exportar, así que anotar sobre una captura marcada no hornea
      la marca en el resultado. La pone el backend al entregar, igual que en la
      vista previa.

      Sin esto el editor enseñaba la imagen limpia y parecía que la marca se
      hubiera apagado sola al pulsar «Anotar».

      El envoltorio no es decorativo: el `div` del escenario **lo gestiona
      Konva**, y lo que se meta dentro desaparece —se probó, y de los dos hijos
      solo sobrevivía el suyo—. La capa va como hermana, sobre un contenedor
      que tiene exactamente el tamaño del lienzo.
    -->
    <div class="lienzo">
      <div class="stage" bind:this={host}></div>
      <Marca {marca} {logo} />

      {#if typing !== null}
        <!--
          El campo se coloca sobre el lienzo en el punto donde se hizo clic.

          Va dentro del envoltorio del lienzo, y no del contenedor de fuera,
          para que sus coordenadas sean las del escenario: así cae en el mismo
          sitio con la vista ampliada y desplazada (HU-36). El margen del
          acabado (HU-22) desplaza el origen de la imagen y hay que sumarlo.
        -->
        <input
          class="typing"
          style="left: {(typing.at.x + model.frameMargin(doc.effects)) * scale}px;
                 top: {(typing.at.y + model.frameMargin(doc.effects)) * scale}px;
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

  <!--
    La ruta, debajo de la imagen y pegada a ella: se lee como el pie de la
    captura, que es lo que es. Antes iba encima, entre la barra y el lienzo, y
    separaba los controles de aquello sobre lo que actúan.

    Seleccionable con el ratón a propósito: el resto de la interfaz no se
    selecciona como una página web, y la ruta es justo lo que uno quiere arrastrar
    para pegarlo en otro sitio. El botón de copiarla está arriba, en la barra, con
    las demás acciones.
  -->
  {#if outcome.savedPath}
    <div class="archivo">
      <span class="rotulo">Archivo</span>
      <span class="ruta data selectable" title={outcome.savedPath}>{outcome.savedPath}</span>
    </div>
  {/if}
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    flex: 1;
    min-height: 0;
  }

  /* La fila de la edición guardada (HU-15). */
  .version {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  .version .rotulo {
    color: var(--text-muted);
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  /* La barra se separa de la de herramientas con una línea, no solo con el hueco:
     son dos cosas distintas —formas de dibujar arriba, cosas que le pasan a la
     captura aquí— y el comentario de arriba dice por qué no deben confundirse. */
  .version {
    padding-top: var(--space-3);
    border-top: 1px solid var(--line);
  }

  /* La nota explica que el archivo no se toca; es lo que quita el miedo a
     pulsar «Volver al original», así que no puede quedar escondida. */
  .version .nota {
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  /*
   * El pie de la imagen: rótulo y ruta.
   *
   * El margen negativo se come el hueco que `.editor` pone entre sus filas, para
   * que el pie quede pegado al cuadro de la imagen y se lea como suyo. Con el
   * hueco entero flotaba a media distancia y parecía otra fila más.
   */
  .archivo {
    display: flex;
    gap: var(--space-2);
    align-items: baseline;
    min-width: 0;
    margin-top: calc(var(--space-3) * -1 + var(--space-1));
    padding: 0 var(--space-1);
  }

  .archivo .rotulo {
    color: var(--text-muted);
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .archivo .ruta {
    flex: 1;
    min-width: 0;
    color: var(--text-secondary);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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

  /* El aviso de «copiado» flota arriba, sobre el lienzo, y no empuja nada:
     aparece y se va sin mover la imagen que se está anotando. */
  .copiado {
    position: absolute;
    top: var(--space-3);
    z-index: 20;
    margin: 0;
    padding: var(--space-1) var(--space-3);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    color: var(--text-primary);
    font-size: var(--text-sm);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.3);
    pointer-events: none;
  }

  /* El cursor dice qué va a pasar al pulsar: cruz para dibujar, flecha para elegir. */
  .canvas.drawing :global(canvas) {
    cursor: crosshair;
  }

  /*
   * Con la vista ampliada (HU-36) el lienzo es más grande que el contenedor y
   * se desplaza dentro de él. `margin: auto` en el lienzo lo centra cuando
   * cabe y lo alinea al principio cuando no: con `align-items: center` el
   * borde de arriba de un lienzo alto quedaba fuera de alcance de la barra.
   */
  .canvas.ampliada {
    align-items: flex-start;
    justify-content: flex-start;
    overflow: auto;
  }

  .canvas.ampliada .lienzo,
  .canvas.ampliada .stage {
    max-width: none;
    max-height: none;
  }

  .canvas.ampliada .lienzo {
    margin: auto;
  }

  /* Envuelve al escenario para poder poner la marca encima sin meterla en el
     contenedor de Konva. Se ajusta al lienzo porque no tiene tamaño propio. */
  .lienzo {
    position: relative;
    display: flex;
    flex: none;
    max-width: 100%;
    max-height: 100%;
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
