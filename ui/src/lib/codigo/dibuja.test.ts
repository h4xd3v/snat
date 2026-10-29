import { describe, expect, it } from 'vitest'

import { componeEn } from './dibuja'
import { fragmentoNuevo, type Fragmento } from './fragmento'
import { BOTONES_MAC, TEMAS, type IdDeTema } from './temas'

/**
 * Lo que mide un carácter en el lienzo falso.
 *
 * Diez, porque [`avanceDe`] mide diez letras y divide: con cualquier otro
 * número la cuenta de la prueba y la del dibujo dejarían de coincidir.
 */
const AVANCE = 10

/** Un texto escrito en el lienzo, con dónde y de qué color. */
interface Escrito {
  texto: string
  x: number
  y: number
  color: string
  alineacion: string
}

/**
 * Un contexto de lienzo de mentira, que apunta lo que le piden.
 *
 * No hay `canvas` en las pruebas de nodo, y montar uno de verdad para esto
 * sería probar el navegador. Lo que aquí importa es el contrato del dibujo —que
 * nada se escriba fuera de la imagen y que todo lleve un color del tema—, y eso
 * se puede comprobar apuntando las llamadas.
 */
class LienzoFalso {
  font = ''
  fillStyle = ''
  strokeStyle = ''
  lineWidth = 1
  textAlign = 'left'
  textBaseline = 'top'
  shadowColor = ''
  shadowBlur = 0
  shadowOffsetY = 0

  escritos: Escrito[] = []
  rellenos: { x: number; y: number; ancho: number; alto: number; color: string }[] = []

  measureText(texto: string) {
    return { width: texto.length * AVANCE }
  }

  fillText(texto: string, x: number, y: number) {
    this.escritos.push({ texto, x, y, color: this.fillStyle, alineacion: this.textAlign })
  }

  fillRect(x: number, y: number, ancho: number, alto: number) {
    this.rellenos.push({ x, y, ancho, alto, color: this.fillStyle })
  }

  // El resto del contexto no hace falta apuntarlo: son los trazos del marco, y
  // lo que se comprueba de ellos es la geometría, que vive en `distribuye`.
  beginPath() {}
  closePath() {}
  moveTo() {}
  lineTo() {}
  arc() {}
  arcTo() {}
  /** Los rellenos de un camino: con esto se cuentan los botones del marco. */
  caminos: string[] = []

  fill() {
    this.caminos.push(this.fillStyle)
  }

  /** Los trazos de un camino: con esto se comprueba el borde de la ventana. */
  trazos: string[] = []

  stroke() {
    this.trazos.push(this.strokeStyle)
  }
  clip() {}
  setAttr() {}

  /**
   * `save` y `restore` tienen que guardar de verdad el estado.
   *
   * Se escribieron vacíos y la prueba salió mintiendo: los números de línea
   * dejan `textAlign` en `right` y lo devuelven con un `restore`, así que sin
   * pila **todo** el código quedaba apuntado como alineado a la derecha y la
   * comprobación de que nada se sale de la imagen medía desde el lado que no
   * era. Una pila de tres propiedades es más barata que una prueba que no mira
   * lo que dice mirar.
   */
  private pila: { fillStyle: string; textAlign: string; textBaseline: string; font: string }[] = []

  save() {
    this.pila.push({
      fillStyle: this.fillStyle,
      textAlign: this.textAlign,
      textBaseline: this.textBaseline,
      font: this.font,
    })
  }

  restore() {
    const anterior = this.pila.pop()
    if (anterior === undefined) return

    this.fillStyle = anterior.fillStyle
    this.textAlign = anterior.textAlign
    this.textBaseline = anterior.textBaseline
    this.font = anterior.font
  }
}

/** Compone un fragmento en el lienzo falso y devuelve las dos cosas. */
function dibuja(cambios: Partial<Fragmento> = {}) {
  const contexto = new LienzoFalso()
  const lienzo = {
    width: 0,
    height: 0,
    getContext: () => contexto,
  } as unknown as HTMLCanvasElement

  const fragmento = { ...fragmentoNuevo(), ...cambios }
  const reparto = componeEn(lienzo, fragmento)

  return { contexto, reparto, fragmento, lienzo }
}

describe('el dibujo de la imagen de código (HU-39)', () => {
  const CODIGO = 'fn main() {\n    println!("hola");\n}'

  it('el lienzo queda del tamaño que dice la geometría', () => {
    // Es lo que hace que la vista previa y el PNG sean la misma imagen.
    const { lienzo, reparto } = dibuja({ codigo: CODIGO })

    expect(lienzo.width).toBe(reparto.ancho)
    expect(lienzo.height).toBe(reparto.alto)
  })

  it('el papel cubre la imagen entera', () => {
    const { contexto, reparto, fragmento } = dibuja({ codigo: CODIGO })
    const fondo = contexto.rellenos[0]

    expect(fondo).toMatchObject({
      x: 0,
      y: 0,
      ancho: reparto.ancho,
      alto: reparto.alto,
      color: TEMAS[fragmento.tema].papel,
    })
  })

  it('nada se escribe fuera de la imagen', () => {
    // El riesgo de verdad: que el PNG salga con el código cortado por la
    // derecha. Se comprueba con las tres alineaciones que usa el dibujo, cada
    // una medida por donde le corresponde.
    for (const marco of ['mac', 'barra', 'ninguno'] as const) {
      const { contexto, reparto } = dibuja({
        codigo: `${CODIGO}\n// una línea bastante más larga que las demás, para empujar el ancho`,
        marco,
        titulo: 'main.rs',
      })

      for (const escrito of contexto.escritos) {
        const ancho = escrito.texto.length * AVANCE
        const izquierda =
          escrito.alineacion === 'right'
            ? escrito.x - ancho
            : escrito.alineacion === 'center'
              ? escrito.x - ancho / 2
              : escrito.x

        const donde = `«${escrito.texto}» en ${marco}`
        expect(izquierda, `${donde} empieza fuera`).toBeGreaterThanOrEqual(0)
        expect(izquierda + ancho, `${donde} acaba fuera`).toBeLessThanOrEqual(reparto.ancho)
        expect(escrito.y, `${donde} está por encima`).toBeGreaterThanOrEqual(0)
        expect(escrito.y, `${donde} está por debajo`).toBeLessThan(reparto.alto)
      }
    }
  })

  it('cada línea se escribe a su altura, en orden', () => {
    const { contexto, reparto } = dibuja({ codigo: 'uno\ndos\ntres', numeros: false })
    const alturas = [...new Set(contexto.escritos.map((cada) => cada.y))]

    expect(alturas).toHaveLength(3)
    expect(alturas[1]! - alturas[0]!).toBe(reparto.interlineado)
    expect(alturas[2]! - alturas[1]!).toBe(reparto.interlineado)
  })

  it('los números de línea salen cuando se piden, y no cuando no', () => {
    const con = dibuja({ codigo: 'uno\ndos', numeros: true })
    const sin = dibuja({ codigo: 'uno\ndos', numeros: false })

    const numeros = (escritos: Escrito[]) =>
      escritos.filter((cada) => cada.alineacion === 'right').map((cada) => cada.texto)

    expect(numeros(con.contexto.escritos)).toEqual(['1', '2'])
    expect(numeros(sin.contexto.escritos)).toEqual([])
  })

  it('el título va centrado en la barra, y solo si hay marco', () => {
    const con = dibuja({ codigo: 'a', marco: 'mac', titulo: 'main.rs' })
    const sin = dibuja({ codigo: 'a', marco: 'ninguno', titulo: 'main.rs' })

    const titulo = con.contexto.escritos.find((cada) => cada.texto === 'main.rs')
    expect(titulo?.alineacion).toBe('center')
    expect(titulo?.x).toBe(con.reparto.panel.x + con.reparto.panel.ancho / 2)

    expect(sin.contexto.escritos.some((cada) => cada.texto === 'main.rs')).toBe(false)
  })

  it('los tres botones de macOS solo salen en ese marco', () => {
    // Se cuentan por su color: es lo que hace que el marco se reconozca como una
    // ventana de macOS, y lo único del dibujo que no sale del tema.
    const mac = dibuja({ codigo: 'a', marco: 'mac' })
    const barra = dibuja({ codigo: 'a', marco: 'barra' })
    const ninguno = dibuja({ codigo: 'a', marco: 'ninguno' })

    // `BOTONES_MAC` es una tupla de literales, así que se compara al revés: es
    // la lista la que dice si contiene el color, no el color el que se busca.
    const esBoton = (color: string) => BOTONES_MAC.some((cada) => cada === color)
    const botones = (caminos: string[]) => caminos.filter(esBoton)

    expect(botones(mac.contexto.caminos)).toEqual([...BOTONES_MAC])
    expect(botones(barra.contexto.caminos)).toEqual([])
    expect(botones(ninguno.contexto.caminos)).toEqual([])

    // Y el marco «barra» sigue teniendo barra: lo que le falta son los botones.
    expect(barra.reparto.barra).toBe(mac.reparto.barra)
    expect(ninguno.reparto.barra).toBe(0)
  })

  it('la ventana se dibuja con su borde en los cuatro temas', () => {
    // Es lo que hace que las esquinas redondeadas se vean y que la imagen no
    // parezca un rectángulo de código pegado a un fondo.
    for (const tema of Object.keys(TEMAS) as IdDeTema[]) {
      for (const marco of ['mac', 'barra', 'ninguno'] as const) {
        const { contexto } = dibuja({ codigo: 'a', tema, marco })
        expect(contexto.trazos, `${tema} con marco ${marco}`).toContain(TEMAS[tema].borde)
      }
    }
  })

  it('todo lo escrito lleva un color del tema', () => {
    // Una clase sin color en la tabla se dibujaría con `undefined` y el
    // navegador escribiría en negro sobre fondo oscuro: ilegible y sin aviso.
    for (const tema of Object.keys(TEMAS) as IdDeTema[]) {
      const { contexto } = dibuja({
        codigo: '// uno\nconst a = "dos" + 3\n@tres\nsaluda(a)',
        lenguaje: 'ts',
        tema,
        titulo: 'x.ts',
      })

      const paleta = new Set<string>([
        ...Object.values(TEMAS[tema].colores),
        TEMAS[tema].tenue,
        TEMAS[tema].texto,
      ])

      for (const escrito of contexto.escritos) {
        expect(paleta.has(escrito.color), `«${escrito.texto}» en ${tema}: ${escrito.color}`).toBe(
          true,
        )
      }
    }
  })

  it('un hueco no gasta una escritura, pero sí ocupa columnas', () => {
    // Los trozos de solo espacios no se pintan —no hay nada que ver— pero el
    // siguiente trozo tiene que empezar después de ellos. La sangría es un
    // trozo propio porque lo que la sigue tiene otra clase.
    const { contexto, reparto } = dibuja({ codigo: '    const a = 1', numeros: false })

    expect(contexto.escritos[0]).toMatchObject({
      texto: 'const',
      x: reparto.codigo.x + 4 * AVANCE,
    })
    expect(contexto.escritos.filter((cada) => cada.texto.trim() === '')).toEqual([])
  })

  it('un código vacío no escribe nada y sigue dando imagen', () => {
    const { contexto, reparto } = dibuja({ codigo: '', numeros: false })

    expect(contexto.escritos).toEqual([])
    expect(reparto.ancho).toBeGreaterThan(0)
    expect(reparto.alto).toBeGreaterThan(0)
  })
})
