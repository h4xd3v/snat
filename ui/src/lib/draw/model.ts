/**
 * Trazos del lápiz de pantalla y su desvanecido (HU-13).
 *
 * # Por qué se desvanecen solos
 *
 * Dibujar sobre la pantalla mientras se graba sirve para señalar algo *ahora*.
 * Si el trazo se quedara, a los diez segundos la pantalla sería una maraña de
 * marcas viejas tapando lo que se está explicando, y el usuario tendría que
 * acordarse de borrar. Desvaneciéndose solos, la pantalla se limpia sin que
 * nadie haga nada.
 *
 * Aquí está solo el cálculo —qué se ve y cuánto—, sin lienzo ni `window`, para
 * poder comprobarlo con números.
 */

/** Un punto en píxeles de la ventana. */
export interface Point {
  x: number
  y: number
}

/** Un trazo del lápiz. */
export interface Stroke {
  points: Point[]
  color: string
  width: number
  /**
   * Cuándo se soltó, en milisegundos.
   *
   * `null` mientras se está dibujando: un trazo en curso no se desvanece por
   * mucho que se tarde en hacerlo.
   */
  finishedAt: number | null
}

/** Cuánto se queda un trazo a plena vista antes de empezar a irse, en ms. */
export const HOLD = 1500

/** Cuánto tarda en irse del todo una vez empieza, en ms. */
export const FADE = 2000

/**
 * Cómo de visible está un trazo.
 *
 * Devuelve de 1 —entero— a 0 —ya no está—.
 */
export function opacityOf(stroke: Stroke, now: number, hold = HOLD, fade = FADE): number {
  // Un trazo que aún se está dibujando se ve entero, tarde lo que tarde.
  if (stroke.finishedAt === null) return 1

  const age = now - stroke.finishedAt
  if (age <= hold) return 1
  if (age >= hold + fade) return 0

  return 1 - (age - hold) / fade
}

/**
 * Quita los trazos que ya no se ven.
 *
 * Sin esto la lista crecería sin parar durante toda la grabación, y el lienzo
 * se redibuja entero en cada fotograma.
 */
export function prune(strokes: Stroke[], now: number, hold = HOLD, fade = FADE): Stroke[] {
  return strokes.filter((stroke) => opacityOf(stroke, now, hold, fade) > 0)
}

/**
 * `true` si el trazo tiene algo que dibujar.
 *
 * Un clic sin arrastre deja un solo punto, que no pinta nada y solo ocuparía
 * sitio en la lista.
 */
export function isDrawable(stroke: Stroke): boolean {
  return stroke.points.length >= 2
}
