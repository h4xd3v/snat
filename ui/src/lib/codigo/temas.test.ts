import { describe, expect, it } from 'vitest'

import type { Clase } from './resaltado'
import { contraste, TEMAS, type IdDeTema } from './temas'

describe('el contraste se mide como dice la norma (HU-39)', () => {
  it('blanco sobre negro da el máximo', () => {
    expect(contraste('#FFFFFF', '#000000')).toBeCloseTo(21, 1)
  })

  it('un color consigo mismo no contrasta nada', () => {
    expect(contraste('#0D1B2A', '#0D1B2A')).toBeCloseTo(1, 5)
  })

  it('da igual el orden de los dos colores', () => {
    expect(contraste('#FFFFFF', '#0D1B2A')).toBeCloseTo(contraste('#0D1B2A', '#FFFFFF'), 5)
  })

  it('la forma corta es la misma que la larga', () => {
    expect(contraste('#FFF', '#000')).toBeCloseTo(contraste('#FFFFFF', '#000000'), 5)
  })

  it('lo que no es un color se rechaza', () => {
    expect(() => contraste('azul', '#FFF')).toThrow(/no es un color/)
  })
})

describe('todos los temas se pueden leer (HU-39)', () => {
  // El mínimo de la norma para texto normal. Es el mismo que se exige en la
  // interfaz: una imagen de código con los comentarios a 2,8:1 no se lee en un
  // proyector ni impresa, y es justo lo que pasa cuando un tema se elige
  // mirándolo en una pantalla buena.
  const MINIMO = 4.5

  const ids = Object.keys(TEMAS) as IdDeTema[]

  for (const id of ids) {
    const tema = TEMAS[id]

    it(`${id}: cada color de sintaxis destaca sobre el panel`, () => {
      const flojos = (Object.keys(tema.colores) as Clase[])
        .map((clase) => ({ clase, razon: contraste(tema.colores[clase], tema.panel) }))
        .filter((cada) => cada.razon < MINIMO)
        .map((cada) => `${cada.clase} ${cada.razon.toFixed(2)}:1`)

      expect(flojos).toEqual([])
    })

    it(`${id}: el título y los números de línea se leen en la barra`, () => {
      expect(contraste(tema.tenue, tema.barra)).toBeGreaterThanOrEqual(MINIMO)
      expect(contraste(tema.tenue, tema.panel)).toBeGreaterThanOrEqual(MINIMO)
      expect(contraste(tema.texto, tema.barra)).toBeGreaterThanOrEqual(MINIMO)
    })

    it(`${id}: se ve dónde acaba la ventana`, () => {
      // Lo reportado sobre los valores de fábrica: «sale cuadrado y sin
      // márgenes». El margen estaba y las esquinas también, pero el papel y el
      // panel eran casi el mismo negro, así que la imagen se leía como un
      // bloque. Ahora se exigen las dos cosas que hacen que la ventana se vea:
      // que el papel se distinga del panel, y que el borde se distinga de los
      // dos —es el que dibuja la curva de las esquinas—.
      // El papel solo tiene que **notarse**, no competir: 1,19:1 es lo que
      // lleva «Día» desde el principio y se ve de sobra. Quien garantiza el
      // canto es el borde, y a ese sí se le pide más.
      expect(tema.papel).not.toBe(tema.panel)
      expect(contraste(tema.panel, tema.papel)).toBeGreaterThan(1.15)
      expect(contraste(tema.borde, tema.papel)).toBeGreaterThan(1.3)
      expect(contraste(tema.borde, tema.panel)).toBeGreaterThan(1.3)

      if (tema.filo !== null) expect(contraste(tema.filo, tema.barra)).toBeGreaterThan(1.05)
    })
  }

  it('hay un tema claro y uno oscuro, que es lo que se pidió', () => {
    expect(ids.some((id) => TEMAS[id].oscuro)).toBe(true)
    expect(ids.some((id) => !TEMAS[id].oscuro)).toBe(true)
  })
})
