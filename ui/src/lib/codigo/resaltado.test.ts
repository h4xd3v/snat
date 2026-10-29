import { describe, expect, it } from 'vitest'

import { LENGUAJES, lenguajeDe, type IdDeLenguaje } from './lenguajes'
import { normaliza, resalta, textoDe, type Clase, type Linea } from './resaltado'

/** Las clases de una línea, en orden, para poder escribir lo que se espera. */
function clases(linea: Linea): Clase[] {
  return linea.map((trozo) => trozo.clase)
}

/**
 * El trozo cuyo texto es ese, ignorando los espacios de los lados.
 *
 * Se ignoran porque el analizador junta los trozos seguidos de la misma clase
 * (ver `fusiona`): el hueco que precede a un nombre sin clase propia viaja
 * pegado a él, y `' total'` es el mismo trozo que `'total'`.
 */
function trozoCon(lineas: Linea[], texto: string): { texto: string; clase: Clase } | undefined {
  return lineas.flat().find((trozo) => trozo.texto.trim() === texto)
}

describe('el analizador no pierde ni inventa texto (HU-39)', () => {
  // Es la propiedad de la que depende todo lo demás: la imagen se dibuja desde
  // estos trozos, así que si el analizador se come un carácter, el código que
  // sale en el PNG no es el que el usuario escribió. Se comprueba en todos los
  // lenguajes con el mismo texto revuelto a propósito.
  const REVUELTO = [
    '// uno "dos" tres',
    '#[atributo] @decorador',
    'fn saluda(nombre: String) -> u32 {',
    "  let x = 'c'; /* abre",
    '  sigue */ return 0x1F + 3.5;',
    '}',
    '',
    '<div class="a">texto</div>',
    '-- select * from t where a = 1',
    '$variable = "con \\"escapada\\" dentro"',
  ].join('\n')

  for (const id of Object.keys(LENGUAJES) as IdDeLenguaje[]) {
    it(`${id} devuelve exactamente el mismo texto`, () => {
      const lineas = resalta(REVUELTO, id)
      expect(lineas.map(textoDe).join('\n')).toBe(normaliza(REVUELTO))
    })
  }

  it('una línea vacía sigue siendo una línea', () => {
    // Si se perdieran, el código saldría con menos líneas de las que tiene y el
    // alto de la imagen no cuadraría con lo que se ve.
    expect(resalta('a\n\n\nb', 'texto')).toHaveLength(4)
  })

  it('los tabuladores se vuelven espacios', () => {
    // El dibujo coloca por columnas: un tabulador no tiene ancho ahí.
    expect(textoDe(resalta('\tif', 'ts')[0]!)).toBe('    if')
  })
})

describe('comentarios y cadenas (HU-39)', () => {
  it('un comentario de línea acaba donde la línea', () => {
    const lineas = resalta('const a = 1 // nota\nconst b = 2', 'ts')

    expect(trozoCon(lineas, '// nota')?.clase).toBe('comentario')
    expect(clases(lineas[1]!)).not.toContain('comentario')
  })

  it('un comentario de bloque de tres líneas sale como tres trozos', () => {
    // Uno por línea: el dibujo va línea a línea, y un trozo con saltos dentro
    // escribiría una línea encima de la otra.
    const lineas = resalta('/* uno\n dos\n tres */', 'rust')

    expect(lineas).toHaveLength(3)
    for (const linea of lineas) expect(clases(linea)).toEqual(['comentario'])
  })

  it('un comentario sin cerrar llega hasta el final', () => {
    // Es lo que de verdad está pasando mientras se escribe; pintarlo como
    // código sería decir que está activo.
    const lineas = resalta('/* abierto\nsigue', 'ts')
    expect(lineas.every((linea) => clases(linea).every((clase) => clase === 'comentario'))).toBe(
      true,
    )
  })

  it('una cadena sin cerrar no se lleva el resto del archivo', () => {
    // Pasa a cada rato mientras uno teclea. Sin el corte en el salto de línea,
    // todo lo de debajo se pintaría de color cadena.
    const lineas = resalta('const a = "sin cerrar\nconst b = 2', 'ts')

    expect(trozoCon(lineas, '"sin cerrar')?.clase).toBe('cadena')
    expect(clases(lineas[1]!)).not.toContain('cadena')
  })

  it('una comilla escapada no cierra la cadena', () => {
    const lineas = resalta('x = "dice \\"hola\\" y calla"', 'ts')
    expect(trozoCon(lineas, '"dice \\"hola\\" y calla"')?.clase).toBe('cadena')
  })

  it('una plantilla sí cruza el fin de línea', () => {
    const lineas = resalta('const a = `uno\ndos`\nconst b = 2', 'ts')

    expect(clases(lineas[0]!)).toContain('cadena')
    expect(clases(lineas[1]!)).toEqual(['cadena'])
    expect(clases(lineas[2]!)).not.toContain('cadena')
  })

  it('las triples comillas de Python le ganan a las simples', () => {
    // El analizador prueba en orden y por eso `cadenasLargas` va antes: si
    // ganara `"`, un bloque se leería como una cadena vacía y texto suelto.
    const lineas = resalta('"""\ndocumenta\n"""\nx = 1', 'python')

    expect(clases(lineas[1]!)).toEqual(['cadena'])
    expect(clases(lineas[3]!)).toContain('numero')
  })
})

describe('qué es cada identificador (HU-39)', () => {
  it('una palabra reservada se distingue de un nombre', () => {
    const lineas = resalta('const total = 1', 'ts')

    expect(trozoCon(lineas, 'const')?.clase).toBe('palabra')
    expect(trozoCon(lineas, 'total')?.clase).toBe('texto')
  })

  it('una llamada se reconoce por el paréntesis, no por una lista', () => {
    // No hay forma de tener la lista de funciones de nadie. El paréntesis es la
    // misma señal que usa quien lee el código.
    const lineas = resalta('saluda(nombre)\nsaluda = 1', 'ts')

    expect(lineas[0]![0]).toEqual({ texto: 'saluda', clase: 'funcion' })
    // En la segunda sale pegado al hueco que le sigue, porque comparten clase.
    expect(lineas[1]![0]!.clase).toBe('texto')
    expect(lineas[1]![0]!.texto.trim()).toBe('saluda')
  })

  it('un literal se pinta como un valor y no como una palabra clave', () => {
    const lineas = resalta('if (a == true) return null', 'ts')

    expect(trozoCon(lineas, 'true')?.clase).toBe('numero')
    expect(trozoCon(lineas, 'null')?.clase).toBe('numero')
    expect(trozoCon(lineas, 'if')?.clase).toBe('palabra')
  })

  it('los tipos van en su propia clase', () => {
    const lineas = resalta('let x: u32 = 1', 'rust')
    expect(trozoCon(lineas, 'u32')?.clase).toBe('tipo')
  })

  it('SQL no distingue mayúsculas', () => {
    const grita = resalta('SELECT * FROM t', 'sql')
    const susurra = resalta('select * from t', 'sql')

    expect(trozoCon(grita, 'SELECT')?.clase).toBe('palabra')
    expect(trozoCon(susurra, 'select')?.clase).toBe('palabra')
  })

  it('TypeScript sí las distingue', () => {
    // La contraparte de la prueba anterior: sin esto, `Const` pasaría por
    // palabra reservada en un lenguaje donde no lo es. Sale en un solo trozo
    // porque `Const`, el hueco y `x` comparten clase y se juntan.
    expect(resalta('Const x', 'ts')[0]).toEqual([{ texto: 'Const x', clase: 'texto' }])
  })
})

describe('reglas propias de cada lenguaje (HU-39)', () => {
  it('un atributo de Rust va entero, corchete incluido', () => {
    const lineas = resalta('#[derive(Debug)]\nfn a() {}', 'rust')
    expect(lineas[0]).toEqual([{ texto: '#[derive(Debug)]', clase: 'anotacion' }])
  })

  it('una macro de Rust se lleva su admiración', () => {
    expect(trozoCon(resalta('println!("hola")', 'rust'), 'println!')?.clase).toBe('funcion')
  })

  it('una resta pegada no se confunde con una macro', () => {
    expect(trozoCon(resalta('if a!=b {}', 'rust'), 'a')?.clase).toBe('texto')
  })

  it('una etiqueta de vida no es una cadena abierta', () => {
    const lineas = resalta("fn a<'x>(b: &'x str) {}", 'rust')
    expect(trozoCon(lineas, "'x")?.clase).toBe('anotacion')
  })

  it('un decorador de Python se reconoce', () => {
    expect(trozoCon(resalta('@cache\ndef a(): pass', 'python'), '@cache')?.clase).toBe('anotacion')
  })

  it('en JSON la clave y el valor se distinguen', () => {
    const lineas = resalta('{ "nombre": "Snat" }', 'json')

    expect(trozoCon(lineas, '"nombre"')?.clase).toBe('tipo')
    expect(trozoCon(lineas, '"Snat"')?.clase).toBe('cadena')
  })

  it('en HTML la etiqueta y el atributo se distinguen', () => {
    const lineas = resalta('<a href="#">ir</a>', 'html')

    expect(trozoCon(lineas, '<a')?.clase).toBe('palabra')
    expect(trozoCon(lineas, 'href')?.clase).toBe('tipo')
    expect(trozoCon(lineas, '"#"')?.clase).toBe('cadena')
  })

  it('en CSS la propiedad, el color y la medida se distinguen', () => {
    const lineas = resalta('.a { color: #0D1B2A; margin: 12px }', 'css')

    expect(trozoCon(lineas, '.a')?.clase).toBe('palabra')
    expect(trozoCon(lineas, 'color')?.clase).toBe('tipo')
    expect(trozoCon(lineas, '#0D1B2A')?.clase).toBe('numero')
    expect(trozoCon(lineas, '12px')?.clase).toBe('numero')
  })

  it('en PowerShell el cmdlet, el parámetro y la variable se distinguen', () => {
    const lineas = resalta('$lista = Get-Process -Name snat', 'powershell')

    expect(trozoCon(lineas, '$lista')?.clase).toBe('tipo')
    expect(trozoCon(lineas, 'Get-Process')?.clase).toBe('funcion')
    expect(trozoCon(lineas, '-Name')?.clase).toBe('anotacion')
  })

  it('en Bash una variable se distingue del texto', () => {
    expect(trozoCon(resalta('echo "$HOME"', 'bash'), '$HOME')).toBeUndefined()
    expect(trozoCon(resalta('cd $HOME', 'bash'), '$HOME')?.clase).toBe('tipo')
  })

  it('en YAML la clave se distingue del valor', () => {
    const lineas = resalta('version: 1\nnombre: snat', 'yaml')

    expect(trozoCon(lineas, 'version')?.clase).toBe('tipo')
    expect(trozoCon(lineas, '1')?.clase).toBe('numero')
  })

  it('«texto sin resaltar» no colorea nada', () => {
    const lineas = resalta('const a = "1" // b', 'texto')
    expect(new Set(clases(lineas[0]!))).toEqual(new Set(['texto']))
  })
})

describe('el lenguaje que delata un nombre de archivo (HU-39)', () => {
  it('reconoce las extensiones que declara la tabla', () => {
    expect(lenguajeDe('main.rs')).toBe('rust')
    expect(lenguajeDe('App.svelte')).toBe('html')
    expect(lenguajeDe('consulta.SQL')).toBe('sql')
  })

  it('sin extensión conocida no se inventa ninguno', () => {
    expect(lenguajeDe('README')).toBeNull()
    expect(lenguajeDe('archivo.')).toBeNull()
    expect(lenguajeDe('cosa.xyz')).toBeNull()
  })
})
