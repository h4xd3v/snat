/**
 * La imagen de fondo del editor y su acabado (HU-22).
 *
 * # Por qué un nodo a medida y no una `Konva.Image`
 *
 * `Konva.Image` sabe hacer esquinas redondeadas, borde y sombra, pero no sabe
 * recortar por un contorno cualquiera, que es lo que pide el borde rasgado.
 * Manteniendo un solo nodo para los cuatro acabados, la silueta es siempre «el
 * camino que toque» y no hay dos formas distintas de dibujar el fondo según qué
 * casilla esté marcada.
 *
 * # El orden de dibujado no es negociable
 *
 * 1. Si hay sombra, se rellena la silueta con un color opaco. Ese relleno no se
 *    llega a ver —la imagen lo tapa— pero es lo que **proyecta la sombra**: una
 *    sombra se calcula a partir de lo que se pinta, y recortar una imagen no
 *    pinta nada que la proyecte.
 * 2. Se recorta a la silueta y se dibuja la imagen.
 * 3. Se traza el borde **encima**. Por debajo, la imagen se comería la mitad de
 *    su grosor.
 */

import Konva from 'konva'

import type { Box, Effects } from './model'
import { shadowOffset, tornEdge } from './model'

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

/**
 * Nodo de fondo con la región visible de la captura y su acabado.
 *
 * `region` es el trozo de la captura original que hay que enseñar (HU-18); el
 * nodo se dibuja siempre en el origen, porque las anotaciones viven en
 * coordenadas de lo visible.
 */
export function backdropNode(
  picture: HTMLImageElement,
  region: Box,
  effects: Effects,
): Konva.Shape {
  const offset = shadowOffset(effects)

  return new Konva.Shape({
    x: 0,
    y: 0,
    width: region.width,
    height: region.height,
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
      const { width, height } = region

      // Una sombra se calcula a partir de lo que se pinta, y recortar una
      // imagen no pinta nada que la proyecte: hace falta rellenar la silueta.
      // Sin sombra no se rellena, para no meter blanco donde la captura era
      // transparente.
      if (effects.shadow > 0) {
        trace(context, width, height, effects)
        context.fillShape(shape)
      }

      context.save()
      trace(context, width, height, effects)
      context.clip()
      context.drawImage(picture, region.x, region.y, width, height, 0, 0, width, height)
      context.restore()

      if (effects.border > 0) {
        trace(context, width, height, effects)
        context.strokeShape(shape)
      }
    },
  })
}

/**
 * Traza la silueta del acabado en el contexto.
 *
 * El rasgado manda sobre las esquinas redondeadas: las dos definen el contorno y
 * combinarlas daría un papel roto con las esquinas limadas, que no se parece a
 * nada.
 */
function trace(
  context: Konva.Context,
  width: number,
  height: number,
  effects: Effects,
): void {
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
