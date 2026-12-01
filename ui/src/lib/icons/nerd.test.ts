import { describe, expect, it } from 'vitest'

import { GLIFO_NERD, NOMBRES_NERD } from './nerd.generated'
import { iconoDeOrigen, nerdDeAplicacion } from './origen'

/** Las áreas de uso privado donde Nerd Fonts coloca sus glifos. */
function esDeUsoPrivado(codigo: number): boolean {
  return (
    (codigo >= 0xe000 && codigo <= 0xf8ff) ||
    (codigo >= 0xf0000 && codigo <= 0xffffd) ||
    (codigo >= 0x100000 && codigo <= 0x10fffd) ||
    // Powerline y algunos de Octicons viven en el bloque de miscelánea.
    (codigo >= 0x2600 && codigo <= 0x27bf)
  )
}

describe('los glifos de Nerd Fonts (ADR 0022)', () => {
  it('cada nombre tiene exactamente un carácter, de uso privado', () => {
    for (const nombre of NOMBRES_NERD) {
      const glifo = GLIFO_NERD[nombre]
      const puntos = [...glifo]
      expect(puntos, nombre).toHaveLength(1)
      expect(esDeUsoPrivado(puntos[0]?.codePointAt(0) ?? 0), nombre).toBe(true)
    }
  })

  it('no hay dos nombres con el mismo glifo salvo los que lo comparten a propósito', () => {
    // «powershell» de lenguaje y de aplicación son el mismo dibujo, y está bien.
    const permitidos = new Set(['lenguaje-powershell', 'app-powershell'])
    const vistos = new Map<string, string>()
    for (const nombre of NOMBRES_NERD) {
      const glifo = GLIFO_NERD[nombre]
      const anterior = vistos.get(glifo)
      if (anterior !== undefined && !(permitidos.has(anterior) && permitidos.has(nombre))) {
        throw new Error(`${nombre} y ${anterior} comparten glifo`)
      }
      vistos.set(glifo, nombre)
    }
  })
})

describe('el icono del origen de una captura', () => {
  it('reconoce las aplicaciones por el nombre que da Windows, con apellidos', () => {
    expect(nerdDeAplicacion('Google Chrome')).toBe('app-chrome')
    expect(nerdDeAplicacion('Visual Studio Code')).toBe('app-vscode')
    expect(nerdDeAplicacion('Microsoft Visual Studio')).toBe('app-visualstudio')
    expect(nerdDeAplicacion('Windows PowerShell')).toBe('app-powershell')
    expect(nerdDeAplicacion('WindowsTerminal')).toBe('app-terminal')
    expect(nerdDeAplicacion('Explorador de archivos')).toBe('app-explorador')
    expect(nerdDeAplicacion('Símbolo del sistema')).toBe('app-cmd')
  })

  it('una aplicación desconocida o vacía recibe el glifo genérico', () => {
    expect(nerdDeAplicacion('Programa raro')).toBe('app-generica')
    expect(nerdDeAplicacion('')).toBe('app-generica')
  })

  it('los tipos de captura que Fluent ya dibuja van con Fluent', () => {
    expect(iconoDeOrigen('Región')).toEqual({ fluent: 'region' })
    expect(iconoDeOrigen('Escritorio')).toEqual({ fluent: 'monitores' })
    expect(iconoDeOrigen('Código')).toEqual({ fluent: 'codigo' })
    expect(iconoDeOrigen('Pantalla principal')).toEqual({ fluent: 'pantalla' })
  })

  it('lo que Fluent no tiene va con Nerd', () => {
    expect(iconoDeOrigen('Importada')).toEqual({ nerd: 'origen-importada' })
    expect(iconoDeOrigen('Combinada')).toEqual({ nerd: 'origen-combinada' })
    expect(iconoDeOrigen('Mozilla Firefox')).toEqual({ nerd: 'app-firefox' })
  })
})
