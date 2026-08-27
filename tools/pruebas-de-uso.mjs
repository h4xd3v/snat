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

// --- Ejecución ---

const app = await conecta(PUERTO)
let fallos = 0

for (const { nombre, criterio, cuerpo } of casos) {
  try {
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
