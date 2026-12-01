import { mount } from 'svelte'

import Overlay from './lib/Overlay.svelte'
import type { OverlayContext } from './lib/types'
import './overlay.css'
import './lib/icons/nerd.css'

/**
 * El backend inyecta el contexto antes de que cargue este script, para que el
 * overlay pueda pintarse en su primer fotograma sin un viaje por IPC.
 */
declare global {
  // eslint-disable-next-line no-var
  var __SNAT_OVERLAY__: OverlayContext | undefined
}

const context = globalThis.__SNAT_OVERLAY__
const target = document.getElementById('overlay')

if (!context) {
  throw new Error('el overlay se abrió sin contexto de selección')
}
if (!target) {
  throw new Error('falta el nodo #overlay en overlay.html')
}

export default mount(Overlay, { target, props: { context } })
