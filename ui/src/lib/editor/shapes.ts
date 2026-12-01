/**
 * Traducción de anotaciones a nodos de Konva.
 *
 * Es la única parte del editor que sabe de Konva además del propio componente.
 * No guarda estado: cada vez que el documento cambia, la capa de anotaciones se
 * reconstruye desde cero. Con unas decenas de objetos eso cuesta menos de un
 * fotograma y ahorra todo el sincronizado incremental, que es donde se cuelan
 * los desajustes entre lo que el modelo dice y lo que el lienzo enseña.
 */

import Konva from 'konva'

import { FAMILIA_NERD_UI } from '../icons/nerd-familias'
import { GLIFO_NERD } from '../icons/nerd.generated'
import {
  anchorOf,
  esSelloNerd,
  hasMagnifierFrame,
  readableInk,
  stampRadius,
  stepRadius,
  type Annotation,
  type Box,
  type Magnifier,
  type Mask,
  type Stamp,
  type Step,
} from './model'
import { trazaElSello } from './sellos'

/** Nombre con el que se marcan los nodos de anotación dentro del lienzo. */
export const NODE_NAME = 'annotation'

/**
 * Atributo con el que el editor le pasa al nodo la zona de origen en curso.
 *
 * Arrastrar un tirador de la zona de una lupa no toca el documento hasta que se
 * suelta —si lo tocara, cada píxel del gesto entraría en el historial—, y
 * mientras tanto el nodo seguía dibujando la zona vieja. Se reportó así:
 * «cuando se reajusta el tamaño el borde no se actualiza [...] solo cuando dejo
 * de presionar clic recién se actualiza el cuadro que estoy editando».
 *
 * Con esto el nodo dibuja lo que diga el atributo mientras exista, y vuelve al
 * documento en cuanto el editor lo borra al soltar.
 */
export const LIVE_SOURCE = 'zonaViva'

/**
 * Zona sensible mínima al pulsar sobre un trazo, en píxeles.
 *
 * Una línea de 2 px es casi imposible de acertar con el ratón. Konva permite
 * ensanchar el área de detección sin engordar el trazo dibujado.
 */
const MIN_HIT_WIDTH = 14

/** Tipografía del texto; la misma que usa el resto de la interfaz. */
const FONT = 'Inter, system-ui, sans-serif'

/**
 * Construye el nodo que dibuja una anotación.
 *
 * Las coordenadas son las de la imagen capturada: el escenario ya lleva
 * aplicado el factor de ajuste a la ventana, así que aquí no hay que escalar
 * nada.
 *
 * `backdrop` es la captura de fondo. Solo la necesitan las ocultaciones de
 * HU-17: difuminar exige tener los píxeles que hay debajo, y un rectángulo o
 * una flecha no.
 */
export function toNode(
  annotation: Annotation,
  backdrop?: HTMLImageElement,
  stepNumber?: number,
): Konva.Shape {
  if (annotation.kind === 'blur' || annotation.kind === 'pixelate') {
    return maskNode(annotation, backdrop)
  }
  if (annotation.kind === 'step') {
    return stepNode(annotation, stepNumber ?? 1)
  }
  if (annotation.kind === 'stamp') {
    return stampNode(annotation)
  }
  if (annotation.kind === 'magnify') {
    return magnifierNode(annotation, backdrop)
  }
  if (annotation.kind === 'redact') {
    const { box } = annotation
    return new Konva.Rect({
      id: annotation.id,
      name: NODE_NAME,
      x: box.x,
      y: box.y,
      width: box.width,
      height: box.height,
      // Sin trazo y con relleno opaco: lo que se busca es que no se vea nada,
      // no señalar la zona.
      fill: annotation.style.color,
    })
  }

  return drawnNode(annotation)
}

/**
 * Recorta la captura de fondo y le aplica el filtro que toque.
 *
 * El nodo es la propia imagen de fondo recortada a la caja, no una figura
 * encima: así el filtro trabaja sobre los píxeles reales y lo que se ve es lo
 * que acabará en el archivo.
 *
 * Sin `backdrop` —la imagen aún no cargó— se cae a un bloque sólido. Es más
 * seguro que dejar la zona transparente y que el usuario crea que ya está tapada.
 */
function maskNode(annotation: Mask, backdrop?: HTMLImageElement): Konva.Shape {
  const { box } = annotation
  const placement = {
    id: annotation.id,
    name: NODE_NAME,
    x: box.x,
    y: box.y,
    width: box.width,
    height: box.height,
  };

  if (backdrop === undefined) {
    return new Konva.Rect({ ...placement, fill: '#0D1B2A' })
  }

  const node = new Konva.Image({
    ...placement,
    image: backdrop,
    crop: { x: box.x, y: box.y, width: box.width, height: box.height },
  })

  applyMaskFilter(node, annotation)
  return node
}

/**
 * Aplica el filtro de una ocultación y deja el nodo listo para dibujarse.
 *
 * Konva solo pasa filtros sobre nodos cacheados, así que hay que rehacer la
 * caché cada vez que cambia la zona o la intensidad.
 */
export function applyMaskFilter(node: Konva.Image, annotation: Mask) {
  const strength = Math.max(1, annotation.style.maskStrength)

  if (annotation.kind === 'pixelate') {
    node.filters([Konva.Filters.Pixelate])
    node.pixelSize(strength)
  } else {
    node.filters([Konva.Filters.Blur])
    node.blurRadius(strength)
  }

  // Una caja de menos de un píxel no se puede cachear y Konva avisa por consola.
  if (node.width() >= 1 && node.height() >= 1) {
    node.cache()
  }
}

/**
 * Dibuja una marca de paso: un disco con su número dentro (HU-16).
 *
 * Va en una sola figura con su propio pintado en vez de un grupo con un círculo
 * y un texto. Un grupo obligaría a centrar el texto a mano cada vez que cambia
 * el número —«1» y «10» no miden lo mismo— y aquí el lienzo lo centra solo.
 */
/**
 * Caja propia de una figura dibujada centrada en su origen.
 *
 * Konva saca de `getSelfRect` el recuadro de selección y los tiradores, y para
 * una `Shape` sin `width` ni `height` devuelve **cero**: las marcas de paso y los
 * sellos se dibujan con `arc(0, 0, radio)`, así que su caja medía 1×1 px en el
 * centro del círculo. Los tiradores salían amontonados en un punto, sin relación
 * con el tamaño del número, y como el editor descarta las cajas de menos de 5 px
 * (`boundBoxFunc`), redimensionar desde ahí casi no respondía.
 *
 * No se arregla poniéndoles `width`/`height`: eso movería el origen del dibujo y
 * `at` dejaría de ser el centro. Se arregla declarando la caja que de verdad
 * ocupan.
 */
function centeredSelfRect(radius: number) {
  return () => ({ x: -radius, y: -radius, width: radius * 2, height: radius * 2 })
}

function stepNode(annotation: Step, number: number): Konva.Shape {
  const radius = stepRadius(annotation.style)
  const label = String(number)

  const node = new Konva.Shape({
    id: annotation.id,
    name: NODE_NAME,
    x: annotation.at.x,
    y: annotation.at.y,
    fill: annotation.style.color,
    stroke: readableInk(annotation.style.color),
    strokeWidth: Math.max(1, radius / 10),
    sceneFunc: (context, shape) => {
      context.beginPath()
      context.arc(0, 0, radius, 0, Math.PI * 2, false)
      context.closePath()
      context.fillStrokeShape(shape)

      context.fillStyle = readableInk(annotation.style.color)
      context.font = `600 ${Math.round(radius * 1.15)}px ${FONT}`
      context.textAlign = 'center'
      context.textBaseline = 'middle'
      // El desplazamiento compensa que la línea base de una cifra no cae
      // exactamente en el centro óptico del disco.
      context.fillText(label, 0, radius * 0.06)
    },
    hitFunc: (context, shape) => {
      context.beginPath()
      context.arc(0, 0, radius, 0, Math.PI * 2, false)
      context.closePath()
      context.fillStrokeShape(shape)
    },
  })

  node.getSelfRect = centeredSelfRect(radius)
  return node
}

/**
 * Lupa (HU-38): la zona de origen repetida más grande en la copia.
 *
 * El nodo **es la copia**: su posición y tamaño son los del recuadro ampliado,
 * que es lo que se arrastra y se estira. La zona de origen y la línea que las
 * une se pintan fuera del nodo, en coordenadas relativas a él; Konva no
 * recorta lo que un `sceneFunc` dibuja fuera de su caja, y el área sensible
 * sigue siendo solo la copia, que es lo que se quiere agarrar.
 *
 * Se recorta la captura de fondo igual que las ocultaciones: con los píxeles
 * reales, para que lo ampliado sea exactamente lo que hay. Sin fondo todavía
 * se pinta un bloque, para que el hueco no parezca un fallo.
 */
function magnifierNode(annotation: Magnifier, backdrop?: HTMLImageElement): Konva.Shape {
  const { box, inset, style } = annotation
  const thin = Math.max(1, style.strokeWidth / 2)
  const framed = hasMagnifierFrame(style)

  /**
   * La zona de origen que toca pintar ahora mismo.
   *
   * Casi siempre es la del documento; mientras se arrastra un tirador de la
   * zona, la que el editor haya dejado en el nodo. Ver [`LIVE_SOURCE`].
   */
  const sourceBox = (shape: Konva.Shape): Box =>
    (shape.getAttr(LIVE_SOURCE) as Box | undefined) ?? box

  /**
   * La zona de origen en coordenadas del nodo, según cómo se esté arrastrando.
   *
   * Cogida por la zona, la lupa entera viaja con el nodo y la zona se dibuja
   * a su distancia fija. Cogida por la copia —o en reposo—, la zona se queda
   * en su sitio de la imagen aunque el nodo se mueva o se estire, así que se
   * calcula desde la posición y la escala actuales del nodo.
   */
  const sourceIn = (shape: Konva.Shape) => {
    const zone = sourceBox(shape)
    if (shape.getAttr('grip') === 'whole') {
      return { x: zone.x - inset.x, y: zone.y - inset.y, width: zone.width, height: zone.height }
    }
    const sx = shape.scaleX() || 1
    const sy = shape.scaleY() || 1
    return {
      x: (zone.x - shape.x()) / sx,
      y: (zone.y - shape.y()) / sy,
      width: zone.width / sx,
      height: zone.height / sy,
    }
  }

  return new Konva.Shape({
    id: annotation.id,
    name: NODE_NAME,
    x: inset.x,
    y: inset.y,
    width: inset.width,
    height: inset.height,
    sceneFunc: (context, shape) => {
      const width = shape.width()
      const height = shape.height()
      const source = sourceIn(shape)

      if (framed) {
        context.setAttr('strokeStyle', style.color)
        context.setAttr('lineJoin', 'round')

        // La línea que las une va primero, para que la copia la tape.
        context.setAttr('lineWidth', thin)
        context.beginPath()
        context.moveTo(source.x + source.width / 2, source.y + source.height / 2)
        context.lineTo(width / 2, height / 2)
        context.stroke()

        // El marco de la zona de origen, fino: señala sin tapar.
        context.beginPath()
        context.rect(source.x, source.y, source.width, source.height)
        context.stroke()
      }

      if (backdrop === undefined) {
        context.setAttr('fillStyle', '#0D1B2A')
        context.fillRect(0, 0, width, height)
      } else {
        const zone = sourceBox(shape)
        context.drawImage(backdrop, zone.x, zone.y, zone.width, zone.height, 0, 0, width, height)
      }

      if (framed) {
        // El marco de la copia, con el grosor de la barra.
        context.setAttr('lineWidth', style.strokeWidth)
        context.beginPath()
        context.rect(0, 0, width, height)
        context.stroke()
      }
    },
    hitFunc: (context, shape) => {
      // Se agarra por la copia y, con marco, también por la zona de origen.
      // Por dónde se coja decide qué se mueve: ver `applyNodeTransform`. Sin
      // marco la zona no se ve, y lo que no se ve no se agarra.
      const source = sourceIn(shape)
      context.beginPath()
      context.rect(0, 0, shape.width(), shape.height())
      if (framed) context.rect(source.x, source.y, source.width, source.height)
      context.closePath()
      context.fillStrokeShape(shape)
    },
  })
}

/** Construye el nodo de una anotación de trazo: flechas, cajas y texto. */
/**
 * Opacidad del resaltador (HU-22).
 *
 * Bastante para que se vea el trazo y poca para que el texto de debajo siga
 * leyéndose, que es la única razón de existir de un resaltador.
 */
/**
 * Sello gráfico (HU-16).
 *
 * Se dibuja con trazos en vez de con una imagen: así vale a cualquier tamaño sin
 * pixelarse, y el color sale del que el usuario tenga elegido en la barra.
 *
 * Todos los iconos se describen dentro de un cuadrado de lado 2 centrado en el
 * origen, y se escalan por el radio. Así añadir uno es escribir su trazo y no
 * volver a pensar dónde va.
 */
function stampNode(annotation: Stamp): Konva.Shape {
  const radius = stampRadius(annotation.style)
  const ink = annotation.style.color
  // Un contorno del color contrario hace que el sello se lea igual sobre una
  // pantalla clara que sobre una oscura.
  const outline = readableInk(ink)

  const node = new Konva.Shape({
    id: annotation.id,
    name: NODE_NAME,
    x: annotation.at.x,
    y: annotation.at.y,
    fill: ink,
    stroke: outline,
    strokeWidth: Math.max(1, radius / 12),
    sceneFunc: (context, shape) => {
      const { glyph } = annotation
      if (esSelloNerd(glyph)) {
        glifoDelSello(context, GLIFO_NERD[glyph], radius, ink, outline)
        return
      }
      context.save()
      context.scale(radius, radius)
      trazaElSello(context, glyph)
      context.restore()
      context.fillStrokeShape(shape)
    },
    hitFunc: (context, shape) => {
      // El área sensible es el círculo que lo envuelve: perseguir la punta de un
      // aspa con el ratón sería un castigo.
      context.beginPath()
      context.arc(0, 0, radius, 0, Math.PI * 2, false)
      context.closePath()
      context.fillStrokeShape(shape)
    },
  })

  // Por lo mismo que la marca de paso: el sello se dibuja centrado en su origen
  // y sin esto su recuadro de selección sería un punto.
  node.getSelfRect = centeredSelfRect(radius)
  return node
}

/**
 * Pinta un sello que es un glifo de Nerd Fonts, centrado en el origen.
 *
 * Se centra por la tinta medida y no con `textAlign`/`textBaseline`: esos
 * centran la caja de la letra, y cada glifo ocupa un trozo distinto de la suya,
 * así que un corazón y una flecha saldrían descolocados uno respecto del otro
 * y respecto del círculo por el que se agarran.
 *
 * El contorno va antes que el relleno para que no se coma el dibujo: a la
 * inversa, medio grosor de trazo quedaría por dentro del glifo.
 */
function glifoDelSello(
  context: Konva.Context,
  glifo: string,
  radius: number,
  ink: string,
  outline: string,
) {
  context.font = `${Math.round(radius * 2)}px '${FAMILIA_NERD_UI}'`
  context.textAlign = 'left'
  context.textBaseline = 'alphabetic'

  const medida = context.measureText(glifo)
  const x = (medida.actualBoundingBoxLeft - medida.actualBoundingBoxRight) / 2
  const y = (medida.actualBoundingBoxAscent - medida.actualBoundingBoxDescent) / 2

  context.lineJoin = 'round'
  context.lineWidth = Math.max(2, radius / 6)
  context.strokeStyle = outline
  context.strokeText(glifo, x, y)
  context.fillStyle = ink
  context.fillText(glifo, x, y)
}

const HIGHLIGHT_OPACITY = 0.45

function drawnNode(annotation: Annotation): Konva.Shape {
  const { color, strokeWidth, fill, fontSize } = annotation.style
  const common = {
    id: annotation.id,
    name: NODE_NAME,
    stroke: color,
    strokeWidth,
    hitStrokeWidth: Math.max(strokeWidth, MIN_HIT_WIDTH),
    // Sin esto, el trazo se ensancharía al redimensionar en vez de mantenerse.
    strokeScaleEnabled: false,
  }

  switch (annotation.kind) {
    case 'arrow':
      return new Konva.Arrow({
        ...common,
        points: pointsOf(annotation),
        fill: color,
        // Una punta proporcional al trazo se ve igual de bien con 2 px que con 12.
        pointerLength: strokeWidth * 3,
        pointerWidth: strokeWidth * 3,
        lineCap: 'round',
        lineJoin: 'round',
      })

    case 'line':
      return new Konva.Line({ ...common, points: pointsOf(annotation), lineCap: 'round' })

    case 'highlight': {
      // Un rotulador fluorescente no pinta encima: **multiplica**. Por eso el
      // texto que hay debajo se sigue leyendo, en vez de quedar tapado por un
      // rectángulo translúcido de color plano.
      const { box } = annotation
      return new Konva.Rect({
        id: annotation.id,
        name: NODE_NAME,
        x: box.x,
        y: box.y,
        width: box.width,
        height: box.height,
        fill: color,
        opacity: HIGHLIGHT_OPACITY,
        globalCompositeOperation: 'multiply',
      })
    }

    case 'rect': {
      const { box } = annotation
      return new Konva.Rect({
        ...common,
        x: box.x,
        y: box.y,
        width: box.width,
        height: box.height,
        fill: fill ?? undefined,
      })
    }

    case 'ellipse': {
      const { box } = annotation
      const anchor = anchorOf(annotation)
      return new Konva.Ellipse({
        ...common,
        x: anchor.x,
        y: anchor.y,
        radiusX: box.width / 2,
        radiusY: box.height / 2,
        fill: fill ?? undefined,
      })
    }

    case 'blur':
    case 'pixelate':
    case 'redact':
    case 'step':
    case 'stamp':
    case 'magnify':
      // Los trata `toNode` antes de llegar aquí; el compilador necesita la rama.
      throw new Error('esta anotación no se dibuja como trazo')

    case 'text':
      return new Konva.Text({
        id: annotation.id,
        name: NODE_NAME,
        x: annotation.at.x,
        y: annotation.at.y,
        text: annotation.text,
        // Con ancho fijado el texto se parte en líneas para caber (HU-37);
        // sin él, Konva le da el de su línea y la nota mide lo que dice.
        width: annotation.width,
        wrap: annotation.width === undefined ? 'none' : 'word',
        fontSize,
        fontFamily: FONT,
        fontStyle: '600',
        fill: color,
        // Un borde del color opuesto mantiene el texto legible sobre cualquier
        // fondo, que en una captura puede ser cualquier cosa.
        stroke: '#0D1B2A',
        strokeWidth: Math.max(1, fontSize / 16),
        fillAfterStrokeEnabled: true,
      })
  }
}

/** Extremos de un segmento en el formato plano que espera Konva. */
function pointsOf(segment: { from: { x: number; y: number }; to: { x: number; y: number } }) {
  return [segment.from.x, segment.from.y, segment.to.x, segment.to.y]
}

/**
 * `true` si la anotación admite tiradores de redimensión.
 *
 * Todo menos los segmentos, que se redimensionan moviendo sus extremos —otra
 * interacción, todavía pendiente—.
 *
 * # El texto y las marcas también
 *
 * Antes no. El motivo escrito era que «el texto cambia de tamaño desde la
 * barra, no estirándolo, para que el cuerpo de la letra sea un número redondo».
 * Razonable, salvo por un detalle: **ese control de la barra nunca existió**.
 * `fontSize` se quedaba en el 24 por defecto y nada en la interfaz lo tocaba,
 * así que un texto o una marca de paso no se podían agrandar de ninguna manera.
 *
 * Lo reportó el usuario: «al anotar, asignar texto, no puedo cambiar de tamaño
 * ni el texto ni los iconos, solo moverlos».
 *
 * Ahora se estiran como el resto. Ver [`isUniform`] para por qué estas van con
 * proporción fija.
 *
 * # El resaltador entra de paso
 *
 * `highlight` es una caja igual que `rect`, y estaba fuera de la lista sin
 * ningún motivo escrito. Un resaltado que no se puede ajustar es el mismo
 * defecto: se dibuja del tamaño que salga y ahí se queda.
 */
export function isResizable(annotation: Annotation): boolean {
  return annotation.kind !== 'arrow' && annotation.kind !== 'line'
}

/**
 * `true` si la anotación solo debe escalarse manteniendo su proporción.
 *
 * Un rectángulo se estira a lo ancho o a lo alto y sigue siendo un rectángulo.
 * Una letra estirada a lo ancho es una letra deformada, y una marca de paso
 * aplastada deja de ser un círculo. Para estas el tamaño es **uno solo** —el
 * cuerpo de letra—, así que los tiradores se limitan a las esquinas y la
 * escala se resuelve con un único factor.
 */
export function isUniform(annotation: Annotation): boolean {
  return (
    annotation.kind === 'text' ||
    annotation.kind === 'step' ||
    annotation.kind === 'stamp' ||
    // La copia de una lupa estirada solo a lo ancho deformaría lo que amplía.
    annotation.kind === 'magnify'
  )
}

/**
 * Tiradores que se ofrecen para una anotación.
 *
 * Las cajas se estiran por donde sea. Las marcas y los sellos solo por las
 * esquinas, con proporción atada. El texto es las dos cosas a la vez (HU-37):
 * las esquinas escalan la letra y los lados cambian el ancho de la caja, que
 * es lo que hace que el texto se parta en líneas.
 */
export function anchorsFor(annotation: Annotation): string[] {
  if (annotation.kind === 'text') return [...CORNERS, 'middle-left', 'middle-right']
  if (isUniform(annotation)) return [...CORNERS]
  return [...FREE_ANCHORS]
}

/** Las cuatro esquinas: lo mínimo que se ofrece para redimensionar algo. */
const CORNERS = ['top-left', 'top-right', 'bottom-left', 'bottom-right']

/**
 * Los ocho tiradores: una caja que se estira por donde sea.
 *
 * Los usa también la zona de origen de una lupa, que no es una anotación con
 * nodo propio sino un recuadro suplente. Ver [`resizeMagnifierSource`].
 */
export const FREE_ANCHORS = [
  ...CORNERS,
  'top-center',
  'middle-left',
  'middle-right',
  'bottom-center',
]
