/**
 * La forma de cada sello (HU-16), en un solo sitio.
 *
 * Aquí vive la geometría y nada más: ni Konva, ni DOM, ni colores. Eso es lo que
 * permite que la dibujen los dos que la necesitan sin que ninguno copie las
 * coordenadas del otro:
 *
 * - `shapes.ts` la traza sobre el lienzo de Konva, que es lo que acaba estampado
 *   en la imagen exportada.
 * - La barra del editor la convierte a un `<path>` de SVG para el botón, con
 *   `pathDelSello`.
 *
 * Antes el botón enseñaba el carácter Unicode correspondiente —`✔`, `✘`, `⚠`,
 * `★`, `☠`— y el lienzo dibujaba estos trazados. No eran la misma forma: el
 * botón prometía el dibujo de la fuente instalada y se estampaba otro. Ahora el
 * botón enseña exactamente lo que se va a pintar, porque sale de aquí.
 */

import type { SelloTrazado } from './model'

/**
 * Lo que `trazaElSello` necesita de un lienzo.
 *
 * Son los cinco métodos que usa, y los declara de forma estructural para no
 * depender de Konva: `Konva.Context` los cumple, un `CanvasRenderingContext2D`
 * también, y la grabadora de aquí abajo también. Así este módulo se puede probar
 * sin navegador.
 */
export interface Lienzo {
  beginPath(): void
  moveTo(x: number, y: number): void
  lineTo(x: number, y: number): void
  arc(
    x: number,
    y: number,
    radius: number,
    startAngle: number,
    endAngle: number,
    counterclockwise?: boolean,
  ): void
  closePath(): void
}

/**
 * Traza el icono en un cuadrado de lado 2 centrado en el origen.
 *
 * El contexto llega ya escalado, así que aquí se piensa en proporciones y no en
 * píxeles.
 */
export function trazaElSello(context: Lienzo, glyph: SelloTrazado): void {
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

    case 'skull': {
      // Una calavera, el signo común de peligro: cráneo redondo, mandíbula
      // con dientes, y los ojos y la nariz calados por dentro.
      //
      // El contorno se recorre en un sentido y los huecos en el contrario,
      // como en el aviso: así quedan sin pintar con la regla del giro.
      const jaw = 0.5
      const chin = 0.9
      const gum = 0.7
      // La mandíbula arranca donde el cráneo corta las paredes de la mandíbula.
      const meet = Math.atan2(0.6245, jaw)

      context.moveTo(-jaw, 0.42)
      context.lineTo(-jaw, chin)
      // Cuatro dientes con tres huecos entre ellos.
      for (const [left, right] of [
        [-0.3, -0.15],
        [-0.075, 0.075],
        [0.15, 0.3],
      ] as const) {
        context.lineTo(left, chin)
        context.lineTo(left, gum)
        context.lineTo(right, gum)
        context.lineTo(right, chin)
      }
      context.lineTo(jaw, chin)
      context.lineTo(jaw, 0.42)
      // Por encima de la cabeza, de derecha a izquierda.
      context.arc(0, -0.2, 0.8, meet, Math.PI - meet, true)
      context.closePath()

      // Ojos y nariz, en el sentido contrario al contorno.
      for (const eye of [-0.3, 0.3]) {
        context.moveTo(eye + 0.2, -0.2)
        context.arc(eye, -0.2, 0.2, 0, Math.PI * 2, false)
        context.closePath()
      }
      context.moveTo(0, 0.08)
      context.lineTo(0.1, 0.3)
      context.lineTo(-0.1, 0.3)
      context.closePath()
      return
    }
  }
}

/** Redondea a cinco decimales y quita el `-0`, para que el `d` salga estable. */
function cifra(valor: number): string {
  const redondeado = Number(valor.toFixed(5))
  return String(redondeado === 0 ? 0 : redondeado)
}

/**
 * Un `Lienzo` que, en vez de pintar, anota lo que se le pide como un `d` de SVG.
 *
 * El único método que no se traduce solo es `arc`. Dos detalles:
 *
 * - En canvas, `arc` traza una línea desde el punto actual hasta donde empieza
 *   el arco; en SVG hay que escribirla, de ahí el `L` cuando ya hay un punto.
 * - Un arco de SVG no puede abarcar la circunferencia entera: con el mismo punto
 *   de partida y de llegada no dibujaría nada. Por eso cada arco se parte en dos
 *   mitades, que además deja `large-arc-flag` siempre en 0 —cada mitad mide como
 *   mucho media vuelta— y evita tener que calcularlo.
 */
class Grabadora implements Lienzo {
  private readonly partes: string[] = []
  private hayPunto = false

  beginPath(): void {
    // El `d` empieza vacío de todas formas.
  }

  moveTo(x: number, y: number): void {
    this.partes.push(`M${cifra(x)} ${cifra(y)}`)
    this.hayPunto = true
  }

  lineTo(x: number, y: number): void {
    this.partes.push(`L${cifra(x)} ${cifra(y)}`)
    this.hayPunto = true
  }

  arc(
    x: number,
    y: number,
    radius: number,
    startAngle: number,
    endAngle: number,
    counterclockwise = false,
  ): void {
    const vuelta = Math.PI * 2
    let delta = endAngle - startAngle

    // Canvas normaliza el recorrido según el sentido pedido.
    if (counterclockwise) {
      while (delta > 0) delta -= vuelta
      if (delta < -vuelta) delta = -vuelta
    } else {
      while (delta < 0) delta += vuelta
      if (delta > vuelta) delta = vuelta
    }

    const punto = (angulo: number): [number, number] => [
      x + radius * Math.cos(angulo),
      y + radius * Math.sin(angulo),
    ]

    const [x0, y0] = punto(startAngle)
    if (this.hayPunto) this.partes.push(`L${cifra(x0)} ${cifra(y0)}`)
    else this.moveTo(x0, y0);

    const barrido = counterclockwise ? 0 : 1
    for (const mitad of [startAngle + delta / 2, startAngle + delta]) {
      const [px, py] = punto(mitad)
      this.partes.push(
        `A${cifra(radius)} ${cifra(radius)} 0 0 ${barrido} ${cifra(px)} ${cifra(py)}`,
      )
    }
    this.hayPunto = true
  }

  closePath(): void {
    this.partes.push('Z')
  }

  get d(): string {
    return this.partes.join(' ')
  }
}

/**
 * El sello como un `d` de SVG, en el cuadrado `-1 -1 2 2`.
 *
 * El `viewBox` que le corresponde es `-1 -1 2 2`, el mismo cuadrado de lado 2
 * centrado en el origen en el que piensa `trazaElSello`.
 *
 * **No le pongas `fill-rule="evenodd"`.** Los huecos —los ojos de la calavera, la
 * admiración del aviso— están calados recorriendo el contorno en un sentido y el
 * hueco en el contrario, que es lo que aprovecha la regla `nonzero`: la de por
 * defecto en canvas y también en SVG. Dejarla como viene es justamente lo que
 * hace que el botón y el lienzo pinten lo mismo.
 */
export function pathDelSello(glyph: SelloTrazado): string {
  const grabadora = new Grabadora()
  trazaElSello(grabadora, glyph)
  return grabadora.d
}
