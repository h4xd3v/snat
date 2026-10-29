/**
 * El fragmento de código y la geometría de su imagen (HU-39).
 *
 * # Por qué la geometría va aparte del dibujo
 *
 * Todo lo que es aritmética está aquí y no en [`./dibuja`]: qué mide la imagen,
 * dónde empieza el código, cuánto ocupa la columna de los números. Así se puede
 * comprobar sin un lienzo —no hay `canvas` en las pruebas de nodo— y la imagen
 * mide lo mismo que se mide, que es la propiedad que importa: el PNG no puede
 * salir con el código cortado por la derecha.
 *
 * Lo único que el dibujo sabe y esto no es cuánto mide un carácter, y por eso
 * entra como argumento (`avance`). La tipografía es monoespaciada a propósito:
 * con una proporcional habría que medir carácter a carácter y la columna de
 * números dejaría de cuadrar.
 */

import { LENGUAJES, type IdDeLenguaje } from './lenguajes'
import { textoDe, type Linea } from './resaltado'
import { TEMAS, type IdDeTema } from './temas'

/** Marco alrededor del código. */
export type IdDeMarco = 'mac' | 'barra' | 'ninguno'

/** Los marcos, para el desplegable. */
export const MARCOS: { id: IdDeMarco; nombre: string }[] = [
  { id: 'mac', nombre: 'Ventana de macOS' },
  { id: 'barra', nombre: 'Barra con título' },
  { id: 'ninguno', nombre: 'Sin marco' },
]

/**
 * Lo que hace falta para volver a producir la imagen.
 *
 * Es lo que se guarda en la biblioteca, en JSON, junto a la ficha de la imagen:
 * con esto y nada más se regenera el PNG idéntico. Por eso no lleva nada
 * calculado —ni el tamaño, ni las líneas ya analizadas—: un dato calculado que
 * se guarda es un dato que puede contradecir a su origen.
 */
export interface Fragmento {
  /** El código, tal como se escribió. */
  codigo: string
  /** Lenguaje con el que se resalta. */
  lenguaje: IdDeLenguaje
  /** Tema de color. */
  tema: IdDeTema
  /** Marco alrededor. */
  marco: IdDeMarco
  /** Título de la barra; vacío la deja sin texto. */
  titulo: string
  /** `true` si se numeran las líneas. */
  numeros: boolean
  /** Cuerpo de letra en píxeles. */
  cuerpo: number
  /** Relleno alrededor del panel, en píxeles. */
  margen: number
  /** `true` si el panel proyecta sombra sobre el papel. */
  sombra: boolean
}

/** Cuerpo de letra más pequeño y más grande que se dejan elegir. */
export const CUERPO = { min: 11, max: 32 } as const

/** Margen alrededor del panel, en píxeles. */
export const MARGEN = { min: 0, max: 128 } as const

/**
 * Columnas que ocupa la imagen aunque el código sea más estrecho.
 *
 * Sin un mínimo, `fn main() {}` daría una imagen de trece caracteres de ancho
 * que no parece una ventana, parece un recorte.
 */
export const COLUMNAS_MINIMAS = 28

/** Tipografía del código: monoespaciada, y las que hay en Windows primero. */
export const TIPOGRAFIA = "'Cascadia Mono', Consolas, 'Courier New', monospace"

/** Un fragmento recién empezado, con algo que mirar. */
export function fragmentoNuevo(): Fragmento {
  return {
    codigo: '',
    lenguaje: 'ts',
    tema: 'noche',
    marco: 'mac',
    titulo: '',
    numeros: true,
    cuerpo: 16,
    margen: 32,
    sombra: true,
  }
}

/**
 * Lee un fragmento guardado, arreglando lo que no cuadre.
 *
 * Un lenguaje o un tema que ya no existen —se renombró una entrada, el JSON
 * viene de una versión posterior— no pueden dejar la imagen sin poder abrirse:
 * se cae al valor por defecto y el usuario ve su código, que es lo que vino a
 * buscar. Devuelve `null` solo si el texto no es ni un objeto.
 */
export function leeFragmento(json: string): Fragmento | null {
  let crudo: unknown
  try {
    crudo = JSON.parse(json)
  } catch {
    return null
  }
  if (crudo === null || typeof crudo !== 'object') return null

  const campos = crudo as Partial<Record<keyof Fragmento, unknown>>
  const base = fragmentoNuevo()

  return {
    codigo: typeof campos.codigo === 'string' ? campos.codigo : '',
    lenguaje: enTabla(campos.lenguaje, LENGUAJES) ?? base.lenguaje,
    tema: enTabla(campos.tema, TEMAS) ?? base.tema,
    marco: MARCOS.some((marco) => marco.id === campos.marco)
      ? (campos.marco as IdDeMarco)
      : base.marco,
    titulo: typeof campos.titulo === 'string' ? campos.titulo : '',
    numeros: typeof campos.numeros === 'boolean' ? campos.numeros : base.numeros,
    cuerpo: entre(campos.cuerpo, CUERPO.min, CUERPO.max, base.cuerpo),
    margen: entre(campos.margen, MARGEN.min, MARGEN.max, base.margen),
    sombra: typeof campos.sombra === 'boolean' ? campos.sombra : base.sombra,
  }
}

/** La clave si está en la tabla; `null` si no. */
function enTabla<T extends object>(valor: unknown, tabla: T): keyof T | null {
  return typeof valor === 'string' && valor in tabla ? (valor as keyof T) : null
}

/** Un número dentro de su rango, redondeado; el de respaldo si no lo es. */
function entre(valor: unknown, min: number, max: number, respaldo: number): number {
  if (typeof valor !== 'number' || !Number.isFinite(valor)) return respaldo
  return Math.round(Math.min(max, Math.max(min, valor)))
}

/** Dónde va cada cosa dentro de la imagen, en píxeles. */
export interface Distribucion {
  /** Tamaño de la imagen completa. */
  ancho: number
  alto: number
  /** El panel del código, dentro del papel. */
  panel: { x: number; y: number; ancho: number; alto: number }
  /** Radio de las esquinas del panel. */
  radio: number
  /** Alto de la barra de título; `0` sin marco. */
  barra: number
  /** Ancho de la columna de los números; `0` si no se numeran. */
  canal: number
  /** Relleno interior del panel. */
  relleno: number
  /** Distancia entre las líneas base de dos líneas seguidas. */
  interlineado: number
  /** Esquina superior izquierda del primer carácter del código. */
  codigo: { x: number; y: number }
  /** Cuántas líneas tiene el código y cuántas columnas la más larga. */
  lineas: number
  columnas: number
  /** Anchura de un carácter, tal como se midió. */
  avance: number
}

/**
 * Calcula la geometría de la imagen.
 *
 * `avance` es lo que mide un carácter con la tipografía y el cuerpo elegidos;
 * lo mide quien tiene un lienzo delante. `lineas` son las del código ya
 * analizado, para no volver a analizarlo aquí: medir y dibujar tienen que ver
 * exactamente las mismas líneas o la imagen saldrá cortada.
 */
export function distribuye(
  fragmento: Fragmento,
  avance: number,
  lineas: Linea[],
): Distribucion {
  const { cuerpo, margen, marco } = fragmento

  const interlineado = Math.round(cuerpo * 1.55)
  const relleno = Math.round(cuerpo * 1.25)
  const barra = marco === 'ninguno' ? 0 : Math.round(cuerpo * 2.1)
  const radio = marco === 'ninguno' ? Math.round(cuerpo * 0.3) : Math.round(cuerpo * 0.55)

  const columnas = Math.max(
    COLUMNAS_MINIMAS,
    ...lineas.map((linea) => textoDe(linea).length),
  )

  // La columna de los números: sus dígitos más dos de aire, para que el código
  // no quede pegado al número y la línea 100 no empuje a las demás.
  const digitos = String(Math.max(1, lineas.length)).length
  const canal = fragmento.numeros ? Math.round(avance * (digitos + 2)) : 0

  const anchoDelCodigo = Math.ceil(columnas * avance)
  let anchoDelPanel = canal + anchoDelCodigo + relleno * 2

  // Con marco, el panel tiene que dar de sí para el título y los botones; si no,
  // un título largo saldría cortado por la mitad. Los botones se reservan a los
  // dos lados para que el título quede centrado de verdad.
  if (marco !== 'ninguno' && fragmento.titulo !== '') {
    const botones = marco === 'mac' ? Math.round(cuerpo * 3.4) : relleno
    const anchoDelTitulo = Math.ceil(fragmento.titulo.length * avance * 0.62)
    anchoDelPanel = Math.max(anchoDelPanel, botones * 2 + anchoDelTitulo + relleno * 2)
  }

  const altoDelPanel = barra + relleno * 2 + lineas.length * interlineado

  return {
    ancho: anchoDelPanel + margen * 2,
    alto: altoDelPanel + margen * 2,
    panel: { x: margen, y: margen, ancho: anchoDelPanel, alto: altoDelPanel },
    radio,
    barra,
    canal,
    relleno,
    interlineado,
    codigo: { x: margen + canal + relleno, y: margen + barra + relleno },
    lineas: lineas.length,
    columnas,
    avance,
  }
}

/**
 * Un código de muestra, para que la pantalla no arranque en blanco.
 *
 * Se eligió uno que enseñe de golpe lo que el resaltado distingue —comentario,
 * cadena, número, tipo, llamada— porque la primera impresión de la pantalla es
 * si el resaltado funciona.
 */
export const CODIGO_DE_MUESTRA = `// Pega aquí tu código y elige el lenguaje.
export function saluda(nombre: string): string {
  const veces = 3
  return \`Hola, \${nombre}!\`.repeat(veces)
}
`
