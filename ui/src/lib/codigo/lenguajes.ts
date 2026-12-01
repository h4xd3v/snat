/**
 * Los lenguajes que Snat sabe resaltar (HU-39).
 *
 * # Datos, no código
 *
 * Añadir un lenguaje es añadir una entrada a esta tabla: el analizador de
 * [`./resaltado`] es uno solo y no sabe de ninguno en particular. Eso mantiene
 * el coste de cada lenguaje nuevo en escribir sus palabras, y evita el camino
 * contrario —un analizador por lenguaje— que termina en catorce variantes
 * ligeramente distintas del mismo bucle.
 *
 * # Qué no es esto
 *
 * No es una gramática. No se construye un árbol, no se valida nada y hay casos
 * que saldrán mal: un genérico anidado raro, una cadena interpolada con código
 * dentro, una macro que se inventa su propia sintaxis. Para una imagen de doce
 * líneas que alguien va a mirar, reconocer comentarios, cadenas, números,
 * palabras clave y llamadas es justo lo que se nota; el resto no.
 *
 * Esa fue la decisión consultada: analizador propio de una docena de lenguajes
 * frente a traer una dependencia con gramáticas de verdad. Si algún día hace
 * falta resaltar lenguajes raros de verdad, el sitio por donde entra es
 * [`resalta`], no esta tabla.
 */

import type { NombreNerd } from '../icons/nerd.generated'
import type { Clase } from './resaltado'

/** Una regla extra: lo que el analizador genérico no sabe ver. */
export interface Regla {
  /**
   * Patrón anclado (bandera `y`) que se prueba en la posición actual.
   *
   * Tiene que llevar la bandera `y`: el analizador le pone `lastIndex` y espera
   * que solo case justo ahí. Un patrón sin anclar encontraría la coincidencia
   * más adelante en el texto y el resaltado saldría descolocado.
   */
  patron: RegExp
  /** Clase con la que se pinta lo que casa. */
  clase: Clase
}

/** Cómo se analiza un lenguaje. */
export interface Lenguaje {
  /** Nombre que se enseña en el desplegable. */
  nombre: string
  /**
   * Su logotipo, de Nerd Fonts (ADR 0022). Va junto al selector y en la barra
   * de título de la imagen; `lenguaje-texto` para lo que no tiene logotipo.
   */
  icono: NombreNerd
  /** Extensiones de archivo que delatan este lenguaje, sin el punto. */
  extensiones: string[]
  /** Palabras reservadas. */
  palabras: string[]
  /** Tipos y nombres del entorno: `u32`, `String`, `console`. */
  tipos: string[]
  /**
   * Literales con nombre: `true`, `None`, `nil`.
   *
   * Van con la clase de los números y no con la de las palabras clave porque
   * son valores, y leerlos del color de un valor es lo que hace que un `true`
   * se distinga de un `if` de un vistazo.
   */
  literales: string[]
  /** Marcas de comentario hasta el fin de línea. */
  lineaComentario: string[]
  /** Pares de apertura y cierre de comentario de bloque. */
  bloqueComentario: [string, string][]
  /** Delimitadores de cadena que **no** cruzan el fin de línea. */
  cadenas: string[]
  /** Pares de delimitadores de cadena que sí lo cruzan: `'''`, `` ` ``. */
  cadenasLargas: [string, string][]
  /** Reglas extra, probadas antes de los identificadores. */
  reglas: Regla[]
  /** `true` si las palabras clave no distinguen mayúsculas (SQL, PowerShell). */
  ignoraMayusculas: boolean
  /**
   * `true` si se aplica la clasificación genérica: números, palabras y signos.
   *
   * Lo apaga «Texto sin resaltar», que es una opción de verdad y no un relleno
   * del desplegable: un fragmento de registro o una tabla pegada no son código,
   * y pintarles los números y los dos puntos de colores los hace más difíciles
   * de leer, no más fáciles. Con esto apagado el texto sale tal cual, y el marco
   * y el tema siguen sirviendo.
   */
  generico: boolean
}

/** Valores por defecto, para que cada entrada declare solo lo suyo. */
const BASE: Lenguaje = {
  nombre: '',
  icono: 'lenguaje-texto',
  extensiones: [],
  palabras: [],
  tipos: [],
  literales: [],
  lineaComentario: [],
  bloqueComentario: [],
  cadenas: [],
  cadenasLargas: [],
  reglas: [],
  ignoraMayusculas: false,
  generico: true,
}

/** Las llaves de C y compañía: comentarios y cadenas iguales en media docena. */
const LLAVES = {
  lineaComentario: ['//'],
  bloqueComentario: [['/*', '*/']] as [string, string][],
  cadenas: ['"', "'"],
}

/** Una cadena entre comillas dobles seguida de `:` es la clave de un objeto. */
const CLAVE_JSON: Regla = { patron: /"(?:[^"\\\n]|\\.)*"(?=\s*:)/y, clase: 'tipo' }

/** `$nombre`, `${nombre}`, `$1`: una variable de guion. */
const VARIABLE_GUION: Regla = { patron: /\$[{(]?[A-Za-z_@?#*][\w]*[})]?|\$\d+/y, clase: 'tipo' }

export const LENGUAJES = {
  texto: {
    ...BASE,
    nombre: 'Texto sin resaltar',
    extensiones: ['txt', 'log'],
    generico: false,
  },

  ts: {
    ...BASE,
    ...LLAVES,
    nombre: 'TypeScript',
    icono: 'lenguaje-ts',
    extensiones: ['ts', 'tsx', 'mts', 'cts'],
    palabras: [
      'abstract', 'as', 'async', 'await', 'break', 'case', 'catch', 'class', 'const',
      'continue', 'declare', 'default', 'delete', 'do', 'else', 'enum', 'export', 'extends',
      'finally', 'for', 'from', 'function', 'get', 'if', 'implements', 'import', 'in',
      'infer', 'instanceof', 'interface', 'is', 'keyof', 'let', 'namespace', 'new', 'of',
      'private', 'protected', 'public', 'readonly', 'return', 'satisfies', 'set', 'static',
      'super', 'switch', 'this', 'throw', 'try', 'type', 'typeof', 'var', 'void', 'while',
      'yield',
    ],
    tipos: [
      'any', 'bigint', 'boolean', 'never', 'number', 'object', 'string', 'symbol', 'unknown',
      'Array', 'Date', 'Error', 'JSON', 'Map', 'Math', 'Promise', 'Record', 'RegExp', 'Set',
      'console', 'document', 'window',
    ],
    literales: ['true', 'false', 'null', 'undefined', 'NaN', 'Infinity'],
    cadenasLargas: [['`', '`']],
  },

  js: {
    ...BASE,
    ...LLAVES,
    nombre: 'JavaScript',
    icono: 'lenguaje-js',
    extensiones: ['js', 'jsx', 'mjs', 'cjs'],
    palabras: [
      'async', 'await', 'break', 'case', 'catch', 'class', 'const', 'continue', 'default',
      'delete', 'do', 'else', 'export', 'extends', 'finally', 'for', 'from', 'function', 'get',
      'if', 'import', 'in', 'instanceof', 'let', 'new', 'of', 'return', 'set', 'static',
      'super', 'switch', 'this', 'throw', 'try', 'typeof', 'var', 'void', 'while', 'yield',
    ],
    tipos: [
      'Array', 'Date', 'Error', 'JSON', 'Map', 'Math', 'Object', 'Promise', 'RegExp', 'Set',
      'console', 'document', 'window',
    ],
    literales: ['true', 'false', 'null', 'undefined', 'NaN', 'Infinity'],
    cadenasLargas: [['`', '`']],
  },

  rust: {
    ...BASE,
    ...LLAVES,
    nombre: 'Rust',
    icono: 'lenguaje-rust',
    extensiones: ['rs'],
    palabras: [
      'as', 'async', 'await', 'break', 'const', 'continue', 'crate', 'dyn', 'else', 'enum',
      'extern', 'fn', 'for', 'if', 'impl', 'in', 'let', 'loop', 'match', 'mod', 'move', 'mut',
      'pub', 'ref', 'return', 'self', 'static', 'struct', 'super', 'trait', 'type', 'unsafe',
      'use', 'where', 'while',
    ],
    tipos: [
      'Arc', 'Box', 'HashMap', 'HashSet', 'Option', 'PathBuf', 'Rc', 'Result', 'Self', 'String',
      'Vec', 'bool', 'char', 'f32', 'f64', 'i8', 'i16', 'i32', 'i64', 'isize', 'str', 'u8',
      'u16', 'u32', 'u64', 'usize',
    ],
    literales: ['true', 'false', 'None', 'Some', 'Ok', 'Err'],
    // `#[derive(Debug)]` y `#![allow(…)]`: el atributo entero, corchete incluido,
    // porque lo de dentro no es código que convenga analizar aparte.
    reglas: [
      { patron: /#!?\[[^\n\]]*\]/y, clase: 'anotacion' },
      // `println!`, `vec!`: la admiración forma parte del nombre de la macro.
      // El `(?!=)` deja fuera `a!=b` escrito sin espacios, que no es una macro.
      { patron: /[A-Za-z_]\w*!(?!=)/y, clase: 'funcion' },
      // `'a`: una etiqueta de vida, que si no se tomaría por una cadena abierta.
      { patron: /'[a-z_]\w*\b(?!')/y, clase: 'anotacion' },
    ],
  },

  python: {
    ...BASE,
    nombre: 'Python',
    icono: 'lenguaje-python',
    extensiones: ['py', 'pyi'],
    palabras: [
      'and', 'as', 'assert', 'async', 'await', 'break', 'case', 'class', 'continue', 'def',
      'del', 'elif', 'else', 'except', 'finally', 'for', 'from', 'global', 'if', 'import',
      'in', 'is', 'lambda', 'match', 'nonlocal', 'not', 'or', 'pass', 'raise', 'return', 'try',
      'while', 'with', 'yield',
    ],
    tipos: [
      'bool', 'bytes', 'dict', 'float', 'int', 'list', 'object', 'self', 'set', 'str', 'tuple',
      'type', 'Exception', 'ValueError', 'TypeError',
    ],
    literales: ['True', 'False', 'None'],
    lineaComentario: ['#'],
    cadenas: ['"', "'"],
    // Las triples van antes que las simples: el analizador prueba en orden y
    // `"""` tiene que ganarle a `"`, o una cadena de bloque se leería como una
    // cadena vacía seguida de texto.
    cadenasLargas: [
      ['"""', '"""'],
      ["'''", "'''"],
    ],
    reglas: [{ patron: /@[A-Za-z_][\w.]*/y, clase: 'anotacion' }],
  },

  sql: {
    ...BASE,
    nombre: 'SQL',
    icono: 'lenguaje-sql',
    extensiones: ['sql'],
    palabras: [
      'add', 'all', 'alter', 'and', 'as', 'asc', 'begin', 'between', 'by', 'case', 'cast',
      'check', 'column', 'commit', 'constraint', 'create', 'cross', 'default', 'delete',
      'desc', 'distinct', 'drop', 'else', 'end', 'exists', 'foreign', 'from', 'full', 'group',
      'having', 'if', 'in', 'index', 'inner', 'insert', 'into', 'is', 'join', 'key', 'left',
      'like', 'limit', 'not', 'offset', 'on', 'or', 'order', 'outer', 'primary', 'references',
      'right', 'rollback', 'select', 'set', 'table', 'then', 'union', 'unique', 'update',
      'values', 'view', 'when', 'where', 'with',
    ],
    tipos: [
      'blob', 'boolean', 'char', 'date', 'datetime', 'decimal', 'float', 'int', 'integer',
      'numeric', 'real', 'text', 'timestamp', 'varchar',
    ],
    literales: ['null', 'true', 'false'],
    lineaComentario: ['--'],
    bloqueComentario: [['/*', '*/']],
    cadenas: ["'", '"'],
    ignoraMayusculas: true,
  },

  json: {
    ...BASE,
    nombre: 'JSON',
    icono: 'lenguaje-json',
    extensiones: ['json', 'jsonc', 'webmanifest'],
    literales: ['true', 'false', 'null'],
    cadenas: ['"'],
    reglas: [CLAVE_JSON],
  },

  yaml: {
    ...BASE,
    nombre: 'YAML',
    icono: 'lenguaje-yaml',
    extensiones: ['yml', 'yaml'],
    literales: ['true', 'false', 'null', 'yes', 'no', 'on', 'off'],
    lineaComentario: ['#'],
    cadenas: ['"', "'"],
    reglas: [
      // Una clave es lo que precede a los dos puntos al principio de la línea;
      // `(?<=^|\n)` deja fuera el `http://` de un valor, que llevaría dos.
      { patron: /(?<=^|\n)(\s*-?\s*)([\w.$/-]+)(?=\s*:)/y, clase: 'tipo' },
      { patron: /&[\w-]+|\*[\w-]+/y, clase: 'anotacion' },
    ],
  },

  bash: {
    ...BASE,
    nombre: 'Bash',
    icono: 'lenguaje-bash',
    extensiones: ['sh', 'bash', 'zsh'],
    palabras: [
      'break', 'case', 'cd', 'continue', 'declare', 'do', 'done', 'elif', 'else', 'esac',
      'exit', 'export', 'fi', 'for', 'function', 'if', 'in', 'local', 'read', 'readonly',
      'return', 'set', 'shift', 'source', 'then', 'trap', 'unset', 'until', 'while',
    ],
    tipos: ['echo', 'printf', 'test'],
    lineaComentario: ['#'],
    cadenas: ['"', "'"],
    reglas: [VARIABLE_GUION],
  },

  powershell: {
    ...BASE,
    nombre: 'PowerShell',
    icono: 'lenguaje-powershell',
    extensiones: ['ps1', 'psm1', 'psd1'],
    palabras: [
      'begin', 'break', 'catch', 'class', 'continue', 'do', 'dynamicparam', 'else', 'elseif',
      'end', 'enum', 'exit', 'filter', 'finally', 'for', 'foreach', 'function', 'if', 'in',
      'param', 'process', 'return', 'switch', 'throw', 'trap', 'try', 'until', 'using',
      'while',
    ],
    // `$true` y `$null` no van aquí: la regla de las variables los coge antes
    // —empiezan por `$`— y declararlos dos veces sería declararlos en el sitio
    // que no manda.
    lineaComentario: ['#'],
    bloqueComentario: [['<#', '#>']],
    cadenas: ['"', "'"],
    ignoraMayusculas: true,
    reglas: [
      // Un cmdlet se reconoce por la forma: Verbo-Nombre. Es lo que distingue
      // `Get-Process` de una variable, sin tener que listar los mil que hay.
      { patron: /\b[A-Z][a-z]+-[A-Z]\w+/y, clase: 'funcion' },
      // `-Recurse`, `-ErrorAction`: los parámetros, que no son restas.
      { patron: /(?<=\s)-[A-Za-z]\w+/y, clase: 'anotacion' },
      { patron: /\$[A-Za-z_][\w:]*/y, clase: 'tipo' },
    ],
  },

  html: {
    ...BASE,
    nombre: 'HTML',
    icono: 'lenguaje-html',
    extensiones: ['html', 'htm', 'svelte', 'vue', 'xml', 'svg'],
    bloqueComentario: [['<!--', '-->']],
    cadenas: ['"', "'"],
    reglas: [
      { patron: /<!DOCTYPE[^>\n]*>/iy, clase: 'anotacion' },
      // La etiqueta: `<div`, `</div`, `<my-elemento`.
      { patron: /<\/?[A-Za-z][\w:-]*/y, clase: 'palabra' },
      // El atributo, que es lo que precede al igual.
      { patron: /[A-Za-z_@:][\w.:-]*(?=\s*=)/y, clase: 'tipo' },
    ],
  },

  css: {
    ...BASE,
    nombre: 'CSS',
    icono: 'lenguaje-css',
    extensiones: ['css', 'scss', 'less'],
    bloqueComentario: [['/*', '*/']],
    cadenas: ['"', "'"],
    reglas: [
      { patron: /@[a-z-]+/y, clase: 'anotacion' },
      // La propiedad: lo que precede a los dos puntos dentro de un bloque.
      { patron: /[-a-zA-Z]+(?=\s*:)/y, clase: 'tipo' },
      // El color va **antes** que los selectores: los dos empiezan por
      // almohadilla, y si ganara el selector, `#0D1B2A` se pintaría como si
      // fuera el id de un elemento.
      { patron: /#[0-9a-fA-F]{3,8}\b/y, clase: 'numero' },
      // Selectores de clase, de id y variables propias.
      { patron: /--[\w-]+|[.#][\w-]+/y, clase: 'palabra' },
      // Una medida con su unidad va entera, para que el `px` no quede suelto.
      { patron: /\d+(?:\.\d+)?(?:px|em|rem|%|vh|vw|fr|s|ms|deg)/y, clase: 'numero' },
    ],
  },

  java: {
    ...BASE,
    ...LLAVES,
    nombre: 'Java',
    icono: 'lenguaje-java',
    extensiones: ['java'],
    palabras: [
      'abstract', 'break', 'case', 'catch', 'class', 'const', 'continue', 'default', 'do',
      'else', 'enum', 'extends', 'final', 'finally', 'for', 'if', 'implements', 'import',
      'instanceof', 'interface', 'native', 'new', 'package', 'private', 'protected', 'public',
      'record', 'return', 'static', 'super', 'switch', 'synchronized', 'this', 'throw',
      'throws', 'transient', 'try', 'var', 'volatile', 'while',
    ],
    tipos: [
      'boolean', 'byte', 'char', 'double', 'float', 'int', 'long', 'short', 'void', 'Boolean',
      'Double', 'Exception', 'Integer', 'List', 'Map', 'Object', 'Optional', 'Set', 'String',
    ],
    literales: ['true', 'false', 'null'],
    reglas: [{ patron: /@[A-Z]\w*/y, clase: 'anotacion' }],
  },

  csharp: {
    ...BASE,
    ...LLAVES,
    nombre: 'C#',
    icono: 'lenguaje-csharp',
    extensiones: ['cs'],
    palabras: [
      'abstract', 'as', 'async', 'await', 'base', 'break', 'case', 'catch', 'class', 'const',
      'continue', 'default', 'do', 'else', 'enum', 'event', 'finally', 'for', 'foreach', 'get',
      'if', 'in', 'interface', 'internal', 'is', 'lock', 'namespace', 'new', 'out', 'override',
      'params', 'partial', 'private', 'protected', 'public', 'readonly', 'record', 'ref',
      'return', 'sealed', 'set', 'static', 'struct', 'switch', 'this', 'throw', 'try', 'using',
      'var', 'virtual', 'void', 'while', 'yield',
    ],
    tipos: [
      'bool', 'byte', 'char', 'decimal', 'double', 'float', 'int', 'long', 'object', 'short',
      'string', 'uint', 'ulong', 'Dictionary', 'Exception', 'IEnumerable', 'List', 'String',
      'Task',
    ],
    literales: ['true', 'false', 'null'],
  },

  go: {
    ...BASE,
    ...LLAVES,
    nombre: 'Go',
    icono: 'lenguaje-go',
    extensiones: ['go'],
    palabras: [
      'break', 'case', 'chan', 'const', 'continue', 'default', 'defer', 'else', 'fallthrough',
      'for', 'func', 'go', 'goto', 'if', 'import', 'interface', 'map', 'package', 'range',
      'return', 'select', 'struct', 'switch', 'type', 'var',
    ],
    tipos: [
      'any', 'bool', 'byte', 'complex64', 'complex128', 'error', 'float32', 'float64', 'int',
      'int8', 'int16', 'int32', 'int64', 'rune', 'string', 'uint', 'uint8', 'uint16', 'uint32',
      'uint64', 'uintptr',
    ],
    literales: ['true', 'false', 'nil', 'iota'],
    cadenasLargas: [['`', '`']],
  },

  http: {
    ...BASE,
    nombre: 'HTTP',
    icono: 'lenguaje-texto',
    extensiones: ['http'],
    palabras: [
      'GET', 'POST', 'PUT', 'DELETE', 'PATCH', 'HEAD', 'OPTIONS', 'CONNECT', 'TRACE',
    ],
    literales: ['true', 'false', 'null'],
    cadenas: ['"', "'"],
    reglas: [
      { patron: /HTTP\/[\d.]+/y, clase: 'tipo' },
      { patron: /[A-Za-z][\w-]*(?=\s*:)/y, clase: 'tipo' },
      { patron: /\/[\w./?&=%#@!$+~,;*()-]*/y, clase: 'cadena' },
    ],
    generico: true,
  },
} satisfies Record<string, Lenguaje>

/** Identificador de un lenguaje de la tabla. */
export type IdDeLenguaje = keyof typeof LENGUAJES

/** Los lenguajes para el desplegable, con «Texto sin resaltar» primero. */
export const LISTA_DE_LENGUAJES: { id: IdDeLenguaje; nombre: string; icono: NombreNerd }[] = (
  Object.keys(LENGUAJES) as IdDeLenguaje[]
).map((id) => ({ id, nombre: LENGUAJES[id].nombre, icono: LENGUAJES[id].icono }))

/**
 * El lenguaje que delata un nombre de archivo, o `null` si no lo delata.
 *
 * Se usa con el título del marco: quien escribe `main.rs` acaba de decir en qué
 * lenguaje está el código, y hacer que además lo elija en un desplegable es
 * pedirle dos veces lo mismo. Solo se aplica mientras el usuario no haya
 * elegido a mano; ver [`Codigo.svelte`].
 */
export function lenguajeDe(nombre: string): IdDeLenguaje | null {
  const punto = nombre.lastIndexOf('.')
  if (punto === -1 || punto === nombre.length - 1) return null

  const extension = nombre.slice(punto + 1).toLowerCase()
  for (const id of Object.keys(LENGUAJES) as IdDeLenguaje[]) {
    // `texto` declara `txt` y `log`, y vale: lo que no se puede es que gane por
    // estar primero cuando otro lenguaje reclama la misma extensión.
    if (LENGUAJES[id].extensiones.includes(extension)) return id
  }
  return null
}
