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
  distribuye,
  TIPOGRAFIA,
  type Distribucion,
  type Fragmento,
} from './fragmento'
import { resalta, type Linea } from './resaltado'
import { BOTONES_MAC, TEMAS } from './temas'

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
export function componeEn(lienzo: HTMLCanvasElement, fragmento: Fragmento): Distribucion {
  const contexto = lienzo.getContext('2d')
  if (contexto === null) throw new Error('el lienzo no dio contexto 2D')

  const lineas = resalta(fragmento.codigo, fragmento.lenguaje)
  const reparto = distribuye(fragmento, avanceDe(contexto, fragmento.cuerpo), lineas)

  lienzo.width = reparto.ancho
  lienzo.height = reparto.alto
  // Cambiar el tamaño del lienzo reinicia el contexto, tipografía incluida.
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
  const { panel, radio, barra, relleno, interlineado, avance } = reparto

  contexto.textBaseline = 'top'
  contexto.textAlign = 'left'

  // --- El papel.
  contexto.fillStyle = tema.papel
  contexto.fillRect(0, 0, reparto.ancho, reparto.alto)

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
      contexto.fillText(
        fragmento.titulo,
        panel.x + panel.ancho / 2,
        panel.y + Math.round(barra / 2),
      )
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

  // --- Los números de línea, alineados a la derecha de su columna.
  contexto.font = `${fragmento.cuerpo}px ${TIPOGRAFIA}`
  if (reparto.canal > 0) {
    contexto.save()
    contexto.textAlign = 'right'
    contexto.fillStyle = tema.tenue
    for (let indice = 0; indice < lineas.length; indice += 1) {
      contexto.fillText(
        String(indice + 1),
        panel.x + reparto.canal - Math.round(avance),
        reparto.codigo.y + indice * interlineado,
      )
    }
    contexto.restore()
  }

  // --- El código, trozo a trozo.
  for (const [indice, linea] of lineas.entries()) {
    let columna = 0
    const y = reparto.codigo.y + indice * interlineado

    for (const trozo of linea) {
      // Un trozo de solo espacios no pinta nada, pero sí ocupa columnas.
      if (trozo.texto.trim() !== '') {
        contexto.fillStyle = tema.colores[trozo.clase]
        contexto.fillText(trozo.texto, reparto.codigo.x + columna * avance, y)
      }
      columna += trozo.texto.length
    }
  }
}

/**
 * Traza un rectángulo de esquinas redondeadas.
 *
 * Se traza a mano en vez de con `roundRect` porque el dibujo tiene que salir
 * igual en cualquier versión del WebView: `roundRect` es reciente, y una imagen
 * que unas veces sale con esquinas y otras no es peor que trazar cuatro arcos.
 */
function camino(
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
