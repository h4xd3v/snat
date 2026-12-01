/**
 * La fuente completa de Nerd Fonts Symbols, monoespaciada, para las imágenes
 * de código (HU-39).
 *
 * # Por qué entera y aparte
 *
 * La interfaz usa un recorte de unos pocos KB (`nerd-ui.woff`). Las imágenes de
 * código no pueden: el texto lo pega el usuario, y una salida de terminal trae
 * los glifos que traiga —el prompt de starship, las flechas de Powerline, los
 * iconos de zellij o de un `ls` con iconos—. Sin la fuente, cada uno sale como
 * un cuadrado y la imagen no es lo que había en la terminal.
 *
 * Son 2,5 MB, así que se cargan **solo al entrar en la pantalla de código** y
 * una sola vez. Mientras llega, el lienzo se dibuja con la cascada de siempre;
 * en cuanto está, se vuelve a dibujar.
 *
 * La variante Mono y no la normal: en un lienzo que coloca el texto por
 * columnas, un glifo de dos celdas descolocaría todo lo que va detrás.
 */
import url from '../../../../assets/fonts/nerd/SymbolsNerdFontMono-Regular.ttf?url'

import { FAMILIA_NERD_MONO } from './nerd-familias'

export { FAMILIA_NERD_MONO }

let carga: Promise<boolean> | null = null

/**
 * Deja la fuente registrada en el documento. `true` si está lista.
 *
 * Se puede llamar las veces que haga falta: la carga ocurre una vez y las
 * demás llamadas esperan a la misma promesa. Un fallo —sin `FontFace`, el
 * archivo que no llega— devuelve `false` y no rompe nada: la imagen sale sin
 * los glifos, como salía antes.
 */
export function asegurarNerdMono(): Promise<boolean> {
  if (carga !== null) return carga

  carga = (async () => {
    if (typeof document === 'undefined' || typeof FontFace === 'undefined') return false
    try {
      const fuente = new FontFace(FAMILIA_NERD_MONO, `url(${url})`, { display: 'block' })
      await fuente.load()
      document.fonts.add(fuente)
      return true
    } catch (fallo) {
      console.warn('no se pudo cargar la fuente de glifos para el código', fallo)
      return false
    }
  })()

  return carga
}

/** `true` si la fuente ya está disponible para el lienzo, sin esperar a nada. */
export function nerdMonoLista(): boolean {
  if (typeof document === 'undefined' || !('fonts' in document)) return false
  try {
    return document.fonts.check(`12px '${FAMILIA_NERD_MONO}'`)
  } catch {
    return false
  }
}
