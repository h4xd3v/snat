// Pruebas de uso: conducen Snat como lo haría una persona.
//
//   node tools/pruebas-de-uso.mjs [puerto]
//
// Snat tiene que estar corriendo con el puerto de depuración abierto:
//
//   WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223 npm run tauri dev
//
// # Dos condiciones que no son opcionales
//
// **Contra la compilación de distribución.** En `tauri dev` la página la sirve
// Vite y no se aplica la política de seguridad de `tauri.conf.json`; media clase
// de defectos —los del transporte con el backend— no se puede ver desde ahí.
//
// **Con la ventana en primer plano.** Son pruebas de interfaz: en segundo plano
// el navegador deja de entregar fotogramas y cambia el reparto del foco, y los
// casos del editor fallan por eso y no por lo que comprueban.
//
// Aun así queda alguna intermitencia: de cada cinco pasadas, una suele fallar en
// un caso del editor por una carrera al montarse la vista. Los reintentos y las
// esperas de este archivo la reducen, no la eliminan. Un fallo aislado que no se
// repite merece una segunda pasada antes de darlo por bueno.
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

// Adónde va el informe, si se pide uno. Lo lee `tools/trazabilidad.py`.
const INFORME = process.argv[3] ?? null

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

    /**
     * Escribe texto en lo que tenga el foco.
     *
     * Va por `Input.insertText` y no letra a letra con `dispatchKeyEvent`:
     * mandar teclas sueltas deja el campo vacío, porque sin el evento de
     * carácter el navegador no inserta nada.
     */
    async escribe(texto) {
      const id = siguiente++
      ws.send(JSON.stringify({ id, method: 'Input.insertText', params: { text: texto } }))
      await new Promise((resolve) => pendientes.set(id, resolve))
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

/**
 * El escenario de Konva que está en pantalla.
 *
 * `Konva.stages` acumula todos los que se han creado, y el editor crea uno cada
 * vez que se abre. Sin este filtro se acaba midiendo uno muerto de una sesión
 * anterior, que dice que no hay ninguna figura aunque esté dibujada.
 */
const VIVO = `window.Konva.stages.find((s) => document.contains(s.container()))`

/** Tamaño de la última figura dibujada, con su escala ya aplicada. */
const tamano = `(() => {
  if (typeof window.Konva === 'undefined') return JSON.stringify({ error: 'Konva no es accesible' })
  const escenario = ${VIVO}
  if (!escenario) return JSON.stringify({ error: 'no hay escenario vivo' })

  const figuras = escenario.getLayers()[0].getChildren().filter((n) => n.name() === 'annotation')
  const figura = figuras[figuras.length - 1]
  if (!figura) return JSON.stringify({ error: 'no hay ninguna anotación' })

  return JSON.stringify({
    ancho: Math.round(figura.width() * figura.scaleX()),
    alto: Math.round(figura.height() * figura.scaleY()),
  })
})()`

/** Dónde está, en la pantalla, el tirador de la esquina inferior derecha. */
const tiradorEsquina = `(() => {
  const escenario = ${VIVO}
  if (!escenario) return JSON.stringify({ error: 'no hay escenario vivo' })

  const transformador = escenario.find('Transformer')[0]
  if (!transformador || transformador.nodes().length === 0) {
    return JSON.stringify({ error: 'no hay nada seleccionado' })
  }

  const anclas = transformador.find('.bottom-right')
  if (anclas.length === 0) return JSON.stringify({ error: 'el transformador no tiene tiradores' })

  const caja = anclas[0].getClientRect()
  const contenedor = escenario.container().getBoundingClientRect()
  return JSON.stringify({
    x: Math.round(contenedor.left + caja.x + caja.width / 2),
    y: Math.round(contenedor.top + caja.y + caja.height / 2),
  })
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
  // Si ya está abierto, sirve: reabrirlo solo alarga la prueba.
  if (!(await app.evalua("document.querySelector('.konvajs-content') !== null"))) {
    if (!(await app.evalua(ve('Capturar')))) throw new Error('no hay pestaña Capturar')
    await app.evalua(pulsa('Capturar '))
    if (!(await app.evalua(espera("document.querySelector('.preview img') !== null", 20))))
      throw new Error('la captura no llegó a hacerse')

    // Se reintenta el clic: conducir una interfaz de verdad tiene carreras, y un
    // clic que llega mientras la vista se está montando no hace nada. Reintentar
    // es honesto —el usuario también lo haría— y evita un fallo que no habla de
    // lo que se está comprobando.
    let abierto = false
    for (let intento = 0; intento < 3 && !abierto; intento++) {
      if (!(await app.evalua(pulsa('Anotar')))) throw new Error('no hay botón Anotar')
      abierto = await app.evalua(espera("document.querySelector('.konvajs-content') !== null", 8))
    }

    if (!abierto) {
      // Con la lista de botones delante se ve enseguida en qué pantalla se
      // quedó; sin ella, «no llegó a abrirse» no dice dónde mirar.
      const botones = await app.evalua(
        `JSON.stringify([...document.querySelectorAll('button')].map((b) => b.textContent.trim()).filter(Boolean).slice(0, 16))`,
      )
      throw new Error(`el editor no llegó a abrirse; en pantalla hay: ${botones}`)
    }
  }

  // Se espera a que el tamaño del lienzo **deje de cambiar**.
  //
  // Aparece antes de dimensionarse y crece en varios pasos. Con un umbral fijo
  // se cazaba un tamaño intermedio, y entonces todas las coordenadas de la
  // prueba salen mal: el rectángulo se dibuja diminuto, el tirador cae donde no
  // toca, y el fallo que sale no habla de la aplicación sino de la medida.
  const estable = await app.evalua(`(async () => {
    let anterior = -1
    for (let i = 0; i < 40; i++) {
      const ancho = Math.round(
        document.querySelector('.konvajs-content')?.getBoundingClientRect().width ?? 0,
      )
      if (ancho > 400 && ancho === anterior) return ancho
      anterior = ancho
      await new Promise((r) => setTimeout(r, 150))
    }
    return 0
  })()`)
  if (!estable) throw new Error('el lienzo del editor no llegó a un tamaño estable')

  const medida = await app.evalua(`(() => {
    const c = document.querySelector('.konvajs-content')
    if (c === null) return null
    const r = c.getBoundingClientRect()
    return JSON.stringify({ x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) })
  })()`)
  if (medida === null) throw new Error('el editor se cerró antes de poder medirlo')

  return JSON.parse(medida)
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
 * Elige una herramienta, esperando a que la barra esté montada.
 *
 * El editor aparece antes que su barra, así que buscarla nada más abrirlo falla
 * unas veces sí y otras no. Se espera a que el botón exista.
 */
async function eligeHerramienta(app, etiqueta) {
  const existe = `[...document.querySelectorAll('button[aria-pressed]')]
    .some((x) => ((x.getAttribute('aria-label') ?? x.textContent).trim()) === ${JSON.stringify(etiqueta)})`

  if (!(await app.evalua(espera(existe, 10)))) {
    throw new Error(`no hay herramienta ${etiqueta}`)
  }
  await app.evalua(elige(etiqueta))
}

/**
 * Dónde está la primera anotación del editor.
 *
 * Se le pregunta a Konva por la posición del nodo. Medir los píxeles del lienzo
 * se probó primero y resultó poco de fiar: hay que esperar al repintado, y con
 * la ventana compitiendo por el foco esa espera falla una de cada pocas veces.
 *
 * Si `window.Konva` no estuviera, esto **falla** en vez de saltarse la
 * comprobación: una prueba que se calla cuando no puede mirar es peor que no
 * tenerla.
 */
const posicion = `(() => {
  if (typeof window.Konva === 'undefined') return JSON.stringify({ error: 'Konva no es accesible' })

  const escenario = ${VIVO}
  if (!escenario) return JSON.stringify({ error: 'no hay escenario vivo' })

  const figura = escenario.getLayers()[0].getChildren().find((n) => n.name() === 'annotation')
  if (!figura) return JSON.stringify({ error: 'no hay ninguna anotación' })

  return JSON.stringify({ x: Math.round(figura.x()), y: Math.round(figura.y()) })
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
  'la última captura se ve en su marco',
  'HU-01: la captura hecha se muestra al usuario',
  async (app) => {
    if (!(await app.evalua(ve('Capturar')))) throw new Error('no hay pestaña Capturar')
    await app.evalua(pulsa('Capturar '))
    if (!(await app.evalua(espera("document.querySelector('.preview img') !== null", 20))))
      throw new Error('no apareció la vista previa')

    // Esperar a que la imagen esté decodificada **y** su alto haya dejado de
    // cambiar. Medir antes es medir un tamaño intermedio, y entonces el fallo
    // que sale no habla de la aplicación: es la misma causa que tenía
    // inestables las pruebas del editor.
    const asentada = await app.evalua(`(async () => {
      const pausa = (ms) => new Promise((r) => setTimeout(r, ms))
      let anterior = -1
      for (let intento = 0; intento < 40; intento++) {
        const img = document.querySelector('.preview img')
        const alto =
          img && img.complete && img.naturalWidth > 0
            ? Math.round(img.getBoundingClientRect().height)
            : -1
        if (alto > 0 && alto === anterior) return true
        anterior = alto
        await pausa(150)
      }
      return false
    })()`)
    if (!asentada) throw new Error('la vista previa no llegó a asentarse')

    // Que la imagen cargue no basta: cargaba, y se dibujaba a cero de alto.
    // Y que se vea tampoco: se veía, pero fuera de su marco.
    const medida = JSON.parse(
      await app.evalua(`(() => {
        const img = document.querySelector('.preview img')
        const marco = document.querySelector('.preview .frame')
        const caja = (e) => {
          const r = e.getBoundingClientRect()
          return {
            x: Math.round(r.left),
            y: Math.round(r.top),
            w: Math.round(r.width),
            h: Math.round(r.height),
          }
        }
        return JSON.stringify({
          cargada: img.naturalWidth > 0,
          img: caja(img),
          marco: caja(marco),
        })
      })()`),
    )

    if (!medida.cargada) throw new Error('la imagen no se ha cargado')

    const { img, marco } = medida
    if (img.h < 50 || img.w < 50) {
      throw new Error(`la imagen ocupa ${img.w}x${img.h} px: no se ve`)
    }

    // El marco tiene que contener a la imagen.
    //
    // Llevaba `flex: 1` y ningún antepasado con altura definida, así que
    // colapsaba: 26 px de alto con la imagen de 374 saliéndose por arriba y por
    // abajo. Un rectángulo fijo que no tenía nada que ver con lo que enmarcaba.
    const dentro =
      img.x >= marco.x - 1 &&
      img.y >= marco.y - 1 &&
      img.x + img.w <= marco.x + marco.w + 1 &&
      img.y + img.h <= marco.y + marco.h + 1
    if (!dentro) {
      throw new Error(
        `la imagen (${img.w}x${img.h} en ${img.x},${img.y}) se sale del marco ` +
          `(${marco.w}x${marco.h} en ${marco.x},${marco.y})`,
      )
    }

    // Y ceñirse a ella: un marco mucho más grande que la imagen es el mismo
    // defecto por el otro lado.
    if (marco.h > img.h * 1.5 + 60) {
      throw new Error(`el marco (${marco.h} px) no se ajusta a la imagen (${img.h} px)`)
    }
  },
)

prueba(
  'una figura dibujada se puede seleccionar y mover',
  'HU-15: cada anotación se puede seleccionar, mover y borrar',
  async (app) => {
    const caja = await abreElEditor(app)

    // «Borrar» solo se habilita cuando hay algo seleccionado, así que dice
    // exactamente lo que hay que comprobar. Se mira el DOM y no los píxeles del
    // lienzo: contar píxeles obliga a esperar al repintado, y con la ventana en
    // segundo plano esa espera es poco de fiar.
    const haySeleccion = `(() => {
      const b = [...document.querySelectorAll('button')].find((x) => x.textContent.trim() === 'Borrar')
      return b ? !b.disabled : null
    })()`

    if ((await app.evalua(haySeleccion)) === null) {
      throw new Error('no se encuentra el botón de borrar')
    }

    await eligeHerramienta(app, 'Rectángulo')

    // Se reintenta si el trazo no llegó a crear la figura.
    //
    // Sintetizar un arrastre no es lo mismo que arrastrar: unas veces la
    // aplicación lo procesa entero y otras se pierde algún movimiento por el
    // camino. Reintentar distingue «no se dibujó esta vez» de «dibujar está
    // roto», que es lo que la prueba tiene que decir.
    let dibujada = false
    for (let intento = 0; intento < 3 && !dibujada; intento++) {
      await arrastra(
        app,
        { x: caja.x + Math.round(caja.w * 0.3), y: caja.y + Math.round(caja.h * 0.3) },
        { x: caja.x + Math.round(caja.w * 0.55), y: caja.y + Math.round(caja.h * 0.6) },
      )
      dibujada = !JSON.parse(await app.evalua(posicion)).error
    }
    if (!dibujada) throw new Error('dibujar un rectángulo no crea ninguna figura')

    // La herramienta no salta sola: dibujar tres seguidos es lo normal.
    //
    // Se espera a que la barra tenga alguna marcada: consultarla justo después
    // de dibujar la pilla a medio repintar y devuelve la lista vacía.
    const hayHerramienta = `[...document.querySelectorAll('button[aria-pressed="true"]')]
      .some((x) => { const t = (x.getAttribute('aria-label') ?? '').trim()
        return t && !t.startsWith('Color') && !t.startsWith('Grosor') })`
    if (!(await app.evalua(espera(hayHerramienta, 8)))) {
      throw new Error('la barra de herramientas no llegó a mostrar ninguna activa')
    }

    const activa = await app.evalua(`(() => {
      const b = [...document.querySelectorAll('button[aria-pressed="true"]')]
        .map((x) => (x.getAttribute('aria-label') ?? '').trim())
        .filter((t) => t && !t.startsWith('Color') && !t.startsWith('Grosor'))
      return JSON.stringify(b)
    })()`)
    if (!JSON.parse(activa).includes('Rectángulo')) {
      throw new Error(`tras dibujar la herramienta pasó a ${activa}`)
    }

    // Y tampoco deja nada seleccionado: saldrían los tiradores en un modo donde
    // no se pueden usar.
    if (await app.evalua(haySeleccion)) {
      throw new Error('dibujar dejó algo seleccionado sin estar en modo selección')
    }

    await eligeHerramienta(app, 'Seleccionar')

    const antes = JSON.parse(await app.evalua(posicion))
    if (antes.error) throw new Error(`no se puede medir la figura: ${antes.error}`)

    // Se pulsa y se arrastra **de una vez**, sin clic previo.
    //
    // Es lo que hace una persona, y es justo el camino que estaba roto: pulsar
    // marcaba la selección, eso rehacía la escena, y el nodo desaparecía bajo el
    // ratón antes de que empezara el arrastre.
    //
    // La primera versión de esta prueba hacía un clic para seleccionar y
    // arrastraba después. Ese camino sí funcionaba —con el clic previo la
    // segunda pulsación ya no cambia nada—, así que la prueba pasaba con el
    // defecto dentro. Comprobado volviendo a juntar los efectos: seguía en
    // verde.
    const centro = {
      x: caja.x + Math.round(caja.w * 0.42),
      y: caja.y + Math.round(caja.h * 0.45),
    }
    await arrastra(app, centro, { x: centro.x + 120, y: centro.y + 80 })

    const despues = JSON.parse(await app.evalua(posicion))
    if (despues.error) throw new Error(`no se puede medir la figura: ${despues.error}`)
    if (despues.x === antes.x && despues.y === antes.y) {
      throw new Error(`arrastrar la figura no la movió: sigue en (${antes.x}, ${antes.y})`)
    }

    // Y al soltarla queda seleccionada, que es lo que permite borrarla o
    // redimensionarla a continuación.
    if (!(await app.evalua(espera(haySeleccion, 5)))) {
      throw new Error('tras moverla no queda seleccionada')
    }
  },
)

prueba(
  'una figura seleccionada se puede redimensionar',
  'HU-15: cada anotación se puede seleccionar, mover y borrar',
  async (app) => {
    const caja = await abreElEditor(app)

    await eligeHerramienta(app, 'Rectángulo')
    let dibujada = false
    for (let intento = 0; intento < 3 && !dibujada; intento++) {
      await arrastra(
        app,
        { x: caja.x + Math.round(caja.w * 0.3), y: caja.y + Math.round(caja.h * 0.3) },
        { x: caja.x + Math.round(caja.w * 0.55), y: caja.y + Math.round(caja.h * 0.6) },
      )
      dibujada = !JSON.parse(await app.evalua(tamano)).error
    }
    if (!dibujada) throw new Error('dibujar un rectángulo no crea ninguna figura')

    // Seleccionarla para que salgan los tiradores.
    await eligeHerramienta(app, 'Seleccionar')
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

    const antes = JSON.parse(await app.evalua(tamano))
    if (antes.error) throw new Error(`no se puede medir la figura: ${antes.error}`)

    const tirador = JSON.parse(await app.evalua(tiradorEsquina))
    if (tirador.error) throw new Error(`no se llega al tirador: ${tirador.error}`)

    // Arrastrar el tirador tiene que estirarla.
    //
    // Aquí estaba el defecto: el tirador no es una anotación, así que pulsarlo
    // se tomaba por un clic en el fondo, se soltaba la selección y el
    // transformador se despegaba antes de que empezara el arrastre.
    await arrastra(app, { x: tirador.x, y: tirador.y }, { x: tirador.x + 110, y: tirador.y + 70 })

    const despues = JSON.parse(await app.evalua(tamano))
    if (despues.error) throw new Error(`no se puede medir la figura: ${despues.error}`)
    if (despues.ancho === antes.ancho && despues.alto === antes.alto) {
      throw new Error(
        `arrastrar el tirador no cambió el tamaño: sigue en ${antes.ancho}x${antes.alto}`,
      )
    }
  },
)

prueba(
  'se puede escribir una nota',
  'HU-15: texto sobre la captura',
  async (app) => {
    const caja = await abreElEditor(app)

    // «Deshacer» dice si el documento ha ganado algo, que es lo que hay que
    // comprobar. Contar píxeles no vale: el fondo pinta la capa entera.
    const deshacer = `(() => {
      const b = [...document.querySelectorAll('button')].find((x) => x.textContent.trim() === 'Deshacer')
      return b ? !b.disabled : null
    })()`
    const habiaHistorial = await app.evalua(deshacer)
    if (habiaHistorial === null) throw new Error('no se encuentra el botón de deshacer')

    await eligeHerramienta(app, 'Texto')
    const punto = { x: caja.x + 200, y: caja.y + 120, button: 'left', clickCount: 1 }
    await app.raton('mouseMoved', { ...punto, buttons: 0 })
    await app.raton('mousePressed', { ...punto, buttons: 1 })
    await app.raton('mouseReleased', { ...punto, buttons: 0 })

    // El campo tiene que seguir ahí y con el foco: se cerraba solo por el mismo
    // clic que lo abría, y por eso no se podía escribir nada.
    if (!(await app.evalua(espera("document.querySelector('input.typing') !== null", 5))))
      throw new Error('no apareció el campo para escribir')

    await app.evalua(espera('true', 1))
    const conFoco = await app.evalua(
      `document.activeElement === document.querySelector('input.typing')`,
    )
    if (!conFoco) throw new Error('el campo apareció pero perdió el foco: no se puede escribir')

    // Se enfoca a mano justo antes de teclear: entre comprobar el foco y
    // escribir puede colarse cualquier cosa, y entonces el texto va a parar a
    // otro sitio y el campo se queda vacío.
    await app.evalua(`document.querySelector('input.typing')?.focus()`)
    await app.escribe('Nota')

    let escrito = await app.evalua(`document.querySelector('input.typing')?.value ?? ''`)
    if (escrito !== 'Nota') {
      // Un segundo intento: conducir una interfaz de verdad tiene carreras.
      await app.evalua(`document.querySelector('input.typing')?.focus()`)
      await app.escribe('Nota')
      escrito = await app.evalua(`document.querySelector('input.typing')?.value ?? ''`)
    }
    if (escrito !== 'Nota') throw new Error(`se escribió «${escrito}» en vez de «Nota»`)

    await app.tecla({ key: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 })
    await app.evalua(espera("document.querySelector('input.typing') === null", 5))

    // La nota tiene que haber quedado en el documento.
    if (!(await app.evalua(espera(deshacer, 5)))) {
      throw new Error('la nota no quedó en el documento: no hay nada que deshacer')
    }
  },
)

// --- Ejecución ---

const app = await conecta(PUERTO)
let fallos = 0
const resultados = []

for (const { nombre, criterio, cuerpo } of casos) {
  try {
    await alInicio(app)
    await cuerpo(app)
    console.log(`  ok   ${nombre}`)
    resultados.push({ nombre, criterio, resultado: 'Pasa', motivo: '' })
  } catch (fallo) {
    fallos += 1
    console.log(`  FALLA ${nombre}`)
    console.log(`        ${criterio}`)
    console.log(`        ${fallo.message}`)
    resultados.push({ nombre, criterio, resultado: 'Falla', motivo: fallo.message })
  }
}

app.cierra()

// El informe, para que estas pruebas lleguen al libro de seguimiento.
//
// Son las que hablan de la aplicación de verdad —abren la ventana, pulsan los
// botones, miden lo que se dibuja— y son las que han encontrado los defectos
// que las unitarias no vieron. Que no aparecieran en la trazabilidad dejaba el
// libro contando solo la mitad que menos dice de lo que el usuario ve.
if (INFORME) {
  const { writeFileSync } = await import('node:fs')
  writeFileSync(INFORME, JSON.stringify({ casos: resultados }, null, 2), 'utf8')
  console.log(`informe en ${INFORME}`)
}

console.log(`\n${casos.length} pruebas de uso · ${casos.length - fallos} pasan · ${fallos} fallan`)
process.exit(fallos === 0 ? 0 : 1)
