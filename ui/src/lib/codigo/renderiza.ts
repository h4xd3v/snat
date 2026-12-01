/**
 * Escucha peticiones de renderizado del puente MCP y las atiende.
 *
 * El puente manda un evento con lo que hay que renderizar —un fragmento de
 * código, o una vista HTTP con su petición y su respuesta—; este módulo crea
 * un lienzo oculto, dibuja la imagen y devuelve el PNG al backend. Así el
 * servidor MCP obtiene la misma imagen que vería el usuario en la pestaña
 * Código, sin duplicar el dibujo fuera del WebView.
 */

import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

import { asegurarNerdMono } from '../icons/nerd-mono'
import { events } from '../ipc'
import { aPng, componeEn } from './dibuja'
import { leeFragmento } from './fragmento'
import { componeHttpEn, leeVistaHttp } from './http'

/**
 * Avisa al backend de que el renderizado falló.
 *
 * Nunca lanza: si ni siquiera el aviso llega, no queda nada más que hacer y
 * el puente acabará por agotar su espera.
 */
async function avisaError(mensaje: string): Promise<void> {
  try {
    await invoke('puente_error', { error: mensaje })
  } catch {
    // Sin canal con el backend no hay a quién contárselo.
  }
}

/** `true` si la carga es una vista HTTP: trae petición y respuesta, no código. */
function esVistaHttp(carga: unknown): boolean {
  if (carga === null || typeof carga !== 'object') return false
  const campos = carga as Record<string, unknown>
  return typeof campos.peticion === 'string' && typeof campos.respuesta === 'string'
}

/**
 * Atiende una petición: valida lo que llega, lo dibuja y devuelve el PNG.
 *
 * @param carga el fragmento o la vista HTTP tal como llega en el evento, ya
 *   como objeto.
 */
async function atiende(carga: unknown): Promise<void> {
  try {
    // Los lectores esperan texto: son los tolerantes, que acotan y rellenan
    // los campos que falten, los mismos que usa la pestaña Código.
    const json = JSON.stringify(carga)
    const vista = esVistaHttp(carga) ? leeVistaHttp(json) : null
    const fragmento = vista === null ? leeFragmento(json) : null
    if (vista === null && fragmento === null) {
      await avisaError('fragmento de código inválido')
      return
    }

    // La fuente de glifos se carga a demanda; sin esperarla, el icono del
    // título saldría en blanco si nadie abrió antes la pestaña Código.
    await asegurarNerdMono()

    // Lienzo suelto, fuera del DOM: Canvas 2D no necesita estar en el documento.
    const lienzo = document.createElement('canvas')
    const escala = typeof window !== 'undefined' ? Math.max(2, window.devicePixelRatio || 2) : 2
    if (vista !== null) componeHttpEn(lienzo, vista, escala)
    else if (fragmento !== null) componeEn(lienzo, fragmento, escala)
    const png = await aPng(lienzo)

    // Los bytes van como cuerpo crudo, igual que en `saveCodeImage`.
    await invoke('puente_respuesta', png)
  } catch (error) {
    await avisaError(error instanceof Error ? error.message : String(error))
  }
}

/**
 * Empieza a escuchar las peticiones del puente.
 *
 * Se llama una sola vez al arrancar, antes de montar la interfaz, para que la
 * primera petición encuentre ya el oyente aunque el usuario no haya abierto
 * la pestaña Código.
 */
export function iniciaPuente(): void {
  void listen<unknown>(events.renderCode, (evento) => atiende(evento.payload)).catch(
    (error: unknown) => {
      console.error('no se pudo escuchar al puente de renderizado', error)
    },
  )
}
