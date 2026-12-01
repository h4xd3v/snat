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
import { textoDe, type Linea, type Trozo } from './resaltado'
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
  /** Ancho máximo de la imagen en píxeles; sin él, la imagen crece con la línea más larga. */
  ancho_maximo: number
}

/** Cuerpo de letra más pequeño y más grande que se dejan elegir. */
export const CUERPO = { min: 11, max: 32 } as const

/** Margen alrededor del panel, en píxeles. */
export const MARGEN = { min: 0, max: 128 } as const

/** Ancho máximo de la imagen; 0 = sin límite. */
export const ANCHO_MAXIMO = { min: 200, max: 4096 } as const

/**
 * Columnas que ocupa la imagen aunque el código sea más estrecho.
 *
 * Sin un mínimo, `fn main() {}` daría una imagen de trece caracteres de ancho
 * que no parece una ventana, parece un recorte.
 */
export const COLUMNAS_MINIMAS = 28

/** Ancho mínimo del panel en píxeles lógicos; evita imágenes angostas con código corto. */
export const ANCHO_MINIMO_PANEL = 720

/** Tipografía del código: monoespaciada, y las que hay en Windows primero. */
export const TIPOGRAFIA =
  "'Cascadia Mono', Consolas, 'Courier New', 'Symbols Nerd Font Mono', monospace"

/**
 * Cuántas celdas ocupa un texto: una por carácter, contando por puntos de código.
 *
 * `String.length` cuenta unidades UTF-16, y los glifos de Nerd Fonts del plano
 * suplementario —casi todos los de Material— ocupan dos. Contarlos como dos
 * columnas dejaba un hueco detrás de cada uno y la línea más larga medía de más.
 */
export function celdas(texto: string): number {
  let total = 0
  for (const _ of texto) total += 1
  return total
}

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
    ancho_maximo: 720,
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
    ancho_maximo: entre(
      (crudo as Record<string, unknown>).ancho_maximo,
      0,
      ANCHO_MAXIMO.max,
      base.ancho_maximo,
    ),
  }
}

/** La clave si está en la tabla; `null` si no. */
export function enTabla<T extends object>(valor: unknown, tabla: T): keyof T | null {
  return typeof valor === 'string' && valor in tabla ? (valor as keyof T) : null
}

/** Un número dentro de su rango, redondeado; el de respaldo si no lo es. */
export function entre(valor: unknown, min: number, max: number, respaldo: number): number {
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
  /** Líneas que ocupa el título en la barra; `1` si no se envuelve, `0` sin título. */
  barraLineas: number
  /** Ancho de la columna de los números; `0` si no se numeran. */
  canal: number
  /** Relleno interior del panel. */
  relleno: number
  /** Distancia entre las líneas base de dos líneas seguidas. */
  interlineado: number
  /** Esquina superior izquierda del primer carácter del código. */
  codigo: { x: number; y: number }
  /** Cuántas líneas visuales tiene el código y cuántas columnas la más larga. */
  lineas: number
  columnas: number
  /** Anchura de un carácter, tal como se midió. */
  avance: number
  /** Número de línea original (1-based) de cada línea visual; `0` = continuación. */
  numerosOriginales: number[]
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
  numerosOriginales?: number[],
): Distribucion {
  const { cuerpo, margen, marco } = fragmento

  const interlineado = Math.round(cuerpo * 1.55)
  const relleno = Math.round(cuerpo * 1.25)
  const radio = marco === 'ninguno' ? Math.round(cuerpo * 0.3) : Math.round(cuerpo * 0.55)

  const columnas = Math.max(
    COLUMNAS_MINIMAS,
    ...lineas.map((linea) => celdas(textoDe(linea))),
  )

  const lineasOriginales = numerosOriginales
    ? Math.max(1, ...numerosOriginales)
    : lineas.length
  const digitos = String(Math.max(1, lineasOriginales)).length
  const canal = fragmento.numeros ? Math.round(avance * (digitos + 2)) : 0

  const anchoDelCodigo = Math.ceil(columnas * avance)
  let anchoDelPanel = canal + anchoDelCodigo + relleno * 2

  // Si hay título y no hay límite de ancho, se ensancha el panel lo necesario
  // para que el título quepa en dos líneas como máximo.
  if (fragmento.titulo !== '' && marco !== 'ninguno' && fragmento.ancho_maximo === 0) {
    const botones = marco === 'mac' ? Math.round(cuerpo * 3.4) : relleno
    const anchoPorCaracter = avance * 0.85
    const totalCaracteres = fragmento.titulo.length + 3
    const minParaTitulo = Math.ceil(totalCaracteres * anchoPorCaracter / 2) + botones * 2
    anchoDelPanel = Math.max(anchoDelPanel, minParaTitulo)
  }

  anchoDelPanel = Math.max(anchoDelPanel, ANCHO_MINIMO_PANEL)

  // El título se envuelve si no cabe.
  const barraDeUnaLinea = Math.round(cuerpo * 2.1)
  let barra: number
  let barraLineas: number
  if (marco === 'ninguno') {
    barra = 0
    barraLineas = 0
  } else if (fragmento.titulo === '') {
    barra = barraDeUnaLinea
    barraLineas = 0
  } else {
    const botones = marco === 'mac' ? Math.round(cuerpo * 3.4) : relleno
    const anchoParaTitulo = Math.max(1, anchoDelPanel - botones * 2)
    const anchoPorCaracter = avance * 0.62
    const totalCaracteres = fragmento.titulo.length + 3
    barraLineas = Math.max(1, Math.ceil((totalCaracteres * anchoPorCaracter) / anchoParaTitulo))
    const altoPorLinea = Math.round(cuerpo * 1.3)
    barra = Math.round(cuerpo * 0.8) + barraLineas * altoPorLinea
  }

  const altoDelPanel = barra + relleno * 2 + lineas.length * interlineado

  return {
    ancho: anchoDelPanel + margen * 2,
    alto: altoDelPanel + margen * 2,
    panel: { x: margen, y: margen, ancho: anchoDelPanel, alto: altoDelPanel },
    radio,
    barra,
    barraLineas,
    canal,
    relleno,
    interlineado,
    codigo: { x: margen + canal + relleno, y: margen + barra + relleno },
    lineas: lineas.length,
    columnas,
    avance,
    numerosOriginales: numerosOriginales ?? lineas.map((_, i) => i + 1),
  }
}

/** Resultado de envolver líneas largas al ancho máximo. */
export interface LineasEnvueltas {
  lineas: Linea[]
  numerosOriginales: number[]
}

/** Envuelve las líneas que excedan `maxColumnas`, trozo a trozo. */
export function envuelveLineas(
  lineas: Linea[],
  maxColumnas: number,
): LineasEnvueltas {
  const resultado: Linea[] = []
  const numeros: number[] = []

  for (let i = 0; i < lineas.length; i++) {
    const partes = envuelveLinea(lineas[i]!, maxColumnas)
    for (let j = 0; j < partes.length; j++) {
      resultado.push(partes[j]!)
      numeros.push(j === 0 ? i + 1 : 0)
    }
  }

  return { lineas: resultado, numerosOriginales: numeros }
}

function envuelveLinea(linea: Linea, maxColumnas: number): Linea[] {
  if (celdas(textoDe(linea)) <= maxColumnas) return [linea]

  const resultado: Linea[] = []
  let actual: Trozo[] = []
  let columna = 0

  for (const trozo of linea) {
    let restante = trozo.texto
    while (restante.length > 0) {
      const celdasRestantes = celdas(restante)
      const espacio = maxColumnas - columna

      if (celdasRestantes <= espacio) {
        actual.push({ texto: restante, clase: trozo.clase })
        columna += celdasRestantes
        restante = ''
      } else {
        let tomados = ''
        let celdasTomadas = 0
        for (const c of restante) {
          if (celdasTomadas >= espacio) break
          tomados += c
          celdasTomadas += 1
        }
        if (tomados.length > 0) {
          actual.push({ texto: tomados, clase: trozo.clase })
        }
        resultado.push(actual)
        actual = []
        columna = 0
        restante = restante.slice(tomados.length)
      }
    }
  }

  if (actual.length > 0) resultado.push(actual)
  return resultado.length > 0 ? resultado : [[{ texto: '', clase: 'plain' as never }]]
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
