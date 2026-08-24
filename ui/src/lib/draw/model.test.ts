import { describe, expect, it } from 'vitest'

import { FADE, HOLD, isDrawable, opacityOf, prune, type Stroke } from './model'

function stroke(finishedAt: number | null, points = 2): Stroke {
  return {
    points: Array.from({ length: points }, (_, index) => ({ x: index, y: index })),
    color: '#E63946',
    width: 6,
    finishedAt,
  }
}

describe('desvanecido del lápiz de pantalla (HU-13)', () => {
  it('un trazo que aún se está dibujando se ve entero', () => {
    // Tardar mucho en soltar no debería empezar a borrar lo que se lleva hecho.
    expect(opacityOf(stroke(null), 999_999)).toBe(1)
  })

  it('recién soltado se sigue viendo entero', () => {
    expect(opacityOf(stroke(1000), 1000)).toBe(1)
    expect(opacityOf(stroke(1000), 1000 + HOLD)).toBe(1)
  })

  it('a mitad del desvanecido se ve a medias', () => {
    const mitad = opacityOf(stroke(0), HOLD + FADE / 2)

    expect(mitad).toBeGreaterThan(0.4)
    expect(mitad).toBeLessThan(0.6)
  })

  it('pasado el tiempo ya no se ve', () => {
    expect(opacityOf(stroke(0), HOLD + FADE)).toBe(0)
    expect(opacityOf(stroke(0), HOLD + FADE + 5000)).toBe(0)
  })

  it('el desvanecido no va hacia atrás', () => {
    // Con el paso del tiempo solo puede verse menos; si subiera, un trazo viejo
    // reaparecería.
    const momentos = [0, 500, HOLD, HOLD + 500, HOLD + FADE]
    const opacidades = momentos.map((now) => opacityOf(stroke(0), now))

    for (let i = 1; i < opacidades.length; i++) {
      expect(opacidades[i]!).toBeLessThanOrEqual(opacidades[i - 1]!)
    }
  })

  it('los trazos que ya no se ven se tiran', () => {
    // Sin esto la lista crecería durante toda la grabación, y el lienzo se
    // redibuja entero en cada fotograma.
    const vivos = prune([stroke(0), stroke(HOLD + FADE)], HOLD + FADE + 1)

    expect(vivos).toHaveLength(1)
  })

  it('un trazo en curso nunca se tira', () => {
    expect(prune([stroke(null)], 999_999)).toHaveLength(1)
  })

  it('un clic sin arrastre no deja nada que dibujar', () => {
    // Guardarlo solo llenaría la lista con trazos invisibles.
    expect(isDrawable(stroke(0, 1))).toBe(false)
    expect(isDrawable(stroke(0, 2))).toBe(true)
  })
})
