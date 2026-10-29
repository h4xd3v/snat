/**
 * Temas de la imagen de código (HU-39).
 *
 * # Qué es un tema aquí
 *
 * Los colores de **la imagen que se produce**, no los de la aplicación. Son
 * cosas distintas y por eso no salen de `tokens.css`: la interfaz de Snat la ve
 * su usuario y sigue la guía de marca —el rojo reservado para lo accionable,
 * contraste AA sobre el fondo de la aplicación—, mientras que esto acaba en un
 * PNG que se pega en un documento o en una incidencia, donde lo que manda es
 * que el código se lea y que cada clase se distinga de las demás.
 *
 * El rojo rosado de las palabras clave es justo el caso: dentro de una imagen no
 * hay nada que pulsar, así que no compite con el rojo de marca.
 *
 * # El contraste sí es el mismo
 *
 * Cada color de sintaxis cumple 4,5:1 contra el fondo del panel en el que se
 * pinta, y los apagados —números de línea, título— también. Lo vigila
 * `temas.test.ts`, que recorre los cuatro temas y falla con el nombre del color
 * que se queda corto: un tema «bonito» con comentarios a 2,8:1 es una imagen
 * que no se puede leer en un proyector.
 */

import type { Clase } from './resaltado'

/** Los colores de un tema. */
export interface Tema {
  /** Nombre que se enseña en el desplegable. */
  nombre: string
  /** `true` si es un tema oscuro; decide el color de los botones del marco. */
  oscuro: boolean
  /** Relleno de alrededor del panel: el «papel» sobre el que va la ventana. */
  papel: string
  /** Fondo del bloque de código. */
  panel: string
  /** Fondo de la barra de título del marco. */
  barra: string
  /** Color del texto sin clase propia. */
  texto: string
  /** Color de lo secundario: números de línea y título del marco. */
  tenue: string
  /** Un trazo muy tenue para separar la barra del código; `null` si no lleva. */
  filo: string | null
  /**
   * Borde de la ventana entera.
   *
   * Hace falta aunque el papel ya se distinga del panel: es lo que dibuja el
   * canto de la ventana y lo que hace que las esquinas redondeadas se **vean**
   * en vez de intuirse. Sin él, la imagen se lee como un rectángulo de código
   * sobre un fondo, que es justo como se reportó: «sale cuadrado».
   */
  borde: string
  /** Color de cada clase del resaltado. */
  colores: Record<Clase, string>
}

/** Identificador de un tema. */
export type IdDeTema = keyof typeof TEMAS

export const TEMAS = {
  noche: {
    nombre: 'Noche',
    oscuro: true,
    papel: '#1B2C42',
    panel: '#0D1B2A',
    barra: '#16263A',
    texto: '#E8EEF7',
    tenue: '#8FA0B5',
    filo: '#1E3148',
    borde: '#38516E',
    colores: {
      texto: '#E8EEF7',
      palabra: '#FF8FAC',
      tipo: '#7FD7EE',
      cadena: '#9BE39B',
      comentario: '#8798AD',
      numero: '#FFC978',
      funcion: '#A9BEFF',
      anotacion: '#DCA8FF',
      signo: '#B4C2D4',
    },
  },

  dia: {
    nombre: 'Día',
    oscuro: false,
    papel: '#E6ECF2',
    panel: '#FFFFFF',
    barra: '#F1F5F9',
    texto: '#0D1B2A',
    tenue: '#5A6A7C',
    filo: '#DDE4EC',
    borde: '#BFCAD6',
    colores: {
      texto: '#0D1B2A',
      palabra: '#A3126B',
      tipo: '#0A5F75',
      cadena: '#1B6B36',
      comentario: '#5A6A7C',
      numero: '#8A4A05',
      funcion: '#2A3FA0',
      anotacion: '#6A2BAF',
      signo: '#46566A',
    },
  },

  tinta: {
    nombre: 'Tinta',
    oscuro: true,
    // Negro de verdad y colores muy claros: es el tema para proyectar, donde
    // los grises de «Noche» se lavan y los comentarios desaparecen.
    papel: '#232323',
    panel: '#0B0B0B',
    barra: '#1A1A1A',
    texto: '#F5F5F5',
    tenue: '#A8A8A8',
    filo: '#242424',
    borde: '#4A4A4A',
    colores: {
      texto: '#F5F5F5',
      palabra: '#FFA3BE',
      tipo: '#8FE3F5',
      cadena: '#A8EEA8',
      comentario: '#A8A8A8',
      numero: '#FFD28A',
      funcion: '#B9CBFF',
      anotacion: '#E6BBFF',
      signo: '#CFCFCF',
    },
  },

  papel: {
    nombre: 'Papel',
    oscuro: false,
    // Cálido y de poco contraste de fondo, para documentación impresa.
    papel: '#E6DAC3',
    panel: '#FBF6EC',
    barra: '#F1E9DA',
    texto: '#2A2418',
    tenue: '#6B6150',
    filo: '#E2D8C5',
    borde: '#C8B99F',
    colores: {
      texto: '#2A2418',
      palabra: '#9B1D5E',
      tipo: '#15606B',
      cadena: '#2C6327',
      comentario: '#6B6150',
      numero: '#8A4A05',
      funcion: '#2F3E96',
      anotacion: '#6A2BAF',
      signo: '#544B3C',
    },
  },
} satisfies Record<string, Tema>

/** Los temas para el desplegable. */
export const LISTA_DE_TEMAS: { id: IdDeTema; nombre: string }[] = (
  Object.keys(TEMAS) as IdDeTema[]
).map((id) => ({ id, nombre: TEMAS[id].nombre }))

/**
 * Los tres botones de un marco de macOS, de izquierda a derecha.
 *
 * Los colores son los de siempre —cerrar, minimizar, maximizar— y no salen del
 * tema: son los que hacen que el marco se reconozca. Un tema que los recolorea
 * deja de parecer una ventana y pasa a ser un rectángulo con tres puntos.
 */
export const BOTONES_MAC = ['#FF5F57', '#FEBC2E', '#28C840'] as const

/**
 * Contraste entre dos colores, según WCAG 2.1.
 *
 * Vive aquí y no en la prueba porque es lo que define si un tema vale: un tema
 * nuevo se añade comprobando esto, y tenerlo a mano es lo que hace que se
 * compruebe. Acepta `#rgb` y `#rrggbb`.
 */
export function contraste(uno: string, otro: string): number {
  const claro = Math.max(luminancia(uno), luminancia(otro))
  const oscuro = Math.min(luminancia(uno), luminancia(otro))
  return (claro + 0.05) / (oscuro + 0.05)
}

/** Luminancia relativa de un color en notación hexadecimal. */
function luminancia(color: string): number {
  const [r, g, b] = canales(color).map((canal) => {
    const normal = canal / 255
    return normal <= 0.03928 ? normal / 12.92 : ((normal + 0.055) / 1.055) ** 2.4
  }) as [number, number, number]

  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

/** Los tres canales de un color hexadecimal, de 0 a 255. */
function canales(color: string): [number, number, number] {
  const limpio = color.replace('#', '')
  const largo =
    limpio.length === 3
      ? limpio
          .split('')
          .map((digito) => digito + digito)
          .join('')
      : limpio

  if (largo.length !== 6) throw new Error(`«${color}» no es un color hexadecimal`)

  return [
    Number.parseInt(largo.slice(0, 2), 16),
    Number.parseInt(largo.slice(2, 4), 16),
    Number.parseInt(largo.slice(4, 6), 16),
  ]
}
