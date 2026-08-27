// Pruebas de uso: conducen Snat como lo haría una persona.
//
//   node tools/pruebas-de-uso.mjs [puerto]
//
// Snat tiene que estar corriendo con el puerto de depuración abierto:
//
//   WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223 npm run tauri dev
//
// # Por qué hace falta esto
//
// Había 847 pruebas en verde y cinco defectos que se veían al primer uso: la
// galería sin miniaturas, sin forma de anotar una captura guardada, la ventana
// desapareciendo tras recortar una región, un botón que decía «Unknown Monitor
// 65537» y guardar una edición fallando siempre.
//
// Ninguna prueba los vio, y no por descuido: **todas paraban en el límite del
// módulo**. Comprobaban que `export::validate` acepta un PNG, no que la imagen
// llegue al backend; que `MonitorInfo` tiene un campo `name`, no que ese nombre
// se pueda leer; que el catálogo de destinos tiene una entrada, no que el botón
// aparezca.
//
// Cuatro de los cinco vivían justo en las costuras que ningún módulo posee: la
// política de seguridad del WebView, el ámbito del protocolo `asset:`, quién
// vuelve a mostrar una ventana escondida. Sitios donde no hay una función que
// probar, solo una aplicación que usar.
//
// Estas pruebas usan la aplicación. Son pocas y lentas comparadas con las otras,
// y cubren lo que las otras no pueden.

const PUERTO = Number(process.argv[2] ?? 9223)

// --- Conexión con la ventana ---

async function conecta(puerto) {
  const objetivos = await (await fetch(`http://127.0.0.1:${puerto}/json/list`)).json()
  const pagina = objetivos.find(
    (t) => t.type === 'page' && (t.url.includes('localhost:1420') || t.url.includes('tauri.localhost')),
  )
  if (!pagina) {
    throw new Error(
      `sin ventana de Snat en el puerto ${puerto}; objetivos: ${objetivos.map((t) => t.url).join(', ')}`,
    )
  }

  const ws = new WebSocket(pagina.webSocketDebuggerUrl)
  const pendientes = new Map()
  let siguiente = 1

  ws.addEventListener('message', (evento) => {
    const mensaje = JSON.parse(evento.data)
    const resolver = pendientes.get(mensaje.id)
    if (resolver) {
      pendientes.delete(mensaje.id)
      resolver(mensaje)
    }
  })
  await new Promise((resolve) => ws.addEventListener('open', resolve))

  return {
    /** Manda un evento de raton a la ventana. */
    async raton(tipo, params) {
      const id = siguiente++
      ws.send(JSON.stringify({ id, method: 'Input.dispatchMouseEvent', params: { type: tipo, ...params } }))
      await new Promise((resolve) => pendientes.set(id, resolve))
    },

    /** Manda una tecla a la ventana. */
    async tecla(params) {
      for (const tipo of ['keyDown', 'keyUp']) {
        const id = siguiente++
        ws.send(JSON.stringify({ id, method: 'Input.dispatchKeyEvent', params: { type: tipo, ...params } }))
        await new Promise((resolve) => pendientes.set(id, resolve))
      }
    },

    async evalua(expresion) {
      const id = siguiente++
      ws.send(
        JSON.stringify({
          id,
          method: 'Runtime.evaluate',
          params: { expression: expresion, returnByValue: true, awaitPromise: true },
        }),
      )
      const respuesta = await new Promise((resolve) => pendientes.set(id, resolve))
      const fallo = respuesta?.result?.exceptionDetails
      if (fallo) {
        throw new Error(fallo.exception?.description ?? JSON.stringify(fallo))
      }
      return respuesta?.result?.result?.value
    },
    cierra: () => ws.close(),
  }
}

// --- Arnés ---

const casos = []
const prueba = (nombre, criterio, cuerpo) => casos.push({ nombre, criterio, cuerpo })

/** Espera a que algo sea cierto en la página, o se rinde. */
const espera = (expresion, segundos = 15) => `(async () => {
  for (let i = 0; i < ${segundos * 4}; i++) {
    try { if (${expresion}) return true } catch {}
    await new Promise((r) => setTimeout(r, 250))
  }
  return false
})()`

/** Pulsa el primer botón cuyo texto empiece por el dado. */
const pulsa = (texto) => `(() => {
  const b = [...document.querySelectorAll('button')].find((x) => x.textContent.trim().startsWith(${JSON.stringify(texto)}))
  if (b) { b.click(); return true }
  return false
})()`

const ve = (pestana) => `(() => {
  const b = [...document.querySelectorAll('button')].find((x) => x.textContent.trim() === ${JSON.stringify(pestana)})
  if (b) { b.click(); return true }
  return false
})()`

/** Arrastra el raton por la pagina, paso a paso. */
async function arrastra(app, desde, hasta) {
  const comun = { button: 'left', clickCount: 1 }
  await app.raton('mouseMoved', { ...desde, ...comun, buttons: 0 })
  await app.raton('mousePressed', { ...desde, ...comun, buttons: 1 })
  for (let i = 1; i <= 6; i++) {
    await app.raton('mouseMoved', {
      x: Math.round(desde.x + ((hasta.x - desde.x) * i) / 6),
      y: Math.round(desde.y + ((hasta.y - desde.y) * i) / 6),
      ...comun,
      buttons: 1,
    })
  }
  await app.raton('mouseReleased', { ...hasta, ...comun, buttons: 0 })
  await app.evalua(espera('true', 1))
}

/** Deja el editor abierto sobre una captura recien hecha. */
async function abreElEditor(app) {
  if (!(await app.evalua(ve('Capturar')))) throw new Error('no hay pestana Capturar')
  await app.evalua(pulsa('Capturar '))
  if (!(await app.evalua(espera("document.querySelector('.preview img') !== null", 20))))
    throw new Error('la captura no llego a hacerse')

  if (!(await app.evalua(pulsa('Anotar')))) throw new Error('no hay boton Anotar')
  if (!(await app.evalua(espera("document.querySelector('.konvajs-content') !== null", 20))))
    throw new Error('el editor no llego a abrirse')

  return JSON.parse(
    await app.evalua(`(() => {
      const r = document.querySelector('.konvajs-content').getBoundingClientRect()
      return JSON.stringify({ x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) })
    })()`),
  )
}

/** Elige una herramienta de la barra por su etiqueta. */
const elige = (etiqueta) => `(() => {
  const b = [...document.querySelectorAll('button[aria-pressed]')]
    .find((x) => ((x.getAttribute('aria-label') ?? x.textContent).trim()) === ${JSON.stringify(etiqueta)})
  if (!b) return false
  b.click()
  return true
})()`

/**
 * Deja la aplicación en su pantalla inicial.
 *
 * Sin esto, una prueba que termine dentro del editor deja a la siguiente sin las
 * pestañas a la vista, y el fallo que sale —«no hay pestaña Capturar»— no habla
 * de lo que se estaba comprobando. Cada caso empieza desde el mismo sitio.
 */
async function alInicio(app) {
  // El editor tapa la aplicación entera; se cierra si está abierto.
  await app.evalua(`(() => {
    const cerrar = [...document.querySelectorAll('button')]
      .find((b) => (b.getAttribute('aria-label') ?? b.textContent).trim().startsWith('Cerrar'))
    if (document.querySelector('.konvajs-content') && cerrar) cerrar.click()
    return true
  })()`)
  await app.evalua(espera("document.querySelector('.konvajs-content') === null", 5))
}

// --- Los casos ---

prueba(
  'la galería enseña las miniaturas',
  'HU-25: la biblioteca muestra las capturas',
  async (app) => {
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li').length > 0"))))
      throw new Error('la biblioteca salió vacía; haz alguna captura antes')

    // Que haya un <img> no basta: una miniatura bloqueada por el ámbito del
    // protocolo `asset:` también es un <img>. Lo que se comprueba es que el
    // navegador haya llegado a decodificarla.
    const cargadas = await app.evalua(`(async () => {
      const imgs = [...document.querySelectorAll('.grid img')]
      await new Promise((r) => setTimeout(r, 2500))
      return JSON.stringify({
        total: imgs.length,
        conPixeles: imgs.filter((i) => i.naturalWidth > 0).length,
      })
    })()`)
    const { total, conPixeles } = JSON.parse(cargadas)

    if (total === 0) throw new Error('ninguna tarjeta tiene miniatura')
    if (conPixeles === 0) {
      throw new Error(`las ${total} miniaturas están en el DOM pero ninguna se ha cargado`)
    }
  },
)

prueba(
  'se puede anotar una captura de la biblioteca',
  'HU-15: las anotaciones se aplican sobre una captura',
  async (app) => {
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    await app.evalua(espera("document.querySelectorAll('.grid > li').length > 0"))

    // Abrir el detalle de la primera captura.
    await app.evalua("document.querySelector('.grid button.shot').click()")
    if (!(await app.evalua(espera("document.querySelector('.detail') !== null"))))
      throw new Error('no se abrió el panel de detalle')

    const acciones = await app.evalua(
      "JSON.stringify([...document.querySelectorAll('.detail .actions button')].map((b) => b.textContent.trim()))",
    )
    if (!JSON.parse(acciones).some((t) => t.startsWith('Anotar'))) {
      throw new Error(`no hay forma de anotar; solo hay: ${acciones}`)
    }
  },
)

prueba(
  'el botón de capturar dice qué pantalla es',
  'HU-01: se captura el monitor elegido',
  async (app) => {
    if (!(await app.evalua(ve('Capturar')))) throw new Error('no hay pestaña Capturar')
    await app.evalua(espera("document.body.textContent.includes('Capturar')"))

    const etiqueta = await app.evalua(`(() => {
      const b = [...document.querySelectorAll('button')].find((x) => x.textContent.trim().startsWith('Capturar '))
      return b ? b.textContent.trim() : null
    })()`)

    if (etiqueta === null) throw new Error('no se encontró el botón de capturar')
    if (/unknown/i.test(etiqueta)) {
      throw new Error(`el botón dice «${etiqueta}»; eso no le dice nada a nadie`)
    }
  },
)

prueba(
  'tras recortar una región la ventana sigue ahí',
  'HU-02: la región capturada se entrega y Snat sigue usable',
  async (app) => {
    if (!(await app.evalua(ve('Capturar')))) throw new Error('no hay pestaña Capturar')
    if (!(await app.evalua(pulsa('Región')))) throw new Error('no hay botón de región')

    // El overlay es otra ventana; se le pide la captura por el mismo camino que
    // usa su interfaz, porque arrastrar por el protocolo de depuración no llega
    // a una ventana que no tiene el foco.
    await new Promise((r) => setTimeout(r, 1500))
    const recorte = await app.evalua(`(async () => {
      try {
        await window.__TAURI_INTERNALS__.invoke('finish_region_capture', {
          region: { x: 0, y: 0, width: 400, height: 300 },
        })
        return 'ok'
      } catch (e) { return String(e?.message ?? e).slice(0, 120) }
    })()`)
    if (recorte !== 'ok') throw new Error(`el recorte falló: ${recorte}`)

    // Lo que se comprobaba mal: Snat seguía vivo en la bandeja, pero su ventana
    // no volvía y desde fuera eso es indistinguible de que se haya cerrado.
    const visible = await app.evalua(`(async () => {
      const { getCurrentWindow } = window.__TAURI__?.window ?? {}
      if (!getCurrentWindow) return null
      return await getCurrentWindow().isVisible()
    })()`)

    if (visible === false) {
      throw new Error('la ventana principal se quedó escondida tras capturar')
    }
  },
)

prueba(
  'guardar una edición escribe un archivo',
  'HU-15: lo exportado es exactamente lo que se ve',
  async (app) => {
    // Se manda un PNG real por el mismo camino que usa el editor. Si el
    // transporte binario está roto —una CSP sin `ipc:`, por ejemplo— esto falla
    // aunque el editor pinte perfectamente.
    const resultado = await app.evalua(`(async () => {
      const png = Uint8Array.from(
        atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='),
        (c) => c.charCodeAt(0),
      )
      try {
        const r = await window.__TAURI_INTERNALS__.invoke('export_edited', png, {
          headers: { 'x-snat-save': '1', 'x-snat-clipboard': '0' },
        })
        return JSON.stringify({ ok: true, guardado: r.savedPath ?? null })
      } catch (e) {
        return JSON.stringify({ ok: false, error: String(e?.message ?? e).slice(0, 140) })
      }
    })()`)

    const { ok, guardado, error } = JSON.parse(resultado)
    if (!ok) throw new Error(error)
    if (!guardado) throw new Error('dijo que sí pero no escribió ningún archivo')
  },
)

prueba(
  'la última captura se ve',
  'HU-01: la captura hecha se muestra al usuario',
  async (app) => {
    if (!(await app.evalua(ve('Capturar')))) throw new Error('no hay pestaña Capturar')
    await app.evalua(pulsa('Capturar '))
    if (!(await app.evalua(espera("document.querySelector('.preview img') !== null", 20))))
      throw new Error('no apareció la vista previa')

    // Que la imagen cargue no basta: cargaba, y se dibujaba a cero de alto.
    const medida = JSON.parse(
      await app.evalua(`(() => {
        const img = document.querySelector('.preview img')
        const r = img.getBoundingClientRect()
        return JSON.stringify({ cargada: img.naturalWidth > 0, alto: Math.round(r.height), ancho: Math.round(r.width) })
      })()`),
    )

    if (!medida.cargada) throw new Error('la imagen no se ha cargado')
    if (medida.alto < 50 || medida.ancho < 50) {
      throw new Error(`la imagen ocupa ${medida.ancho}x${medida.alto} px: no se ve`)
    }
  },
)

prueba(
  'una figura dibujada se puede seleccionar y mover',
  'HU-15: cada anotación se puede seleccionar, mover y borrar',
  async (app) => {
    const caja = await abreElEditor(app)

    if (!(await app.evalua(elige('Rectángulo')))) throw new Error('no hay herramienta Rectángulo')
    await arrastra(
      app,
      { x: caja.x + Math.round(caja.w * 0.3), y: caja.y + Math.round(caja.h * 0.3) },
      { x: caja.x + Math.round(caja.w * 0.55), y: caja.y + Math.round(caja.h * 0.6) },
    )

    // La herramienta no debe saltar sola: dibujar tres seguidos es lo normal.
    const activa = await app.evalua(`(() => {
      const b = [...document.querySelectorAll('button[aria-pressed="true"]')]
        .map((x) => (x.getAttribute('aria-label') ?? '').trim())
        .filter((t) => t && !t.startsWith('Color') && !t.startsWith('Grosor'))
      return JSON.stringify(b)
    })()`)
    if (!JSON.parse(activa).includes('Rectángulo')) {
      throw new Error(`tras dibujar la herramienta pasó a ${activa}`)
    }

    // Ahora se selecciona a proposito.
    if (!(await app.evalua(elige('Seleccionar')))) throw new Error('no hay herramienta Seleccionar')
    const centro = {
      x: caja.x + Math.round(caja.w * 0.42),
      y: caja.y + Math.round(caja.h * 0.45),
      button: 'left',
      clickCount: 1,
    }
    await app.raton('mouseMoved', { ...centro, buttons: 0 })
    await app.raton('mousePressed', { ...centro, buttons: 1 })
    await app.raton('mouseReleased', { ...centro, buttons: 0 })
    await app.evalua(espera('true', 1))

    const seleccionados = await app.evalua(
      `window.Konva.stages[0].find('Transformer')[0].nodes().length`,
    )
    if (seleccionados !== 1) {
      throw new Error('pulsar la figura no la selecciona: el transformador tiene ' + seleccionados + ' nodos')
    }

    // Y moverla la mueve.
    const antes = await app.evalua(
      `JSON.stringify(window.Konva.stages[0].find('Transformer')[0].nodes()[0].position())`,
    )
    await arrastra(app, { x: centro.x, y: centro.y }, { x: centro.x + 90, y: centro.y + 50 })
    const despues = await app.evalua(
      `JSON.stringify(window.Konva.stages[0].find('Transformer')[0].nodes()[0].position())`,
    )

    if (antes === despues) throw new Error(`arrastrarla no la movió: sigue en ${antes}`)
  },
)

prueba(
  'se puede escribir una nota',
  'HU-15: texto sobre la captura',
  async (app) => {
    const caja = await abreElEditor(app)
    const antes = await app.evalua(
      `window.Konva.stages[0].getLayers()[0].getChildren().filter((n) => n.getClassName() === 'Text').length`,
    )

    if (!(await app.evalua(elige('Texto')))) throw new Error('no hay herramienta Texto')
    const punto = { x: caja.x + 200, y: caja.y + 120, button: 'left', clickCount: 1 }
    await app.raton('mouseMoved', { ...punto, buttons: 0 })
    await app.raton('mousePressed', { ...punto, buttons: 1 })
    await app.raton('mouseReleased', { ...punto, buttons: 0 })

    // El campo tiene que seguir ahi y con el foco: se cerraba solo por el mismo
    // clic que lo abría, y por eso no se podía escribir nada.
    if (!(await app.evalua(espera("document.querySelector('input.typing') !== null", 5))))
      throw new Error('no apareció el campo para escribir')

    await app.evalua(espera('true', 1))
    const conFoco = await app.evalua(
      `document.activeElement === document.querySelector('input.typing')`,
    )
    if (!conFoco) throw new Error('el campo apareció pero perdió el foco: no se puede escribir')

    for (const letra of 'Nota') {
      await app.tecla({ text: letra, key: letra })
    }
    await app.tecla({ key: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 })
    await app.evalua(espera('true', 2))

    const textos = JSON.parse(
      await app.evalua(`JSON.stringify(
        window.Konva.stages[0].getLayers()[0].getChildren()
          .filter((n) => n.getClassName() === 'Text').map((n) => n.text())
      )`),
    )
    if (textos.length <= antes) throw new Error('la nota no quedó en la imagen')
    if (!textos.includes('Nota')) throw new Error(`quedó algo que no es la nota: ${JSON.stringify(textos)}`)
  },
)

// --- Ejecución ---

const app = await conecta(PUERTO)
let fallos = 0

for (const { nombre, criterio, cuerpo } of casos) {
  try {
    await alInicio(app)
    await cuerpo(app)
    console.log(`  ok   ${nombre}`)
  } catch (fallo) {
    fallos += 1
    console.log(`  FALLA ${nombre}`)
    console.log(`        ${criterio}`)
    console.log(`        ${fallo.message}`)
  }
}

app.cierra()
console.log(`\n${casos.length} pruebas de uso · ${casos.length - fallos} pasan · ${fallos} fallan`)
process.exit(fallos === 0 ? 0 : 1)
