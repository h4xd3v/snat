/**
 * El analizador que colorea el código de una imagen (HU-39).
 *
 * # Qué devuelve y por qué
 *
 * Una lista de líneas, y cada línea una lista de trozos con su clase. No HTML:
 * el destino es un lienzo, que dibuja texto y nada más. Devolver marcado
 * obligaría a crear un documento oculto, dejar que el navegador lo maquete y
 * después leer de ahí posiciones y colores, que es un camino largo para acabar
 * en el mismo sitio y con el tamaño de la imagen dependiendo del tema de la
 * aplicación.
 *
 * Las líneas también son la unidad del dibujo: un comentario de bloque de tres
 * líneas sale como tres trozos, uno por línea, y no como un trozo con saltos
 * dentro. Ver [`empuja`].
 *
 * # Un solo bucle
 *
 * El analizador no sabe de ningún lenguaje: todo lo que cambia está en
 * [`LENGUAJES`]. En cada posición prueba, **en este orden**: comentario de
 * línea, comentario de bloque, reglas del lenguaje, cadena larga, cadena,
 * número, identificador, signo. Ese orden es la única regla de precedencia que
 * hay, y por eso está escrito.
 *
 * Tres sitios donde el orden decide algo:
 *
 * - las comillas triples de Python tienen que ganarle a la simple, o un bloque
 *   de documentación se leería como una cadena vacía seguida de texto suelto;
 * - `//` dentro de una cadena no es un comentario, y no lo es porque la cadena
 *   se consume entera de una vez;
 * - las reglas van antes que las cadenas porque hay dos que lo necesitan: la
 *   clave de un objeto JSON **es** una cadena y hay que verla antes de
 *   tragársela como tal, y una etiqueta de vida de Rust (`'a`) empieza por la
 *   misma comilla que un carácter. Pero van después de los comentarios, para
 *   que la propiedad de un CSS comentado no se pinte como propiedad.
 */

import { LENGUAJES, type IdDeLenguaje, type Lenguaje } from './lenguajes'

/** Para qué sirve un trozo de texto; el tema le da color. */
export type Clase =
  | 'texto'
  | 'palabra'
  | 'tipo'
  | 'cadena'
  | 'comentario'
  | 'numero'
  | 'funcion'
  | 'anotacion'
  | 'signo'

/** Un trozo de línea que se pinta de un color. */
export interface Trozo {
  texto: string
  clase: Clase
}

/** Una línea de código ya clasificada. */
export type Linea = Trozo[]

/** Cuántos espacios ocupa un tabulador. */
export const ESPACIOS_POR_TABULADOR = 4

/** Signos que se pintan apagados para que el código no sea una pared de color. */
const SIGNOS = new Set('{}()[]<>;:,.=+-*/%&|!?~^'.split(''))

/** Un número, en las formas que comparten casi todos los lenguajes. */
const NUMERO = /0[xXbBoO][0-9a-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?/y

/** Un identificador: lo que puede ser palabra clave, tipo o llamada. */
const IDENTIFICADOR = /[A-Za-z_$][\w$]*/y

/**
 * Normaliza el código antes de analizarlo.
 *
 * Los tabuladores se convierten a espacios porque el dibujo coloca el texto por
 * columnas —tipografía monoespaciada, una posición por carácter— y un tabulador
 * no tiene una anchura definida ahí: saldría como un hueco de un carácter y el
 * código pegado al margen. Los retornos de carro se van para que una línea
 * acabe en un solo sitio.
 */
export function normaliza(codigo: string): string {
  return codigo.replace(/\r\n?/g, '\n').replace(/\t/g, ' '.repeat(ESPACIOS_POR_TABULADOR))
}

/**
 * Clasifica el código en líneas y trozos.
 *
 * El código se normaliza aquí: quien dibuja y quien mide reciben exactamente lo
 * mismo que se analizó, que es lo que hace que la imagen mida lo que se ve.
 */
export function resalta(codigo: string, id: IdDeLenguaje): Linea[] {
  const lenguaje: Lenguaje = LENGUAJES[id]
  const texto = normaliza(codigo)

  const lineas: Linea[] = []
  let actual: Linea = []

  /**
   * Añade un trozo, partiéndolo si cruza el fin de línea.
   *
   * Un comentario de bloque o una cadena larga llegan aquí con saltos dentro.
   * Partirlos es trabajo de este sitio y de ninguno más: si lo hiciera cada
   * caso del bucle, el que se olvidara dejaría una línea con un salto dentro y
   * el dibujo escribiría una línea encima de otra.
   */
  const empuja = (trozo: string, clase: Clase) => {
    const partes = trozo.split('\n')
    for (const [indice, parte] of partes.entries()) {
      if (indice > 0) {
        lineas.push(actual)
        actual = []
      }
      if (parte !== '') actual.push({ texto: parte, clase })
    }
  }

  /** Lo que casa un patrón anclado en la posición dada, o `null`. */
  const casa = (patron: RegExp, desde: number): string | null => {
    patron.lastIndex = desde
    return patron.exec(texto)?.[0] ?? null
  }

  const palabras = conjunto(lenguaje.palabras, lenguaje.ignoraMayusculas)
  const tipos = conjunto(lenguaje.tipos, lenguaje.ignoraMayusculas)
  const literales = conjunto(lenguaje.literales, lenguaje.ignoraMayusculas)

  let i = 0
  while (i < texto.length) {
    const caracter = texto[i]!

    if (caracter === '\n') {
      lineas.push(actual)
      actual = []
      i += 1
      continue
    }

    // --- Comentario hasta el fin de línea.
    const marcaDeLinea = lenguaje.lineaComentario.find((marca) => texto.startsWith(marca, i))
    if (marcaDeLinea !== undefined) {
      const fin = texto.indexOf('\n', i)
      const hasta = fin === -1 ? texto.length : fin
      empuja(texto.slice(i, hasta), 'comentario')
      i = hasta
      continue
    }

    // --- Comentario de bloque. Sin cierre, llega hasta el final: es lo que el
    // usuario está viendo en su editor mientras escribe, y mentirle con color
    // de código sobre algo que está comentado sería peor que quedarse corto.
    const bloque = lenguaje.bloqueComentario.find(([abre]) => texto.startsWith(abre, i))
    if (bloque !== undefined) {
      i = tramo(texto, i, bloque, (trozo) => empuja(trozo, 'comentario'))
      continue
    }

    // --- Reglas del lenguaje: lo que el bucle genérico no sabe ver.
    let regla = null
    for (const candidata of lenguaje.reglas) {
      const encontrado = casa(candidata.patron, i)
      if (encontrado !== null && encontrado !== '') {
        regla = { texto: encontrado, clase: candidata.clase }
        break
      }
    }
    if (regla !== null) {
      empuja(regla.texto, regla.clase)
      i += regla.texto.length
      continue
    }

    // --- Cadena larga: la que sí cruza el fin de línea.
    const larga = lenguaje.cadenasLargas.find(([abre]) => texto.startsWith(abre, i))
    if (larga !== undefined) {
      i = tramo(texto, i, larga, (trozo) => empuja(trozo, 'cadena'))
      continue
    }

    // --- Cadena normal: acaba en su comilla, en un salto de línea o en el
    // final. Lo de la línea importa: con una comilla sin cerrar —se escribe a
    // cada rato mientras uno teclea—, sin ese corte el resto del archivo se
    // pintaría de color cadena.
    if (lenguaje.cadenas.includes(caracter)) {
      i = cadena(texto, i, caracter, (trozo) => empuja(trozo, 'cadena'))
      continue
    }

    // --- Número.
    const numero = lenguaje.generico ? casa(NUMERO, i) : null
    if (numero !== null && /\d/.test(caracter)) {
      empuja(numero, 'numero')
      i += numero.length
      continue
    }

    // --- Identificador: palabra clave, tipo, literal, llamada o texto.
    const nombre = lenguaje.generico ? casa(IDENTIFICADOR, i) : null
    if (nombre !== null) {
      empuja(nombre, claseDelNombre(nombre, i + nombre.length, texto, lenguaje, {
        palabras,
        tipos,
        literales,
      }))
      i += nombre.length
      continue
    }

    // --- Lo que queda: un signo, o un carácter cualquiera.
    empuja(caracter, lenguaje.generico && SIGNOS.has(caracter) ? 'signo' : 'texto')
    i += 1
  }

  lineas.push(actual)
  return lineas.map(fusiona)
}

/** Las palabras de una lista, listas para preguntar por ellas. */
function conjunto(palabras: string[], ignoraMayusculas: boolean): Set<string> {
  return new Set(ignoraMayusculas ? palabras.map((palabra) => palabra.toLowerCase()) : palabras)
}

/**
 * Qué es un identificador: palabra reservada, tipo, literal, llamada o nada.
 *
 * La llamada se decide por lo que viene detrás —un paréntesis, con espacios o
 * sin ellos— y no por una lista de funciones conocidas, que no se puede tener.
 * Es la misma señal que usa quien lee el código.
 */
function claseDelNombre(
  nombre: string,
  despues: number,
  texto: string,
  lenguaje: Lenguaje,
  listas: { palabras: Set<string>; tipos: Set<string>; literales: Set<string> },
): Clase {
  const clave = lenguaje.ignoraMayusculas ? nombre.toLowerCase() : nombre

  if (listas.literales.has(clave)) return 'numero'
  if (listas.palabras.has(clave)) return 'palabra'
  if (listas.tipos.has(clave)) return 'tipo'

  const resto = texto.slice(despues, despues + 24)
  if (/^\s*\(/.test(resto)) return 'funcion'

  return 'texto'
}

/**
 * Consume un tramo delimitado —comentario de bloque, cadena larga— y lo entrega.
 *
 * Devuelve la posición siguiente. Sin cierre a la vista se llega hasta el final
 * del texto, que es lo que de verdad está pasando: el tramo está abierto.
 */
function tramo(
  texto: string,
  desde: number,
  [abre, cierra]: [string, string],
  entrega: (trozo: string) => void,
): number {
  const fin = texto.indexOf(cierra, desde + abre.length)
  const hasta = fin === -1 ? texto.length : fin + cierra.length
  entrega(texto.slice(desde, hasta))
  return hasta
}

/**
 * Consume una cadena de una línea, respetando las escapadas.
 *
 * `"dice \"hola\""` es una sola cadena: la barra invertida anula la comilla
 * siguiente. Sin esto, la cadena se cerraría en la primera comilla escapada y
 * lo que viniera detrás se leería como código.
 */
function cadena(
  texto: string,
  desde: number,
  comilla: string,
  entrega: (trozo: string) => void,
): number {
  let i = desde + 1
  while (i < texto.length) {
    const caracter = texto[i]!
    if (caracter === '\n') break
    if (caracter === '\\') {
      i += 2
      continue
    }
    i += 1
    if (caracter === comilla) break
  }

  const hasta = Math.min(i, texto.length)
  entrega(texto.slice(desde, hasta))
  return hasta
}

/**
 * Junta los trozos seguidos que comparten clase.
 *
 * El bucle produce un trozo por signo y por hueco, así que una línea normal
 * sale partida en veinte. Juntarlos no cambia lo que se ve y deja el resultado
 * legible: una prueba puede escribir lo que espera sin enumerar cada coma, y el
 * dibujo hace una llamada a `fillText` por trozo en vez de veinte.
 */
function fusiona(linea: Linea): Linea {
  const junta: Linea = []
  for (const trozo of linea) {
    const anterior = junta.at(-1)
    if (anterior !== undefined && anterior.clase === trozo.clase) {
      anterior.texto += trozo.texto
    } else {
      junta.push({ ...trozo })
    }
  }
  return junta
}

/** El texto de una línea, sin clases: lo que hace falta para medirla. */
export function textoDe(linea: Linea): string {
  return linea.map((trozo) => trozo.texto).join('')
}
