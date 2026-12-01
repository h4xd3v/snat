import { describe, expect, it } from 'vitest'

import type { SelloTrazado } from './model'
import { pathDelSello, trazaElSello, type Lienzo } from './sellos'

const SELLOS: SelloTrazado[] = ['tick', 'cross', 'warning', 'star', 'skull']

/** Un `Lienzo` que anota las llamadas, para comprobar qué se le pide. */
function espia() {
  const llamadas: string[] = []
  const puntos: [number, number][] = []
  const lienzo: Lienzo = {
    beginPath: () => llamadas.push('beginPath'),
    moveTo: (x, y) => {
      llamadas.push('moveTo')
      puntos.push([x, y])
    },
    lineTo: (x, y) => {
      llamadas.push('lineTo')
      puntos.push([x, y])
    },
    arc: () => llamadas.push('arc'),
    closePath: () => llamadas.push('closePath'),
  }
  return { lienzo, llamadas, puntos }
}

/** Los pares de números de un `d`, sean de `M`, `L` o el destino de una `A`. */
function coordenadas(d: string): [number, number][] {
  const pares: [number, number][] = []
  for (const orden of d.match(/[MLA][^MLAZ]*/g) ?? []) {
    const numeros = (orden.slice(1).trim().match(/-?\d+(\.\d+)?/g) ?? []).map(Number)
    // De una `A` solo interesan los dos últimos: radios y banderas no son puntos.
    const punto = numeros.slice(-2)
    if (punto.length === 2) pares.push([punto[0]!, punto[1]!])
  }
  return pares
}

describe('trazaElSello', () => {
  it('traza los cinco sellos', () => {
    for (const glyph of SELLOS) {
      const { lienzo, llamadas } = espia()
      trazaElSello(lienzo, glyph)
      expect(llamadas[0], glyph).toBe('beginPath')
      expect(llamadas.filter((c) => c === 'closePath').length, glyph).toBeGreaterThan(0)
    }
  })

  it('deja cada forma dentro del cuadrado de lado 2', () => {
    // `stampNode` escala el contexto por el radio del sello y su área sensible es
    // el círculo de ese radio. Una coordenada mayor que 1 se saldría del círculo:
    // se pintaría fuera de donde se puede pulsar.
    for (const glyph of SELLOS) {
      const { lienzo, puntos } = espia()
      trazaElSello(lienzo, glyph)
      for (const [x, y] of puntos) {
        expect(Math.abs(x), `${glyph} x=${x}`).toBeLessThanOrEqual(1)
        expect(Math.abs(y), `${glyph} y=${y}`).toBeLessThanOrEqual(1)
      }
    }
  })

  it('usa arcos solo en la calavera', () => {
    for (const glyph of SELLOS) {
      const { lienzo, llamadas } = espia()
      trazaElSello(lienzo, glyph)
      const arcos = llamadas.filter((c) => c === 'arc').length
      expect(arcos, glyph).toBe(glyph === 'skull' ? 3 : 0)
    }
  })
})

describe('pathDelSello', () => {
  it('da un camino que empieza moviéndose, para los cinco', () => {
    for (const glyph of SELLOS) {
      const d = pathDelSello(glyph)
      expect(d, glyph).toMatch(/^M-?[\d.]/)
      expect(d.endsWith('Z'), glyph).toBe(true)
    }
  })

  it('es estable: dos llamadas dan el mismo camino', () => {
    for (const glyph of SELLOS) {
      expect(pathDelSello(glyph)).toBe(pathDelSello(glyph))
    }
  })

  it('no escribe exponentes ni «-0»', () => {
    // Un `1e-16` o un `-0` en un `d` es legal pero ilegible, y en algunos
    // renderizadores de SVG antiguos rompe el camino entero.
    for (const glyph of SELLOS) {
      const d = pathDelSello(glyph)
      expect(d, glyph).not.toMatch(/e[+-]/i)
      expect(d, glyph).not.toMatch(/-0(\s|$)/)
    }
  })

  it('conserva las coordenadas del visto tal como se trazan', () => {
    // El visto es el más simple: seis puntos y ninguna curva, así que el camino
    // tiene que decir exactamente lo mismo que las llamadas al lienzo.
    const { lienzo, puntos } = espia()
    trazaElSello(lienzo, 'tick')
    expect(coordenadas(pathDelSello('tick'))).toEqual(puntos)
  })

  it('cierra un subcamino por hueco: el aviso lleva tres', () => {
    // Contorno, el palo de la admiración y su punto. Los huecos se calan
    // recorriéndolos al revés del contorno, que es lo que hace la regla `nonzero`
    // —la de por defecto—, así que al `<path>` no hay que ponerle `fill-rule`.
    expect(pathDelSello('warning').match(/Z/g)).toHaveLength(3)
  })

  it('cierra la calavera con contorno, dos ojos y la nariz', () => {
    expect(pathDelSello('skull').match(/Z/g)).toHaveLength(4)
  })

  it('parte cada arco en dos mitades, para que una vuelta entera se dibuje', () => {
    // Un solo arco de SVG que empieza y acaba en el mismo punto no pinta nada:
    // es el caso de los ojos, que son circunferencias completas. Tres arcos de
    // canvas —la bóveda y dos ojos— tienen que dar seis órdenes `A`.
    expect(pathDelSello('skull').match(/A/g)).toHaveLength(6)
  })

  it('escribe cada arco con radios iguales y sin arco largo', () => {
    const arcos = pathDelSello('skull').match(/A[^MLAZ]*/g) ?? []
    expect(arcos).toHaveLength(6)
    for (const arco of arcos) {
      // Radios iguales —son circunferencias—, rotación 0 y `large-arc-flag` 0,
      // que es lo que permite partir en mitades sin calcular esa bandera.
      expect(arco.trim()).toMatch(/^A([\d.]+) \1 0 0 [01] -?[\d.]+ -?[\d.]+$/)
    }
  })

  it('devuelve los ojos de la calavera a su punto de partida', () => {
    // Cada ojo es una circunferencia entera: la segunda mitad del arco tiene que
    // acabar donde empezó la primera, o el contorno quedaría abierto.
    const ojos = pathDelSello('skull')
      .split('Z')
      .filter((trozo) => trozo.includes('A'))
      .slice(1) // el primero es el contorno con la bóveda, no un ojo
    expect(ojos).toHaveLength(2)
    for (const ojo of ojos) {
      const puntos = coordenadas(ojo)
      expect(puntos.at(0)).toEqual(puntos.at(-1))
    }
  })
})
