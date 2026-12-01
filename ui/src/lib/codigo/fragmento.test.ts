import { describe, expect, it } from 'vitest'

import {
  celdas,
  COLUMNAS_MINIMAS,
  CUERPO,
  distribuye,
  fragmentoNuevo,
  leeFragmento,
  MARGEN,
  type Fragmento,
} from './fragmento'
import { resalta } from './resaltado'

/** Un avance de carácter redondo, para que las cuentas se puedan seguir a mano. */
const AVANCE = 10

/** La distribución de un código con el fragmento que se le pase. */
function reparte(codigo: string, cambios: Partial<Fragmento> = {}) {
  const fragmento = { ...fragmentoNuevo(), ...cambios }
  return distribuye(fragmento, AVANCE, resalta(codigo, fragmento.lenguaje))
}

describe('leer un fragmento guardado (HU-39)', () => {
  it('lo que se guarda es lo que se lee', () => {
    // La propiedad que sostiene «editar el texto y volver a generar la imagen»:
    // si el viaje por JSON cambiara algo, la imagen regenerada no sería la
    // misma.
    const fragmento: Fragmento = {
      ...fragmentoNuevo(),
      codigo: 'fn main() {}\n',
      lenguaje: 'rust',
      tema: 'papel',
      marco: 'barra',
      titulo: 'main.rs',
      numeros: false,
      cuerpo: 22,
      margen: 8,
      sombra: false,
    }

    expect(leeFragmento(JSON.stringify(fragmento))).toEqual(fragmento)
  })

  it('un lenguaje o un tema que ya no existen no impiden abrirlo', () => {
    // El código del usuario no se puede perder porque una entrada de la tabla
    // se haya renombrado: se cae al valor por defecto y la imagen se abre.
    const leido = leeFragmento('{"codigo":"x","lenguaje":"cobol","tema":"neon"}')

    expect(leido?.codigo).toBe('x')
    expect(leido?.lenguaje).toBe(fragmentoNuevo().lenguaje)
    expect(leido?.tema).toBe(fragmentoNuevo().tema)
  })

  it('un cuerpo o un margen fuera de rango se recortan', () => {
    const leido = leeFragmento('{"cuerpo":900,"margen":-40}')

    expect(leido?.cuerpo).toBe(CUERPO.max)
    expect(leido?.margen).toBe(MARGEN.min)
  })

  it('lo que no es un objeto no es un fragmento', () => {
    expect(leeFragmento('no soy json')).toBeNull()
    expect(leeFragmento('null')).toBeNull()
    expect(leeFragmento('"solo texto"')).toBeNull()
  })

  it('un objeto vacío da un fragmento vacío, no un error', () => {
    expect(leeFragmento('{}')).toEqual({ ...fragmentoNuevo(), codigo: '' })
  })
})

describe('la geometría de la imagen (HU-39)', () => {
  it('el ancho sale de la línea más larga', () => {
    const corto = reparte('x'.repeat(74))
    const largo = reparte('x'.repeat(74) + '\n' + 'x'.repeat(94))

    expect(largo.columnas).toBe(94)
    expect(largo.ancho).toBeGreaterThan(corto.ancho)
  })

  it('un código estrecho no da una imagen de astilla', () => {
    expect(reparte('fn a() {}').columnas).toBe(COLUMNAS_MINIMAS)
  })

  it('cada línea suma su interlineado al alto', () => {
    const una = reparte('a')
    const tres = reparte('a\nb\nc')

    expect(tres.alto - una.alto).toBe(2 * una.interlineado)
  })

  it('sin números no hay columna de números', () => {
    const codigo = 'x'.repeat(74) + '\nb'
    const con = reparte(codigo, { numeros: true })
    const sin = reparte(codigo, { numeros: false })

    expect(sin.canal).toBe(0)
    expect(con.canal).toBeGreaterThan(0)
    expect(con.ancho - sin.ancho).toBe(con.canal)
  })

  it('la columna de números crece con los dígitos, no con las líneas', () => {
    // Diez líneas y noventa y nueve ocupan lo mismo —dos dígitos—; cien pide
    // uno más. Si creciera con las líneas, un fragmento largo se iría de ancho.
    const diez = reparte('a\n'.repeat(9) + 'a')
    const noventa = reparte('a\n'.repeat(98) + 'a')
    const cien = reparte('a\n'.repeat(99) + 'a')

    expect(noventa.canal).toBe(diez.canal)
    expect(cien.canal).toBeGreaterThan(noventa.canal)
  })

  it('sin marco no hay barra de título', () => {
    expect(reparte('a', { marco: 'ninguno' }).barra).toBe(0)
    expect(reparte('a', { marco: 'mac' }).barra).toBeGreaterThan(0)
  })

  it('el código empieza después de la barra, del margen y del canal', () => {
    const reparto = reparte('a', { margen: 20, marco: 'mac' })

    expect(reparto.codigo.x).toBe(20 + reparto.canal + reparto.relleno)
    expect(reparto.codigo.y).toBe(20 + reparto.barra + reparto.relleno)
  })

  it('el margen rodea el panel por los cuatro lados', () => {
    const reparto = reparte('a', { margen: 24 })

    expect(reparto.panel).toMatchObject({ x: 24, y: 24 })
    expect(reparto.ancho - reparto.panel.ancho).toBe(48)
    expect(reparto.alto - reparto.panel.alto).toBe(48)
  })

  it('un título largo hace la barra más alta en vez de ensanchar el panel', () => {
    const codigo = 'x'.repeat(74)
    const corto = reparte(codigo, { titulo: 'a.ts' })
    const largo = reparte(codigo, { titulo: 'un-nombre-de-archivo-larguisimo-que-no-cabe-en-una-linea-y-necesita-envolver-el-texto-de-verdad-porque-es-demasiado-largo.ts' })

    expect(largo.panel.ancho).toBe(corto.panel.ancho)
    expect(largo.barra).toBeGreaterThanOrEqual(corto.barra)
    expect(largo.barraLineas).toBeGreaterThan(corto.barraLineas)
  })

  it('sin marco, el título no cambia nada: no hay dónde ponerlo', () => {
    const con = reparte('a', { marco: 'ninguno', titulo: 'un-titulo-larguisimo-de-verdad.ts' })
    const sin = reparte('a', { marco: 'ninguno', titulo: '' })

    expect(con.ancho).toBe(sin.ancho)
  })

  it('el cuerpo de letra escala todo a la vez', () => {
    const pequeno = reparte('a\nb', { cuerpo: 12 })
    const grande = reparte('a\nb', { cuerpo: 24 })

    expect(grande.interlineado).toBeGreaterThan(pequeno.interlineado)
    expect(grande.relleno).toBeGreaterThan(pequeno.relleno)
    expect(grande.barra).toBeGreaterThan(pequeno.barra)
  })

  it('todas las medidas son enteras', () => {
    // Medio píxel en el ancho de un lienzo lo redondea el navegador por su
    // cuenta, y entonces lo que se midió y lo que se dibuja dejan de cuadrar.
    const reparto = reparte('a\nbb', { cuerpo: 15, margen: 7 })

    for (const [nombre, valor] of Object.entries({
      ancho: reparto.ancho,
      alto: reparto.alto,
      panelAncho: reparto.panel.ancho,
      panelAlto: reparto.panel.alto,
      barra: reparto.barra,
      canal: reparto.canal,
      relleno: reparto.relleno,
      interlineado: reparto.interlineado,
      codigoX: reparto.codigo.x,
      codigoY: reparto.codigo.y,
    })) {
      expect(Number.isInteger(valor), `${nombre} = ${valor}`).toBe(true)
    }
  })

  it('un código vacío sigue dando una imagen válida', () => {
    const reparto = reparte('')

    expect(reparto.lineas).toBe(1)
    expect(reparto.ancho).toBeGreaterThan(0)
    expect(reparto.alto).toBeGreaterThan(0)
  })
})

describe('celdas', () => {
  it('cuenta un glifo del plano suplementario como una sola celda', () => {
    // Los de Material van en U+F0000 y ocupan dos unidades UTF-16.
    expect('\u{f02af}'.length).toBe(2)
    expect(celdas('a\u{f02af}b')).toBe(3)
    expect(celdas('')).toBe(0)
  })
})
