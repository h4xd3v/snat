import { mount } from 'svelte'

import App from './App.svelte'
import './app.css'
import './lib/icons/nerd.css'
import { iniciaPuente } from './lib/codigo/renderiza'

iniciaPuente()

const target = document.getElementById('app')
if (!target) {
  throw new Error('falta el nodo #app en index.html')
}

export default mount(App, { target })
