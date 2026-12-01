/**
 * El dibujo de la imagen de código (HU-39).
 *
 * # Un solo sitio que dibuja
 *
 * La vista previa de la pantalla y el PNG que se guarda salen de **este mismo
 * lienzo**: se compone una vez, se enseña, y lo que se guarda es el mapa de bits
 * que ya está en pantalla. Es la misma decisión que el editor tomó para exportar
 * lo anotado (ver `export.rs`): con dos caminos —uno para ver y otro para
 * guardar— basta una diferencia de medio píxel para que el archivo no sea lo que
 * el usuario vio, y en una herramienta de capturas eso es grave.
 *
 * El lienzo se dimensiona a los píxeles reales de la imagen y se enseña reducido
 * con CSS. Así la vista previa cabe en la ventana sin que el PNG dependa del
 * tamaño de la ventana.
 *
 * # Por qué el texto se coloca por columnas
 *
 * La tipografía es monoespaciada y cada carácter avanza lo mismo, así que la `x`
 * de un trozo sale de cuántos caracteres lo preceden y no de medir el texto
 * anterior. Eso mantiene alineada la columna de los números con el código y
 * evita que el redondeo de veinte mediciones seguidas desplace el final de la
 * línea.
 */

import {
  ANCHO_MINIMO_PANEL,
  celdas,
  distribuye,
  envuelveLineas,
  TIPOGRAFIA,
  type Distribucion,
  type Fragmento,
} from './fragmento'
import { GLIFO_NERD } from '../icons/nerd.generated'
import { FAMILIA_NERD_MONO } from '../icons/nerd-familias'
import { LENGUAJES } from './lenguajes'
import { resalta, type Linea } from './resaltado'
import { BOTONES_MAC, TEMAS } from './temas'

/**
 * El título de la barra, con el logotipo del lenguaje delante si se puede pintar.
 *
 * El logotipo es un glifo de Nerd Fonts, y solo sale cuando la fuente
 * monoespaciada de glifos está cargada (ver `nerd-mono.ts`): pintarlo sin ella
 * dejaría un cuadrado en la barra de cada imagen. Dos espacios de separación,
 * que en una tipografía monoespaciada son una celda de aire.
 */
export function tituloConLogotipo(fragmento: Fragmento): string {
  if (fragmento.titulo === '') return ''
  if (typeof document === 'undefined' || !('fonts' in document)) return fragmento.titulo
  let hay = false
  try {
    hay = document.fonts.check(`12px '${FAMILIA_NERD_MONO}'`)
  } catch {
    hay = false
  }
  if (!hay) return fragmento.titulo
  return `${GLIFO_NERD[LENGUAJES[fragmento.lenguaje].icono]}  ${fragmento.titulo}`
}

/**
 * Lo que avanza un carácter con la tipografía y el cuerpo dados.
 *
 * Se miden diez y se divide: con uno solo, el redondeo de la medición se
 * multiplica después por todas las columnas de la línea más larga.
 */
export function avanceDe(contexto: CanvasRenderingContext2D, cuerpo: number): number {
  contexto.font = `${cuerpo}px ${TIPOGRAFIA}`
  return contexto.measureText('M'.repeat(10)).width / 10
}

/**
 * Compone el fragmento en el lienzo y devuelve su geometría.
 *
 * Deja el lienzo del tamaño exacto de la imagen: quien quiera enseñarlo más
 * pequeño lo hace con CSS.
 */
export function componeEn(lienzo: HTMLCanvasElement, fragmento: Fragmento, escala = 1): Distribucion {
  const contexto = lienzo.getContext('2d')
  if (contexto === null) throw new Error('el lienzo no dio contexto 2D')

  const avance = avanceDe(contexto, fragmento.cuerpo)
  const lineasOriginales = resalta(fragmento.codigo, fragmento.lenguaje)

  let lineas = lineasOriginales
  let numerosOriginales: number[] | undefined

  if (fragmento.ancho_maximo > 0) {
    const { cuerpo, margen, numeros } = fragmento
    const relleno = Math.round(cuerpo * 1.25)
    const digitos = String(Math.max(1, lineasOriginales.length)).length
    const canal = numeros ? Math.round(avance * (digitos + 2)) : 0
    const anchoEfectivo = Math.max(fragmento.ancho_maximo, ANCHO_MINIMO_PANEL + margen * 2)
    const anchoDelPanel = anchoEfectivo - margen * 2
    const maxColumnas = Math.max(10, Math.floor((anchoDelPanel - canal - relleno * 2) / avance))
    const envueltas = envuelveLineas(lineasOriginales, maxColumnas)
    lineas = envueltas.lineas
    numerosOriginales = envueltas.numerosOriginales
  }

  // Limitar la cantidad de líneas para evitar imágenes torre. La última línea
  // avisa de cuántas se quedaron fuera; va sin número (`0`).
  const MAX_LINEAS = 120
  if (lineas.length > MAX_LINEAS) {
    const omitidas = lineas.length - MAX_LINEAS + 1
    // Sin envoltura no hay numeración propia: se fabrica para que el aviso no
    // salga numerado como si fuera una línea más del original.
    const numeros = numerosOriginales ?? lineas.map((_, i) => i + 1)
    lineas = lineas.slice(0, MAX_LINEAS - 1)
    lineas.push([{ texto: `… (${omitidas} líneas más)`, clase: 'comentario' }])
    numerosOriginales = numeros.slice(0, MAX_LINEAS - 1)
    numerosOriginales.push(0)
  }

  const reparto = distribuye(fragmento, avance, lineas, numerosOriginales)

  lienzo.width = reparto.ancho * escala
  lienzo.height = reparto.alto * escala
  if (escala !== 1) contexto.scale(escala, escala)
  contexto.font = `${fragmento.cuerpo}px ${TIPOGRAFIA}`

  pinta(contexto, fragmento, lineas, reparto)
  return reparto
}

/** Pinta el fragmento ya analizado y repartido. */
export function pinta(
  contexto: CanvasRenderingContext2D,
  fragmento: Fragmento,
  lineas: Linea[],
  reparto: Distribucion,
): void {
  const tema = TEMAS[fragmento.tema]
  const { panel, radio, barra, relleno } = reparto

  contexto.textBaseline = 'top'
  contexto.textAlign = 'left'

  // --- El papel, con esquinas redondeadas para que al incrustar la imagen en
  // un PPTX o PDF las esquinas sean transparentes y no cuadradas.
  camino(contexto, 0, 0, reparto.ancho, reparto.alto, radio)
  contexto.fillStyle = tema.papel
  contexto.fill()

  // --- El panel, con su sombra si hay margen donde proyectarla.
  //
  // Sin margen la sombra se saldría de la imagen y solo se vería un borde
  // sucio en los cuatro lados, que es peor que no tener sombra.
  contexto.save()
  if (fragmento.sombra && fragmento.margen >= 8) {
    contexto.shadowColor = 'rgba(0, 0, 0, 0.35)'
    contexto.shadowBlur = Math.round(fragmento.margen * 0.6)
    contexto.shadowOffsetY = Math.round(fragmento.margen * 0.25)
  }
  camino(contexto, panel.x, panel.y, panel.ancho, panel.alto, radio)
  contexto.fillStyle = tema.panel
  contexto.fill()
  contexto.restore()


  // --- La barra del marco, recortada al panel para que respete sus esquinas.
  if (barra > 0) {
    contexto.save()
    camino(contexto, panel.x, panel.y, panel.ancho, panel.alto, radio)
    contexto.clip()

    contexto.fillStyle = tema.barra
    contexto.fillRect(panel.x, panel.y, panel.ancho, barra)
    contexto.restore()

    if (tema.filo !== null) {
      contexto.fillStyle = tema.filo
      contexto.fillRect(panel.x, panel.y + barra - 1, panel.ancho, 1)
    }

    if (fragmento.marco === 'mac') {
      const radioDelBoton = Math.max(3, Math.round(fragmento.cuerpo * 0.37))
      const paso = Math.round(radioDelBoton * 3.2)
      const centro = panel.y + Math.round(barra / 2)
      let x = panel.x + relleno + radioDelBoton

      for (const color of BOTONES_MAC) {
        contexto.beginPath()
        contexto.arc(x, centro, radioDelBoton, 0, Math.PI * 2)
        contexto.fillStyle = color
        contexto.fill()
        x += paso
      }
    }

    if (fragmento.titulo !== '') {
      contexto.save()
      contexto.textAlign = 'center'
      contexto.textBaseline = 'middle'
      contexto.font = `${Math.round(fragmento.cuerpo * 0.85)}px ${TIPOGRAFIA}`
      contexto.fillStyle = tema.tenue

      const titulo = tituloConLogotipo(fragmento)
      const botones =
        fragmento.marco === 'mac' ? Math.round(fragmento.cuerpo * 3.4) : relleno
      const anchoDisponible = panel.ancho - botones * 2
      const partes = parteTitulo(contexto, titulo, anchoDisponible)
      const altoPorLinea = Math.round(fragmento.cuerpo * 1.3)
      const altoTotal = partes.length * altoPorLinea
      const y0 =
        panel.y +
        Math.round((barra - altoTotal) / 2) +
        Math.round(altoPorLinea / 2)

      for (let i = 0; i < partes.length; i++) {
        contexto.fillText(
          partes[i]!,
          panel.x + panel.ancho / 2,
          y0 + i * altoPorLinea,
        )
      }

      contexto.restore()
    }
  }

  // --- El canto de la ventana, el último de todo lo que toca el borde.
  //
  // Después de la barra **a propósito**: la barra se pinta recortada al panel,
  // así que dibujada después le pasaba por encima al canto de arriba y las
  // esquinas superiores se quedaban sin curva visible. Se vio ampliando la
  // esquina; en el color de un píxel suelto no se nota, porque abajo sí
  // estaba.
  //
  // Va medio píxel adentro porque un trazo se dibuja **centrado** en su
  // camino: sobre el borde exacto, la mitad caería fuera del panel y saldría
  // un canto de dos píxeles desvaídos en vez de una línea.
  contexto.save()
  camino(
    contexto,
    panel.x + 0.5,
    panel.y + 0.5,
    panel.ancho - 1,
    panel.alto - 1,
    Math.max(0, radio - 0.5),
  )
  contexto.strokeStyle = tema.borde
  contexto.lineWidth = 1
  contexto.stroke()
  contexto.restore()

  pintaLineas(contexto, fragmento, lineas, reparto)
}

/**
 * Pinta las líneas de código y los números de línea.
 *
 * Factorizado de `pinta()` para que la vista HTTP pueda dibujar el código
 * de cada mitad sin el marco ni el fondo.
 */
export function pintaLineas(
  contexto: CanvasRenderingContext2D,
  fragmento: Fragmento,
  lineas: Linea[],
  reparto: Distribucion,
): void {
  const tema = TEMAS[fragmento.tema]
  const { panel, canal, interlineado, avance } = reparto

  contexto.font = `${fragmento.cuerpo}px ${TIPOGRAFIA}`
  contexto.textBaseline = 'top'
  contexto.textAlign = 'left'

  if (canal > 0) {
    contexto.save()
    contexto.textAlign = 'right'
    contexto.fillStyle = tema.tenue
    for (let indice = 0; indice < lineas.length; indice += 1) {
      const numOriginal = reparto.numerosOriginales[indice] ?? 0
      if (numOriginal > 0) {
        contexto.fillText(
          String(numOriginal),
          panel.x + canal - Math.round(avance),
          reparto.codigo.y + indice * interlineado,
        )
      }
    }
    contexto.restore()
  }

  for (const [indice, linea] of lineas.entries()) {
    let columna = 0
    const y = reparto.codigo.y + indice * interlineado

    for (const trozo of linea) {
      if (trozo.texto.trim() !== '') {
        contexto.fillStyle = tema.colores[trozo.clase]
        pintaTrozo(contexto, trozo.texto, reparto.codigo.x, columna, y, avance, fragmento.cuerpo)
      }
      columna += celdas(trozo.texto)
    }
  }
}

/** Parte el título en líneas que caben en el ancho dado, por palabras. */
export function parteTitulo(
  contexto: CanvasRenderingContext2D,
  texto: string,
  anchoMaximo: number,
): string[] {
  if (anchoMaximo <= 0 || contexto.measureText(texto).width <= anchoMaximo) return [texto]

  const palabras = texto.split(' ')
  const lineas: string[] = []
  let actual = ''

  for (const palabra of palabras) {
    const prueba = actual === '' ? palabra : `${actual} ${palabra}`
    if (contexto.measureText(prueba).width <= anchoMaximo) {
      actual = prueba
    } else {
      if (actual !== '') lineas.push(actual)
      if (contexto.measureText(palabra).width > anchoMaximo) {
        let fragmento = ''
        for (const c of palabra) {
          if (
            fragmento !== '' &&
            contexto.measureText(fragmento + c).width > anchoMaximo
          ) {
            lineas.push(fragmento)
            fragmento = c
          } else {
            fragmento += c
          }
        }
        actual = fragmento
      } else {
        actual = palabra
      }
    }
  }
  if (actual !== '') lineas.push(actual)
  return lineas.length > 0 ? lineas : ['']
}

/** `true` si el carácter es un glifo de Nerd Fonts: las áreas de uso privado. */
function esGlifo(codigo: number): boolean {
  return (codigo >= 0xe000 && codigo <= 0xf8ff) || (codigo >= 0xf0000 && codigo <= 0x10fffd)
}

/**
 * Pinta un trozo, celda a celda donde hace falta.
 *
 * Los glifos de Nerd Fonts no miden lo que una letra de Cascadia: la fuente de
 * respaldo tiene su propia anchura de celda, y pintarlos dentro de la misma
 * cadena empujaba lo que venía detrás fuera de su columna —el punto de
 * `lib.rs` quedaba tapado por la «r»—. Cada glifo se pinta por separado,
 * encajado y centrado en su celda; el texto normal sigue yendo en tiradas,
 * que es lo que mantiene el espaciado de la tipografía.
 */
function pintaTrozo(
  contexto: CanvasRenderingContext2D,
  texto: string,
  x0: number,
  columnaInicial: number,
  y: number,
  avance: number,
  cuerpo: number,
): void {
  let columna = columnaInicial
  let tirada = ''
  let inicioTirada = columna

  const vuelca = () => {
    if (tirada !== '') {
      contexto.fillText(tirada, x0 + inicioTirada * avance, y)
      tirada = ''
    }
  }

  for (const caracter of texto) {
    if (esGlifo(caracter.codePointAt(0) ?? 0)) {
      vuelca()
      pintaGlifo(contexto, caracter, x0 + columna * avance, y, avance, cuerpo)
      columna += 1
      inicioTirada = columna
    } else {
      if (tirada === '') inicioTirada = columna
      tirada += caracter
      columna += 1
    }
  }
  vuelca()
}

/** Un glifo solo, encogido si hace falta para que quepa en una celda, y centrado. */
function pintaGlifo(
  contexto: CanvasRenderingContext2D,
  glifo: string,
  x: number,
  y: number,
  avance: number,
  cuerpo: number,
): void {
  const fuente = contexto.font
  let ancho = contexto.measureText(glifo).width
  if (ancho > avance && ancho > 0) {
    contexto.font = `${Math.max(1, Math.floor(cuerpo * (avance / ancho)))}px ${TIPOGRAFIA}`
    ancho = contexto.measureText(glifo).width
  }
  contexto.fillText(glifo, x + Math.max(0, (avance - ancho) / 2), y)
  contexto.font = fuente
}

/**
 * Traza un rectángulo de esquinas redondeadas.
 *
 * Se traza a mano en vez de con `roundRect` porque el dibujo tiene que salir
 * igual en cualquier versión del WebView: `roundRect` es reciente, y una imagen
 * que unas veces sale con esquinas y otras no es peor que trazar cuatro arcos.
 */
export function camino(
  contexto: CanvasRenderingContext2D,
  x: number,
  y: number,
  ancho: number,
  alto: number,
  radio: number,
): void {
  const r = Math.max(0, Math.min(radio, ancho / 2, alto / 2))

  contexto.beginPath()
  contexto.moveTo(x + r, y)
  contexto.lineTo(x + ancho - r, y)
  contexto.arcTo(x + ancho, y, x + ancho, y + r, r)
  contexto.lineTo(x + ancho, y + alto - r)
  contexto.arcTo(x + ancho, y + alto, x + ancho - r, y + alto, r)
  contexto.lineTo(x + r, y + alto)
  contexto.arcTo(x, y + alto, x, y + alto - r, r)
  contexto.lineTo(x, y + r)
  contexto.arcTo(x, y, x + r, y, r)
  contexto.closePath()
}

/**
 * El lienzo como PNG, listo para mandarlo al backend.
 *
 * Igual que en el editor: lo que viaja son los bytes del PNG por el cuerpo de la
 * petición, no base64 ni un array de números.
 */
export async function aPng(lienzo: HTMLCanvasElement): Promise<Uint8Array> {
  const blob = await new Promise<Blob | null>((listo) => {
    lienzo.toBlob((resultado) => listo(resultado), 'image/png')
  })
  if (blob === null) throw new Error('el lienzo no devolvió ninguna imagen')

  return new Uint8Array(await blob.arrayBuffer())
}
