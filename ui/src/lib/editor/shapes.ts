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

import {
  anchorOf,
  readableInk,
  stampRadius,
  stepRadius,
  type Annotation,
  type Mask,
  type Stamp,
  type StampGlyph,
  type Step,
} from './model'

/** Nombre con el que se marcan los nodos de anotación dentro del lienzo. */
export const NODE_NAME = 'annotation'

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
function stepNode(annotation: Step, number: number): Konva.Shape {
  const radius = stepRadius(annotation.style)
  const label = String(number)

  return new Konva.Shape({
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

  return new Konva.Shape({
    id: annotation.id,
    name: NODE_NAME,
    x: annotation.at.x,
    y: annotation.at.y,
    fill: ink,
    stroke: outline,
    strokeWidth: Math.max(1, radius / 12),
    sceneFunc: (context, shape) => {
      context.save()
      context.scale(radius, radius)
      traceGlyph(context, annotation.glyph)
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
}

/**
 * Traza el icono en un cuadrado de lado 2 centrado en el origen.
 *
 * El contexto llega ya escalado, así que aquí se piensa en proporciones y no en
 * píxeles.
 */
function traceGlyph(context: Konva.Context, glyph: StampGlyph): void {
  context.beginPath()

  switch (glyph) {
    case 'tick':
      // Un visto: bajada corta y subida larga, con grosor.
      context.moveTo(-0.85, 0.0)
      context.lineTo(-0.3, 0.6)
      context.lineTo(0.85, -0.65)
      context.lineTo(0.6, -0.9)
      context.lineTo(-0.3, 0.15)
      context.lineTo(-0.6, -0.25)
      context.closePath()
      return

    case 'cross': {
      // Un aspa: dos brazos cruzados dibujados como un solo contorno.
      const arm = 0.24
      const tip = 0.85
      const points: [number, number][] = [
        [-tip + arm, -tip],
        [0, -arm * 1.4],
        [tip - arm, -tip],
        [tip, -tip + arm],
        [arm * 1.4, 0],
        [tip, tip - arm],
        [tip - arm, tip],
        [0, arm * 1.4],
        [-tip + arm, tip],
        [-tip, tip - arm],
        [-arm * 1.4, 0],
        [-tip, -tip + arm],
      ]
      context.moveTo(points[0]![0], points[0]![1])
      for (const [x, y] of points.slice(1)) context.lineTo(x, y)
      context.closePath()
      return
    }

    case 'warning':
      // Un triángulo con el hueco de la admiración calado por dentro.
      context.moveTo(0, -0.95)
      context.lineTo(0.95, 0.8)
      context.lineTo(-0.95, 0.8)
      context.closePath()
      // El segundo camino en sentido contrario deja el hueco sin pintar, por la
      // regla de par e impar.
      context.moveTo(-0.11, -0.45)
      context.lineTo(-0.11, 0.2)
      context.lineTo(0.11, 0.2)
      context.lineTo(0.11, -0.45)
      context.closePath()
      context.moveTo(-0.11, 0.36)
      context.lineTo(-0.11, 0.58)
      context.lineTo(0.11, 0.58)
      context.lineTo(0.11, 0.36)
      context.closePath()
      return

    case 'star': {
      // Cinco puntas: se alternan el radio exterior y el interior.
      const points = 5
      const inner = 0.42
      for (let index = 0; index < points * 2; index++) {
        const radius = index % 2 === 0 ? 0.95 : inner
        // Se empieza arriba, que es como se dibuja una estrella a mano.
        const angle = (Math.PI * index) / points - Math.PI / 2
        const x = Math.cos(angle) * radius
        const y = Math.sin(angle) * radius
        if (index === 0) context.moveTo(x, y)
        else context.lineTo(x, y)
      }
      context.closePath()
      return
    }
  }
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
      // Los trata `toNode` antes de llegar aquí; el compilador necesita la rama.
      throw new Error('esta anotación no se dibuja como trazo')

    case 'text':
      return new Konva.Text({
        id: annotation.id,
        name: NODE_NAME,
        x: annotation.at.x,
        y: annotation.at.y,
        text: annotation.text,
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
  return annotation.kind === 'text' || annotation.kind === 'step' || annotation.kind === 'stamp'
}
