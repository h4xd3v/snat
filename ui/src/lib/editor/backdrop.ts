/**
 * La imagen de fondo del editor: su transformación y su acabado.
 *
 * # Qué dibuja
 *
 * La región visible de la captura (HU-18: recortada, girada, redimensionada y
 * con el lienzo que se le haya ampliado) con el acabado que lleve (HU-22:
 * borde, sombra, esquinas redondeadas o rasgado).
 *
 * # Por qué un nodo a medida y no una `Konva.Image`
 *
 * `Konva.Image` sabe hacer esquinas redondeadas, borde y sombra, pero no sabe
 * recortar por un contorno cualquiera, que es lo que pide el borde rasgado.
 * Manteniendo un solo nodo, la silueta es siempre «el camino que toque» y no hay
 * dos formas distintas de dibujar el fondo según qué casilla esté marcada.
 *
 * # El orden de dibujado no es negociable
 *
 * 1. Si el lienzo está ampliado, se rellena entero: es el papel sobre el que se
 *    apoya la captura.
 * 2. Si hay sombra, se rellena la silueta con un color opaco. Ese relleno no se
 *    llega a ver —la imagen lo tapa— pero es lo que **proyecta la sombra**: una
 *    sombra se calcula a partir de lo que se pinta, y recortar una imagen no
 *    pinta nada que la proyecte.
 * 3. Se recorta a la silueta y se dibuja la imagen, girada y escalada.
 * 4. Se traza el borde **encima**. Por debajo, la imagen se comería la mitad de
 *    su grosor.
 */

import Konva from 'konva'

import type { Box, Effects } from './model'
import { CANVAS_FILL, shadowOffset, tornEdge } from './model'

/**
 * Color de la hoja sobre la que se apoya la captura.
 *
 * Solo se pinta cuando hay sombra, y casi nunca se ve: la captura la tapa
 * entera. Asoma si la captura tiene zonas transparentes —una exportación previa
 * con acabado, por ejemplo—, y ahí es lo correcto: una sombra la proyecta algo
 * opaco, así que si se pide sombra hay una hoja debajo.
 */
const SHADOW_CASTER = '#ffffff'

/** Color de la sombra: el azul oscuro de la marca, no negro puro. */
const SHADOW_COLOR = 'rgba(13, 27, 42, 0.55)'

/**
 * Cuánto muerde el papel rasgado, en píxeles de la imagen.
 *
 * Fijo y no configurable: es un acabado, no un ajuste. Con menos no se nota que
 * está rasgado y con más se come contenido.
 */
const TEAR = 14

/** Lo que HU-18 le hace a la imagen antes de dibujarla. */
export interface Placement {
  /** Giros de un cuarto, de 0 a 3. */
  turns: number
  /** Factor de tamaño. */
  zoom: number
  /** Margen alrededor, en píxeles. */
  margin: number
}

/** Tamaño de lo que se ve, margen incluido. */
export interface Visible {
  width: number
  height: number
}

/**
 * Nodo de fondo con la región visible de la captura, ya transformada.
 *
 * `region` es el trozo de la captura original que hay que enseñar; el nodo cubre
 * todo lo visible, porque las anotaciones viven en esas coordenadas.
 */
export function backdropNode(
  picture: HTMLImageElement,
  region: Box,
  effects: Effects,
  placement: Placement,
  visible: Visible,
): Konva.Shape {
  const offset = shadowOffset(effects)
  // Lo que ocupa la captura dentro del lienzo, ya girada y escalada.
  const drawn = {
    width: visible.width - placement.margin * 2,
    height: visible.height - placement.margin * 2,
  }

  return new Konva.Shape({
    x: 0,
    y: 0,
    width: visible.width,
    height: visible.height,
    listening: false,
    fill: effects.shadow > 0 ? SHADOW_CASTER : undefined,
    stroke: effects.border > 0 ? effects.borderColor : undefined,
    strokeWidth: effects.border,
    // El borde ya va encima de la imagen; con sombra propia se vería un halo
    // duplicado sobre el que proyecta el relleno.
    shadowForStrokeEnabled: false,
    shadowColor: SHADOW_COLOR,
    shadowBlur: effects.shadow,
    shadowOffsetX: offset,
    shadowOffsetY: offset,
    sceneFunc: (context, shape) => {
      if (placement.margin > 0) {
        context.save()
        context.beginPath()
        context.rect(0, 0, visible.width, visible.height)
        context.closePath()
        context.setAttr('fillStyle', CANVAS_FILL)
        context.fill()
        context.restore()
      }

      context.save()
      context.translate(placement.margin, placement.margin)

      if (effects.shadow > 0) {
        trace(context, drawn.width, drawn.height, effects)
        context.fillShape(shape)
      }

      context.save()
      trace(context, drawn.width, drawn.height, effects)
      context.clip()
      paint(context, picture, region, placement, drawn)
      context.restore()

      if (effects.border > 0) {
        trace(context, drawn.width, drawn.height, effects)
        context.strokeShape(shape)
      }

      context.restore()
    },
  })
}

/**
 * Dibuja la captura girada y escalada dentro de su hueco.
 *
 * Se gira alrededor del centro y se dibuja centrada: así el resultado ocupa el
 * hueco entero sea cual sea el giro, sin tener que llevar la cuenta de qué
 * esquina acabó dónde.
 */
function paint(
  context: Konva.Context,
  picture: HTMLImageElement,
  region: Box,
  placement: Placement,
  drawn: Visible,
): void {
  const width = region.width * placement.zoom
  const height = region.height * placement.zoom

  context.save()
  context.translate(drawn.width / 2, drawn.height / 2)
  context.rotate((placement.turns % 4) * (Math.PI / 2))
  // Un lienzo reduce por omisión con calidad `low`, que es bilineal a secas: al
  // encoger una captura a menos de la mitad para que quepa en la ventana se
  // salta píxeles y el texto sale dentado. `high` promedia todos los que caen
  // en cada píxel de destino. Va dentro del `save` porque Konva no lo repone
  // al redimensionar el lienzo, y aquí se fija en cada pintado.
  context.setAttr('imageSmoothingEnabled', true)
  context.setAttr('imageSmoothingQuality', 'high')
  context.drawImage(
    picture,
    region.x,
    region.y,
    region.width,
    region.height,
    -width / 2,
    -height / 2,
    width,
    height,
  )
  context.restore()
}

/**
 * Traza la silueta del acabado en el contexto.
 *
 * El rasgado manda sobre las esquinas redondeadas: las dos definen el contorno y
 * combinarlas daría un papel roto con las esquinas limadas, que no se parece a
 * nada.
 */
function trace(context: Konva.Context, width: number, height: number, effects: Effects): void {
  context.beginPath()

  if (effects.torn) {
    const points = tornEdge({ width, height }, TEAR)
    const first = points[0]
    if (first === undefined) return

    context.moveTo(first.x, first.y)
    for (const point of points.slice(1)) {
      context.lineTo(point.x, point.y)
    }
    context.closePath()
    return
  }

  if (effects.corners > 0) {
    // El radio no puede pasar de la mitad del lado más corto; si no, los arcos
    // se cruzan y el contorno sale del revés.
    const radius = Math.min(effects.corners, width / 2, height / 2)
    context.moveTo(radius, 0)
    context.arcTo(width, 0, width, height, radius)
    context.arcTo(width, height, 0, height, radius)
    context.arcTo(0, height, 0, 0, radius)
    context.arcTo(0, 0, width, 0, radius)
    context.closePath()
    return
  }

  context.rect(0, 0, width, height)
  context.closePath()
}
