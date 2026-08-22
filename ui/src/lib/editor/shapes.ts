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

import { anchorOf, type Annotation } from './model'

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
 */
export function toNode(annotation: Annotation): Konva.Shape {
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
 * Solo las cajas. Un segmento se redimensiona moviendo sus extremos —que es
 * otra interacción, pendiente— y el texto cambia de tamaño desde la barra, no
 * estirándolo, para que el cuerpo de la letra sea un número redondo.
 */
export function isResizable(annotation: Annotation): boolean {
  return annotation.kind === 'rect' || annotation.kind === 'ellipse'
}
