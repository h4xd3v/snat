import { describe, expect, it } from 'vitest'

import { componeHttpEn, leeVistaHttp, vistaHttpNueva, type VistaHttp } from './http'
import { TEMAS } from './temas'

/** Lo que mide un carácter en el lienzo falso; ver `dibuja.test.ts`. */
const AVANCE = 10

/**
 * Un contexto de mentira que apunta lo escrito **ya trasladado**.
 *
 * La vista coloca cada mitad con `translate`, así que aquí hace falta llevar
 * el origen: sin él las dos mitades parecerían escritas una encima de la otra.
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

  escritos: { texto: string; x: number; y: number; alineacion: string }[] = []
  caminos: string[] = []

  private origen = { x: 0, y: 0 }
  private pila: { textAlign: string; origen: { x: number; y: number } }[] = []

  measureText(texto: string) {
    return { width: texto.length * AVANCE }
  }

  fillText(texto: string, x: number, y: number) {
    this.escritos.push({
      texto,
      x: x + this.origen.x,
      y: y + this.origen.y,
      alineacion: this.textAlign,
    })
  }

  translate(x: number, y: number) {
    this.origen = { x: this.origen.x + x, y: this.origen.y + y }
  }

  save() {
    this.pila.push({ textAlign: this.textAlign, origen: this.origen })
  }

  restore() {
    const anterior = this.pila.pop()
    if (anterior === undefined) return
    this.textAlign = anterior.textAlign
    this.origen = anterior.origen
  }

  fill() {
    this.caminos.push(this.fillStyle)
  }

  fillRect() {}
  beginPath() {}
  closePath() {}
  moveTo() {}
  lineTo() {}
  arc() {}
  arcTo() {}
  stroke() {}
  clip() {}
  scale() {}
}

/** Compone una vista en el lienzo falso. */
function dibuja(cambios: Partial<VistaHttp> = {}) {
  const contexto = new LienzoFalso()
  const lienzo = {
    width: 0,
    height: 0,
    getContext: () => contexto,
  } as unknown as HTMLCanvasElement

  const vista = { ...vistaHttpNueva(), ...cambios }
  const reparto = componeHttpEn(lienzo, vista)

  return { contexto, reparto, lienzo, vista }
}

const PETICION = 'GET /api/usuarios/1 HTTP/1.1\nHost: ejemplo.test\nAuthorization: Bearer abc'
const RESPUESTA = 'HTTP/1.1 200 OK\nContent-Type: application/json\n\n{"id":1}'

describe('la vista HTTP: petición y respuesta en una imagen (HU-39)', () => {
  it('el lienzo mide lo que dice la geometría y las mitades van lado a lado', () => {
    const { lienzo, reparto } = dibuja({ peticion: PETICION, respuesta: RESPUESTA, margen: 24 })
    const { peticion, respuesta } = reparto

    expect(lienzo.width).toBe(reparto.ancho)
    expect(lienzo.height).toBe(reparto.alto)

    expect(peticion.x).toBe(24)
    expect(peticion.y).toBe(respuesta.y)
    expect(peticion.y).toBeGreaterThan(24)
    expect(respuesta.x).toBe(peticion.x + peticion.reparto.ancho + reparto.separacion)
    expect(respuesta.x + respuesta.reparto.ancho + 24).toBe(reparto.ancho)
  })

  it('las dos mitades miden lo mismo de ancho y de alto aunque su texto no', () => {
    const { reparto } = dibuja({
      peticion: `GET /${'a'.repeat(90)} HTTP/1.1`,
      respuesta: 'HTTP/1.1 204 No Content',
    })

    expect(reparto.respuesta.reparto.panel.ancho).toBe(reparto.peticion.reparto.panel.ancho)
    expect(reparto.respuesta.reparto.panel.alto).toBe(reparto.peticion.reparto.panel.alto)
    expect(reparto.ancho).toBe(
      reparto.peticion.reparto.panel.ancho * 2 + reparto.separacion,
    )
  })

  it('cada mitad lleva su rótulo, y la petición va a la izquierda', () => {
    const { contexto } = dibuja({ peticion: PETICION, respuesta: RESPUESTA })
    const rotulo = (texto: string) => contexto.escritos.find((cada) => cada.texto === texto)

    expect(rotulo('Request')?.alineacion).toBe('center')
    expect(rotulo('Response')?.alineacion).toBe('center')
    expect(rotulo('Request')!.x).toBeLessThan(rotulo('Response')!.x)
  })

  it('el título va en la barra compartida', () => {
    const { contexto } = dibuja({ peticion: PETICION, respuesta: RESPUESTA, titulo: 'Login' })
    const textos = contexto.escritos.map((cada) => cada.texto)

    expect(textos).toContain('Login')
    expect(textos).toContain('Request')
    expect(textos).toContain('Response')
  })

  it('nada se escribe fuera de la imagen', () => {
    for (const margen of [0, 32]) {
      const { contexto, reparto } = dibuja({ peticion: PETICION, respuesta: RESPUESTA, margen })

      for (const escrito of contexto.escritos) {
        const ancho = escrito.texto.length * AVANCE
        const izquierda =
          escrito.alineacion === 'right'
            ? escrito.x - ancho
            : escrito.alineacion === 'center'
              ? escrito.x - ancho / 2
              : escrito.x

        expect(izquierda, `«${escrito.texto}» empieza fuera`).toBeGreaterThanOrEqual(0)
        expect(izquierda + ancho, `«${escrito.texto}» acaba fuera`).toBeLessThanOrEqual(
          reparto.ancho,
        )
        expect(escrito.y).toBeGreaterThanOrEqual(0)
        expect(escrito.y).toBeLessThan(reparto.alto)
      }
    }
  })

  it('con ancho máximo las líneas largas se envuelven y la imagen no lo supera', () => {
    const { reparto } = dibuja({
      peticion: `GET /${'a'.repeat(200)} HTTP/1.1`,
      respuesta: RESPUESTA,
      margen: 16,
      ancho_maximo: 600,
    })

    expect(reparto.ancho).toBeLessThanOrEqual(600)
    expect(reparto.peticion.reparto.lineas).toBeGreaterThan(1)
  })

  it('el papel compartido es lo primero que se pinta', () => {
    const { contexto, vista } = dibuja({ peticion: PETICION, respuesta: RESPUESTA, tema: 'dia' })
    expect(contexto.caminos[0]).toBe(TEMAS[vista.tema].papel)
  })

  it('el divisor mide un píxel', () => {
    const { reparto } = dibuja({ peticion: PETICION, respuesta: RESPUESTA })
    expect(reparto.separacion).toBe(1)
  })
})

describe('la lectura de una vista HTTP', () => {
  it('una vista vuelve igual que se fue', () => {
    const vista: VistaHttp = {
      ...vistaHttpNueva(),
      peticion: PETICION,
      respuesta: RESPUESTA,
      titulo: 'Login',
      margen: 24,
    }
    expect(leeVistaHttp(JSON.stringify(vista))).toEqual(vista)
  })

  it('lo desconocido y lo desmedido caen a un valor que se puede dibujar', () => {
    const leida = leeVistaHttp(
      '{"peticion":"a","respuesta":"b","lenguaje":"cobol","marco":"x","cuerpo":900,"margen":-4}',
    )
    const base = vistaHttpNueva()

    expect(leida).toMatchObject({
      peticion: 'a',
      respuesta: 'b',
      lenguaje: base.lenguaje,
      marco: base.marco,
      cuerpo: 32,
      margen: 0,
    })
  })

  it('lo que no es un objeto no es una vista', () => {
    expect(leeVistaHttp('no soy json')).toBeNull()
    expect(leeVistaHttp('null')).toBeNull()
  })
})
