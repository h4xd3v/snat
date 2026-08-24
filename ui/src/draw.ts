import { mount } from 'svelte'

import DrawCanvas from './lib/draw/DrawCanvas.svelte'
import DrawTools from './lib/draw/DrawTools.svelte'
import './draw.css'

/**
 * Lápiz de pantalla (HU-13).
 *
 * Una sola página sirve a las dos ventanas: la del trazo y la de los mandos. El
 * backend dice cuál es cada una antes de que cargue este script, igual que hace
 * con el overlay de selección.
 */
interface DrawContext {
  role: 'canvas' | 'tools'
  desktop: { x: number; y: number; width: number; height: number }
}

declare global {
  // eslint-disable-next-line no-var
  var __SNAT_DRAW__: DrawContext | undefined
}

const context = globalThis.__SNAT_DRAW__
const target = document.getElementById('draw')

if (!context) {
  throw new Error('el lápiz se abrió sin contexto')
}
if (!target) {
  throw new Error('falta el nodo #draw en draw.html')
}

document.body.dataset.role = context.role

export default context.role === 'tools'
  ? mount(DrawTools, { target })
  : mount(DrawCanvas, { target, props: { desktop: context.desktop } })
