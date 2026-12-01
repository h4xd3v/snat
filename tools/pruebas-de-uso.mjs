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
// Lo que durante un tiempo se dio por «intermitencia del editor» —un caso de
// cada cinco fallando por una carrera al montar la vista— no lo era: era que
// `abreElEditor` daba por buena la captura **anterior**. Está contado donde se
// arregló. Desde entonces, tres pasadas completas seguidas en verde.
//
// La lección, por si vuelve a pasar: un fallo que se repite no se arregla
// añadiendo esperas hasta que salga verde. Aquí se probaron cuatro hipótesis
// —el ritmo del arrastre, la escala del escenario, un escenario muerto en
// `Konva.stages`, el editor sucio del caso anterior— y las cuatro se
// **midieron y resultaron falsas** antes de dar con la de verdad.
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
//
// # Lo que se lleva al irse
//
// Una pasada completa captura la pantalla del usuario del orden de quince
// veces, y esas capturas entran en **su** carpeta y en **su** biblioteca. Al
// terminar se retiran, con su archivo: ver [`recogeLoSuyo`], que explica por
// qué hizo falta escribirlo y qué costó no tenerlo.

const PUERTO = Number(process.argv[2] ?? 9223)

// Adónde va el informe, si se pide uno. Lo lee `tools/trazabilidad.py`.
const INFORME = process.argv[3] ?? null

/**
 * Correr solo los casos cuyo nombre contenga este texto: `SNAT_SOLO=tirador`.
 *
 * Es para diagnosticar, no para el uso normal. Cuando un caso falla dentro de
 * la tanda y pasa al probarlo aparte, la diferencia está en lo que dejan los
 * casos anteriores, y sin poder repetir un subconjunto eso se investiga a
 * ciegas: cada pasada completa cuesta minutos y vuelve a barajar la
 * intermitencia.
 *
 * Con el filtro puesto **no se escribe el informe**. Una tanda parcial en el
 * libro de seguimiento diría que las demás historias no se probaron, que es
 * peor que no decir nada.
 */
const SOLO = process.env.SNAT_SOLO ?? null

// --- Conexión con la ventana ---

/**
 * Las páginas que expone el depurador, probando las dos direcciones.
 *
 * `localhost` primero, que es lo que siempre ha funcionado desde Node: el
 * depurador de WebView2 unas veces escucha en IPv4 y otras solo en `[::1]`, y
 * `fetch` resuelve las dos. El respaldo a `127.0.0.1` es para los clientes que
 * no lo hacen —se vio con `Invoke-RestMethod` de PowerShell, que elige `[::1]`
 * y se queda ahí—, y por si algún día la resolución cambia.
 */
async function objetivosDe(puerto) {
  let ultimo
  for (const host of ['localhost', '127.0.0.1']) {
    try {
      return await (await fetch(`http://${host}:${puerto}/json/list`)).json()
    } catch (fallo) {
      ultimo = fallo
    }
  }
  throw new Error(`no se pudo listar el puerto ${puerto}: ${ultimo?.message ?? 'sin motivo'}`)
}

async function conecta(puerto) {
  const objetivos = await objetivosDe(puerto)
  // La ventana **principal**, no cualquier página de Snat.
  //
  // El overlay de selección y el lápiz de pantalla son páginas propias
  // (`overlay.html`, `draw.html`) y cumplen el mismo filtro. Si una queda
  // abierta —de una prueba anterior, o porque el usuario la dejó— la batería se
  // conectaba a ella y **todos los casos fallaban con «no hay pestaña
  // Biblioteca»**, que suena a defecto de la aplicación y no lo es: se estaba
  // mirando otra ventana. Pasó, y costó verlo porque la ventana principal
  // estaba perfectamente bien al lado.
  const esPrincipal = (url) =>
    (url.includes('localhost:1420') || url.includes('tauri.localhost')) &&
    !url.includes('overlay') &&
    !url.includes('draw')

  const pagina = objetivos.find((t) => t.type === 'page' && esPrincipal(t.url))
  if (!pagina) {
    throw new Error(
      `sin ventana de Snat en el puerto ${puerto}; objetivos: ${objetivos.map((t) => t.url).join(', ')}`,
    )
  }

  return mandosDe(pagina)
}

/**
 * Abre una sesión con una página concreta y devuelve los mandos para conducirla.
 *
 * Está separado de `conecta` porque el lápiz de pantalla (HU-13) vive en **otras
 * dos ventanas** —`draw.html` con papel `canvas` y `tools`— y su caso necesita
 * medirlas: leer la barra de mandos y dibujar en el lienzo son dos páginas
 * distintas, y ninguna es la principal.
 */
async function mandosDe(pagina) {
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

/**
 * Cuerpo de letra de la última anotación dibujada.
 *
 * Se lo pregunta al nodo de Konva, que es donde acaba lo que dice el modelo. Un
 * texto que no se puede agrandar da siempre el mismo número por mucho que se
 * arrastre su tirador.
 */
const cuerpoDeLetra = `(() => {
  if (typeof window.Konva === 'undefined') return JSON.stringify({ error: 'Konva no es accesible' })
  const escenario = ${VIVO}
  if (!escenario) return JSON.stringify({ error: 'no hay escenario vivo' })

  const figuras = escenario.getLayers()[0].getChildren().filter((n) => n.name() === 'annotation')
  const figura = figuras[figuras.length - 1]
  if (!figura) return JSON.stringify({ error: 'no hay ninguna anotación' })
  if (typeof figura.fontSize !== 'function') {
    return JSON.stringify({ error: 'la última anotación no tiene cuerpo de letra' })
  }

  return JSON.stringify({ cuerpo: Math.round(figura.fontSize()) })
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

/**
 * Por qué no hay ninguna figura tras dibujar, con el estado delante.
 *
 * «Dibujar un rectángulo no crea ninguna figura» solo dice que no hay figura, y
 * las causas posibles son varias: el escenario sin montar, la herramienta que no
 * quedó activa, el arrastre que no llegó a procesarse. Sin distinguirlas se
 * acaba probando arreglos a ciegas —cosa que pasó, tres veces— en vez de
 * mirando dónde se rompió.
 */
async function porQueNoHayFigura(app) {
  const estado = await app.evalua(`(() => {
    if (typeof window.Konva === 'undefined') return JSON.stringify({ konva: false })

    const escenario = ${VIVO}
    if (!escenario) return JSON.stringify({ konva: true, escenario: false })

    const capa = escenario.getLayers()[0]
    return JSON.stringify({
      lienzo: [escenario.width(), escenario.height()],
      hijos: capa.getChildren().length,
      nombres: capa.getChildren().map((n) => n.name() || n.className).slice(0, 6),
      herramientas: [...document.querySelectorAll('button[aria-pressed="true"]')]
        .map((b) => (b.getAttribute('aria-label') ?? b.textContent).trim())
        .filter((t) => t && !t.startsWith('Color') && !t.startsWith('Grosor')),
    })
  })()`)

  return `dibujar un rectángulo no crea ninguna figura; estado: ${estado}`
}

/**
 * Pulsa con el ratón en un punto de la página, con el ritmo de una mano.
 *
 * Igual que en [`arrastra`], las pausas se pusieron culpando al ritmo de «no
 * apareció el campo para escribir», y la causa era otra: el lienzo estaba
 * tapado por la cuenta atrás. Se quedan por realismo, no porque arreglen eso.
 */
async function pulsaEn(app, punto) {
  const comun = { button: 'left', clickCount: 1 }
  const respira = () => new Promise((listo) => setTimeout(listo, 40))

  await app.raton('mouseMoved', { ...punto, ...comun, buttons: 0 })
  await respira()
  await app.raton('mousePressed', { ...punto, ...comun, buttons: 1 })
  await respira()
  await app.raton('mouseReleased', { ...punto, ...comun, buttons: 0 })
  await respira()
}

/**
 * Llama a un comando del backend, como lo hace la propia aplicacion.
 *
 * Hay casos que necesitan preguntarle algo a la biblioteca —cuantas fichas hay,
 * que guarda una— y hacerlo por la interfaz obligaria a abrir pantallas que no
 * tienen nada que ver con lo que se comprueba. El error vuelve con el nombre
 * del comando delante, que es lo que hace falta para saber donde mirar.
 */
async function ipc(app, comando, argumentos) {
  const crudo = await app.evalua(`(async () => {
    try {
      const valor = await window.__TAURI_INTERNALS__.invoke(
        ${JSON.stringify(comando)},
        ${JSON.stringify(argumentos)},
      )
      return JSON.stringify({ ok: true, valor })
    } catch (fallo) {
      return JSON.stringify({ ok: false, error: String(fallo?.message ?? fallo).slice(0, 200) })
    }
  })()`)

  const { ok, valor, error } = JSON.parse(crudo)
  if (!ok) throw new Error(`${comando}: ${error}`)
  return valor
}

/**
 * Arrastra el raton por la pagina, paso a paso.
 *
 * `enMedio` se llama a mitad del gesto, con el boton todavia pulsado. Es la
 * unica forma de comprobar lo que la aplicacion dibuja *mientras* se arrastra,
 * que es justo donde estaba el defecto de la lupa.
 */
async function arrastra(app, desde, hasta, enMedio) {
  const comun = { button: 'left', clickCount: 1 }

  // Una pausa entre cada paso, como la mano de una persona.
  //
  // Se pusieron creyendo que el arrastre fallaba por ir demasiado seguido, y
  // **eso resultó ser falso**: con el editor ya despejado, seis movimientos sin
  // ninguna pausa dibujan igual de bien que con ellas (se midió, tres de tres
  // en cada variante). El fallo era que la cuenta atrás tapaba el lienzo.
  //
  // Se quedan porque un arrastre a ritmo humano es lo que estas pruebas dicen
  // hacer, no porque arreglen nada. Si alguna vez estorban, se pueden quitar.
  const respira = () => new Promise((listo) => setTimeout(listo, 40))

  await app.raton('mouseMoved', { ...desde, ...comun, buttons: 0 })
  await app.raton('mousePressed', { ...desde, ...comun, buttons: 1 })
  await respira()

  for (let i = 1; i <= 6; i++) {
    await app.raton('mouseMoved', {
      x: Math.round(desde.x + ((hasta.x - desde.x) * i) / 6),
      y: Math.round(desde.y + ((hasta.y - desde.y) * i) / 6),
      ...comun,
      buttons: 1,
    })
    await respira()
    if (i === 4 && enMedio !== undefined) await enMedio()
  }

  await app.raton('mouseReleased', { ...hasta, ...comun, buttons: 0 })
  await app.evalua(espera('true', 1))
}

/** Deja el editor abierto sobre una captura recien hecha. */
async function abreElEditor(app) {
  // Si ya está abierto, sirve: reabrirlo solo alarga la prueba.
  if (!(await app.evalua("document.querySelector('.konvajs-content') !== null"))) {
    if (!(await app.evalua(ve('Capturar')))) throw new Error('no hay pestaña Capturar')

    // Se espera a la captura **nueva**, no a que haya alguna.
    //
    // Con «hay una preview» bastaba la de la pasada anterior, que ya estaba en
    // pantalla: la espera se cumplía al instante, se pulsaba «Anotar» con la
    // captura vieja y el editor se abría **mientras la cuenta atrás de la
    // nueva seguía corriendo**. De ahí venía todo lo demás: la cuenta atrás
    // encima del lienzo comiéndose los clics, y el editor cerrándose solo al
    // llegar la captura nueva. Comparar la imagen anterior con la de ahora es
    // lo que distingue una captura de la otra.
    const anterior = await app.evalua(`document.querySelector('.preview img')?.src ?? ''`)
    await app.evalua(pulsa('Capturar '))
    const llego = await app.evalua(
      espera(
        `(() => {
          const img = document.querySelector('.preview img')
          return !!img && img.src !== '' && img.src !== ${JSON.stringify(anterior)}
        })()`,
        25,
      ),
    )
    if (!llego) throw new Error('la captura no llegó a hacerse')

    // Y a que la cuenta atrás se haya ido de la pantalla.
    if (!(await app.evalua(espera("document.querySelector('.countdown') === null", 10))))
      throw new Error('la cuenta atrás de la captura no se retiró')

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

  // Y a que el escenario de Konva esté montado y con su fondo dentro.
  //
  // Que el lienzo tenga el tamaño definitivo no basta: el escenario se crea al
  // cargar la imagen, y hasta entonces un arrastre sobre él no dibuja nada.
  //
  // Esto se añadió creyendo que explicaba los fallos del editor, y no los
  // explicaba: se midió después que el escenario ya estaba vivo, con su tamaño
  // y su escala definitivos, en todas las pasadas que fallaban. La condición es
  // correcta y se queda, pero no era la que faltaba.
  const vivo = await app.evalua(
    espera(
      `(() => {
        if (typeof window.Konva === 'undefined') return false
        const e = window.Konva.stages.find((s) => document.contains(s.container()))
        return !!e && e.width() > 0 && e.getLayers().length > 0
      })()`,
      10,
    ),
  )
  if (!vivo) throw new Error('el escenario del editor no llegó a montarse')
  if (!estable) throw new Error('el lienzo del editor no llegó a un tamaño estable')

  // Y a que **no quede nada tapando el lienzo**, ni la ventana sin el foco.
  //
  // Esta era la causa de los tres fallos del editor, y no se parecía en nada a
  // lo que decían: la cuenta atrás de la captura (`div.countdown`) sigue
  // dibujada por encima del lienzo alrededor de un segundo y medio después de
  // que el editor esté montado, con su tamaño ya estable y el escenario vivo.
  // Se come los clics: el escenario no recibe ni un `mousedown`, así que no se
  // dibuja nada, no hay nada que seleccionar y el campo de texto no se abre.
  //
  // Se vio espiando los eventos del escenario durante el arrastre: el diario
  // salía vacío. Hasta entonces las hipótesis —el ritmo del arrastre, la escala
  // del escenario, un escenario muerto en `Konva.stages`, el editor sucio del
  // caso anterior— se midieron una a una y las cuatro eran falsas.
  //
  // Se mira el punto donde empiezan los arrastres y el centro, y se espera
  // también al foco: la ventana se esconde para capturar y tarda unos dos
  // segundos y medio en recuperarlo.
  const despejado = await app.evalua(
    espera(
      `(() => {
        if (!document.hasFocus()) return false
        const c = document.querySelector('.konvajs-content')
        if (!c) return false
        const r = c.getBoundingClientRect()
        const suyo = (fx, fy) => {
          const n = document.elementFromPoint(
            Math.round(r.left + r.width * fx),
            Math.round(r.top + r.height * fy),
          )
          return !!n && c.contains(n)
        }
        return suyo(0.3, 0.3) && suyo(0.5, 0.5)
      })()`,
      15,
    ),
  )
  if (!despejado) {
    const tapa = await app.evalua(`(() => {
      const c = document.querySelector('.konvajs-content')
      if (!c) return 'el lienzo desapareció'
      const r = c.getBoundingClientRect()
      const pila = document
        .elementsFromPoint(Math.round(r.left + r.width * 0.5), Math.round(r.top + r.height * 0.5))
        .slice(0, 3)
        .map((n) => n.tagName.toLowerCase() + (typeof n.className === 'string' && n.className ? '.' + n.className.split(' ')[0] : ''))
      return JSON.stringify({ foco: document.hasFocus(), pila })
    })()`)
    throw new Error(`el lienzo del editor sigue tapado o sin foco: ${tapa}`)
  }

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

  // Se pulsa y **se comprueba que quedó activa**, reintentando.
  //
  // Pulsar y seguir no basta: un clic que llega mientras la barra se monta se
  // pierde sin decir nada, la herramienta se queda en la anterior, y el arrastre
  // siguiente no dibuja. El fallo que sale entonces es «dibujar un rectángulo no
  // crea ninguna figura», que apunta al editor cuando el problema fue el clic.
  const activa = `[...document.querySelectorAll('button[aria-pressed]')]
    .find((x) => ((x.getAttribute('aria-label') ?? x.textContent).trim()) === ${JSON.stringify(etiqueta)})
    ?.getAttribute('aria-pressed') === 'true'`

  for (let intento = 0; intento < 3; intento++) {
    await app.evalua(elige(etiqueta))
    if (await app.evalua(espera(activa, 3))) return
  }

  throw new Error(`la herramienta ${etiqueta} no llegó a quedar activa`)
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
 * Un PNG rojo de 2x2, en base64.
 *
 * Sirve para dejar una imagen de verdad en la carpeta de capturas sin depender
 * de que haya alguna a mano. Diminuto a propósito: lo que se comprueba es que
 * entre en la biblioteca, no cómo se ve.
 */
/**
 * Un PNG azul de 16×16, en base64.
 *
 * Sirve de logo para la marca de agua. Azul puro y opaco porque hay que
 * distinguirlo de lo que haya debajo: un escritorio real trae de todo, pero
 * casi nunca un azul saturado en una esquina.
 */
const PNG_AZUL_16 =
  'iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFUlEQVR4nGNgYPhPIhrVMKph2G' +
  'oAAJLb/wFh5Z4RAAAAAElFTkSuQmCC'

const PNG_ROJO_2X2 =
  'iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGP4z8AARAwQCgAf7g' +
  'P9i18U1AAAAABJRU5ErkJggg=='

/**
 * Dónde guarda Snat sus capturas, según su propia configuración.
 *
 * Se lee del archivo de ajustes y no se supone `<Imágenes>\Snat`: la carpeta es
 * configurable, y una prueba que escriba donde no toca no comprobaría nada y
 * encima ensuciaría un sitio ajeno.
 *
 * Va contra el archivo en vez de contra la pantalla de Ajustes porque el archivo
 * es la fuente —lo escribe `snat_core::paths::config_file`— y no depende de cómo
 * esté maquetada esa pantalla hoy.
 */
async function carpetaDeCapturas() {
  const { readFileSync } = await import('node:fs')
  const { join } = await import('node:path')

  const ruta = join(process.env.APPDATA ?? '', 'snat', 'config.json')
  try {
    return JSON.parse(readFileSync(ruta, 'utf8'))?.output?.directory ?? null
  } catch {
    return null
  }
}

/**
 * Deja la aplicación en su pantalla inicial.
 *
 * Sin esto, una prueba que termine dentro del editor deja a la siguiente sin las
 * pestañas a la vista, y el fallo que sale —«no hay pestaña Capturar»— no habla
 * de lo que se estaba comprobando. Cada caso empieza desde el mismo sitio.
 */
/**
 * Cierra el overlay de selección si alguno quedó abierto.
 *
 * Un overlay huérfano —de una pasada anterior que se cortó, o de una prueba de
 * región que falló a la mitad— **cubre la pantalla y se queda con el foco**.
 * Entonces todo lo que viene después falla en cascada: los cuatro casos del
 * editor dicen «sigue tapado o sin foco» y el de región dice «la selección
 * caducó», y ninguno menciona la única causa real.
 *
 * Pasó, y costó entenderlo: seis fallos de golpe con cinco mensajes distintos y
 * un solo culpable, que además ni siquiera era del programa.
 *
 * Se le manda Escape porque es lo que haría el usuario. Cerrarlo por la fuerza
 * desde el backend dejaría sin ejercitar el camino de cancelar, que es el que
 * también devuelve la ventana principal a su sitio.
 */
async function cierraElOverlay(puerto) {
  let paginas
  try {
    paginas = await objetivosDe(puerto)
  } catch {
    return
  }

  const overlay = paginas.find((p) => (p.url ?? '').includes('overlay'))
  if (overlay === undefined || !overlay.webSocketDebuggerUrl) return

  const ws = new WebSocket(overlay.webSocketDebuggerUrl)
  await new Promise((listo) => {
    ws.addEventListener('open', listo)
    ws.addEventListener('error', listo)
  })
  ws.send(
    JSON.stringify({
      id: 1,
      method: 'Runtime.evaluate',
      params: {
        expression: `window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`,
      },
    }),
  )
  await new Promise((listo) => setTimeout(listo, 800))
  ws.close()
}

async function alInicio(app) {
  await cierraElOverlay(PUERTO)
  await cierraElLapiz(app)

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
    // `li.card` y no `li` a secas: la rejilla lleva al final un `<li class="mas">`
    // con la cuenta y el botón de «Mostrar más». Contarlo como una ficha dejaba
    // todos los recuentos uno por encima, y los casos que esperaban ver una
    // captura veían dos.
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li.card').length > 0"))))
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
  'una imagen ajena dejada en la carpeta llega a la biblioteca y se puede anotar',
  'HU-25: la biblioteca muestra las capturas',
  async (app) => {
    // El defecto que cierra: la biblioteca era un índice de lo que Snat había
    // capturado y nadie miraba la carpeta, así que copiar una imagen ahí no
    // hacía nada. Y como el editor solo se abre desde una ficha de la galería,
    // esas imágenes tampoco se podían anotar.
    //
    // El nombre no tenía nada que ver, aunque lo pareciera: un archivo llamado
    // exactamente como los de Snat quedaba igual de invisible.
    const { writeFileSync, mkdirSync, rmSync } = await import('node:fs')
    const { join } = await import('node:path')

    const carpeta = await carpetaDeCapturas()
    if (!carpeta) throw new Error('no se pudo leer la carpeta de capturas de la configuración')
    mkdirSync(carpeta, { recursive: true })

    // Un nombre que no sigue la nomenclatura de Snat, a propósito.
    const nombre = `prueba-ajena-${Date.now()}.png`
    const destino = join(carpeta, nombre)
    writeFileSync(destino, Buffer.from(PNG_ROJO_2X2, 'base64'))

    try {
      // Salir de la Biblioteca antes de entrar, y no solo entrar.
      //
      // El escaneo va en el montaje del componente, y pulsar la pestaña que ya
      // está activa no lo remonta. Sin este paso la prueba pasaba o fallaba
      // según en qué pestaña la hubiera dejado el caso anterior, que es
      // exactamente el tipo de prueba que no sirve para nada.
      await app.evalua(ve('Capturar'))
      await app.evalua(espera("document.querySelector('.filters') === null", 10))

      if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
      await app.evalua(espera("document.querySelector('.filters input') !== null", 15))

      // Buscarla por su nombre. La ficha no lo enseña —solo la fecha y el
      // origen—, pero el buscador cruza la ruta, así que este es el camino
      // exacto hasta *esta* imagen y no una parecida de una pasada anterior.
      const escrito = await app.evalua(`(() => {
        const campo = document.querySelector('.filters input')
        if (!campo) return false
        const set = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set
        set.call(campo, ${JSON.stringify(nombre)})
        campo.dispatchEvent(new Event('input', { bubbles: true }))
        return true
      })()`)
      if (!escrito) throw new Error('no se encontró el campo de búsqueda de la biblioteca')

      const aparecio = await app.evalua(
        espera("document.querySelectorAll('.grid > li.card').length === 1", 25),
      )
      if (!aparecio) {
        const cuantas = await app.evalua("document.querySelectorAll('.grid > li.card').length")
        throw new Error(
          `la imagen dejada en la carpeta no llegó a la galería: buscándola salen ${cuantas} fichas`,
        )
      }

      // Y tiene que poder anotarse, que es para lo que hacía falta.
      await app.evalua("document.querySelector('.grid button.shot').click()")

      if (!(await app.evalua(espera("document.querySelector('.detail') !== null"))))
        throw new Error('no se abrió el panel de detalle de la imagen importada')

      const origen = await app.evalua(
        "document.querySelector('.detail h3')?.textContent?.trim() ?? ''",
      )
      if (origen !== 'Importada') {
        throw new Error(`el origen debería ser «Importada» y es «${origen}»`)
      }

      const acciones = await app.evalua(
        "JSON.stringify([...document.querySelectorAll('.detail .actions button')].map((b) => b.textContent.trim()))",
      )
      if (!JSON.parse(acciones).some((t) => t.startsWith('Anotar'))) {
        throw new Error(`la imagen importada no se puede anotar; solo hay: ${acciones}`)
      }
    } finally {
      // La carpeta es la del usuario: no se deja basura de las pruebas.
      rmSync(destino, { force: true })

      // Y tampoco en el índice. Borrar el archivo no quita su ficha —la
      // biblioteca conserva la de una captura que ya no está en disco, a
      // propósito—, así que cada pasada dejaba una ficha fantasma en la
      // biblioteca del usuario. Se saca por el mismo comando que usa el botón
      // «Quitar del índice», sin tocar ningún archivo.
      await app
        .evalua(
          `(async () => {
            const fichas = await window.__TAURI_INTERNALS__.invoke('search_library', {
              query: { text: ${JSON.stringify(nombre)} },
            })
            const mia = fichas.find((c) => (c.path ?? '').includes(${JSON.stringify(nombre)}))
            if (!mia) return 'no estaba'
            await window.__TAURI_INTERNALS__.invoke('forget_capture', { id: mia.id, deleteFile: false })
            return 'quitada'
          })()`,
        )
        .catch(() => 'no se pudo')

      // Y la galería como estaba. Salir de la pestaña la desmonta, que borra de
      // una vez el filtro escrito y el detalle abierto.
      //
      // Hace falta: este caso deja una ficha desplegada, y el siguiente pulsa la
      // primera ficha para abrir su detalle. Si es la misma, ese clic la cierra
      // en vez de abrirla, y el caso siguiente falla por culpa de este.
      await app.evalua(ve('Capturar'))
      await app.evalua(espera("document.querySelector('.filters') === null", 10))
    }
  },
)

prueba(
  'la biblioteca ofrece importar imágenes',
  'HU-25: la biblioteca muestra las capturas',
  async (app) => {
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')

    const hay = await app.evalua(
      "[...document.querySelectorAll('.filters button')].some((b) => b.textContent.trim().startsWith('Importar'))",
    )
    if (!hay) {
      const botones = await app.evalua(
        "JSON.stringify([...document.querySelectorAll('.filters button')].map((b) => b.textContent.trim()))",
      )
      throw new Error(`no hay botón de importar; en la barra solo hay: ${botones}`)
    }
  },
)

prueba(
  'un espacio de trabajo enseña solo lo suyo, y se ve todo por espacios',
  'HU-31: espacios de trabajo con vista propia, combinada y segregada',
  async (app) => {
    // El recorrido que describió el usuario: abre un espacio y se pone a
    // trabajar en él, mueve lo suyo dentro, mira solo eso; y la biblioteca
    // entera sigue estando, mezclada o separada por espacio.
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li.card').length > 0"))))
      throw new Error('la biblioteca salió vacía; haz alguna captura antes')

    const nombre = `Prueba de uso ${process.pid}`

    // Cerrar cualquier campo de crear espacio que dejara abierto una pasada
    // anterior: si está abierto, en su sitio no está el botón «+ Espacio» y el
    // primer paso falla por un estado que no es de esta prueba.
    await app.evalua(`(() => {
      const campo = document.querySelector('.new-workspace')
      if (campo) campo.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      return true
    })()`)
    await app.evalua(espera('true', 1))

    // Abre el desplegable cuyo disparador empieza por el texto dado.
    const abreMenu = (texto) => `(() => {
      const disp = [...document.querySelectorAll('.menu .disparador')]
        .find((b) => b.querySelector('.texto')?.textContent.trim().startsWith(${JSON.stringify(texto)}))
      if (!disp) return false
      disp.click()
      return true
    })()`
    // Elige, dentro de un desplegable abierto, la opción que incluye el texto.
    const eligeOpcion = (parte) => `(() => {
      const op = [...document.querySelectorAll('.menu .panel .opcion')]
        .find((o) => o.querySelector('.texto')?.textContent.includes(${JSON.stringify(parte)}))
      if (!op) return false
      op.click()
      return true
    })()`
    // Pulsa el botón de vista con ese texto exacto.
    const pulsaVista = (texto) => `(() => {
      const b = [...document.querySelectorAll('.vistas button')]
        .find((b) => b.textContent.trim() === ${JSON.stringify(texto)})
      if (!b) return false
      b.click()
      return true
    })()`

    const total = await app.evalua(`document.querySelectorAll('.grid > li.card').length`)

    // Crear el espacio. Por `title` y no por texto: el botón lleva un icono y
    // la etiqueta «Espacio», que comparte con medio vocabulario de la fila.
    const creaEspacio = `(() => {
      const b = document.querySelector('button[title^="Abre un espacio de trabajo"]')
      if (!b) return false
      b.click()
      return true
    })()`
    if (!(await app.evalua(creaEspacio))) throw new Error('no hay botón para crear un espacio')
    if (!(await app.evalua(espera("document.querySelector('.new-workspace') !== null", 5))))
      throw new Error('no apareció el campo del nombre del espacio')

    await app.evalua(`(() => {
      const campo = document.querySelector('.new-workspace')
      campo.focus()
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set
      set.call(campo, ${JSON.stringify(nombre)})
      campo.dispatchEvent(new Event('input', { bubbles: true }))
      campo.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
      return true
    })()`)

    // Crearlo es ponerse a trabajar en él: la cabecera lo enseña y la galería
    // pasa a «Este espacio», que está vacío.
    const activoEnCabecera = `document.querySelector('header .espacio .disparador .texto')?.textContent.includes(${JSON.stringify(nombre)})`
    if (!(await app.evalua(espera(activoEnCabecera, 8)))) {
      const hay = await app.evalua(`document.querySelector('header .espacio .disparador .texto')?.textContent`)
      throw new Error(`crear el espacio no lo dejó activo en la cabecera; dice: ${hay}`)
    }
    if (!(await app.evalua(espera(`document.querySelectorAll('.grid > li.card').length === 0`, 8))))
      throw new Error('el espacio recién creado tenía que verse vacío')

    try {
      // Ir a «Todo», marcar la primera captura y moverla con «Mover a…».
      if (!(await app.evalua(pulsaVista('Todo')))) throw new Error('no hay botón de vista «Todo»')
      // Quince segundos y no ocho: volver a «Todo» relee la primera página
      // entera, y con otra instancia de Snat abierta sobre la misma biblioteca
      // se vio tardar más de ocho una vez.
      if (!(await app.evalua(espera(`document.querySelectorAll('.grid > li.card').length === ${total}`, 15)))) {
        const ahora = await app.evalua(`document.querySelectorAll('.grid > li.card').length`)
        throw new Error(`«Todo» tenía que volver a enseñar las ${total} y enseña ${ahora}`)
      }

      await app.evalua(`(() => {
        document.querySelector('.grid > li.card .pick input[type=checkbox]').click()
        return true
      })()`)
      if (!(await app.evalua(espera(abreMenu('Mover a'), 5))))
        throw new Error('marcar una captura no ofrece moverla a un espacio')
      if (!(await app.evalua(espera(eligeOpcion(nombre), 5))))
        throw new Error('el espacio no aparece en «Mover a…»')

      // «Este espacio» enseña una sola.
      if (!(await app.evalua(espera(pulsaVista('Este espacio'), 5))))
        throw new Error('con un espacio activo tiene que haber vista «Este espacio»')
      if (!(await app.evalua(espera(`document.querySelectorAll('.grid > li.card').length === 1`, 8)))) {
        const ahora = await app.evalua(`document.querySelectorAll('.grid > li.card').length`)
        throw new Error(`ver el espacio tenía que enseñar 1 de las ${total} y enseña ${ahora}`)
      }

      // «Por espacio» separa: una sección lleva el nombre del espacio con una
      // captura, y los contadores de todas las secciones suman la biblioteca
      // entera. Se miran los contadores y no las tarjetas: cada sección pagina
      // por su cuenta y enseña solo su primera página.
      if (!(await app.evalua(pulsaVista('Por espacio')))) throw new Error('no hay vista «Por espacio»')
      const seccion = `[...document.querySelectorAll('.seccion')]
        .find((s) => s.querySelector('h3')?.textContent.trim() === ${JSON.stringify(nombre)})`
      if (!(await app.evalua(espera(`(${seccion})?.querySelectorAll('li.card').length === 1`, 8))))
        throw new Error('la vista por espacios no enseña la sección del espacio con su captura')
      const contadores = JSON.parse(
        await app.evalua(`JSON.stringify([...document.querySelectorAll('.seccion-cabecera .cuenta')]
          .map((c) => parseInt(c.textContent.trim(), 10)))`),
      )
      const suma = contadores.reduce((a, b) => a + b, 0)
      if (suma < total) {
        throw new Error(`las secciones suman ${suma} capturas (${contadores.join(' + ')}) y la biblioteca tiene al menos ${total}`)
      }
    } finally {
      // Borrar el espacio pase lo que pase. Con uno activo el botón «Borrar «…»»
      // es fijo en la fila de espacios; si dejó de estar activo, se activa
      // desde la cabecera antes.
      await app.evalua(`window.confirm = () => true`)
      const borrar = `[...document.querySelectorAll('.espacios button')]
        .find((b) => b.textContent.trim().startsWith('Borrar «'))`
      if (!(await app.evalua(`${borrar} !== undefined`))) {
        await app.evalua(abreMenu('Sin espacio'))
        await app.evalua(espera('true', 1))
        await app.evalua(eligeOpcion(nombre))
        await app.evalua(espera(`${borrar} !== undefined`, 5))
      }
      await app.evalua(`(${borrar})?.click()`)
      await app.evalua(espera('true', 1))
    }
  },
)

prueba(
  'el visor enseña una captura entera sin abrir el editor',
  'HU-25: modo visualizar, con original y editada',
  async (app) => {
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li.card').length > 0"))))
      throw new Error('la biblioteca salió vacía; haz alguna captura antes')

    // El botón de la esquina de la primera tarjeta.
    if (!(await app.evalua(`(() => {
      const b = document.querySelector('.grid > li.card .ver')
      if (!b) return false
      b.click()
      return true
    })()`)))
      throw new Error('la tarjeta no tiene botón de ver')

    // La imagen tiene que **cargar**, no solo estar en el DOM: si la copia
    // temporal no llegara o el ámbito del protocolo `asset:` no la alcanzara,
    // el <img> existiría igual, con cero píxeles.
    const cargada = `(() => {
      const img = document.querySelector('.visor .marco img')
      return img !== null && img.complete && img.naturalWidth > 0
    })()`
    if (!(await app.evalua(espera(cargada, 10)))) {
      const estado = await app.evalua(`JSON.stringify({
        visor: document.querySelector('.visor') !== null,
        img: document.querySelector('.visor img')?.getAttribute('src') ?? null,
      })`)
      throw new Error(`el visor no enseñó la imagen: ${estado}`)
    }

    try {
      // Pasar a la siguiente cambia el contador «n / total».
      const contador = `document.querySelector('.visor .quien')?.textContent.match(/(\\d+) \\/ (\\d+)/)?.[1]`
      const antes = await app.evalua(contador)
      await app.evalua(`document.querySelector('.visor .flecha.siguiente')?.click()`)
      if (!(await app.evalua(espera(`${contador} === String(Number(${JSON.stringify(antes)}) + 1)`, 5))))
        throw new Error('la flecha de siguiente no pasó a la siguiente captura')
      if (!(await app.evalua(espera(cargada, 10)))) throw new Error('la siguiente no llegó a cargar')

      // «Tamaño real» tiene que cambiar el modo, y volver.
      await app.evalua(`[...document.querySelectorAll('.visor .acciones .chip')]
        .find((b) => b.textContent.trim() === 'Tamaño real')?.click()`)
      if (!(await app.evalua(espera(`document.querySelector('.visor .escena.real') !== null`, 3))))
        throw new Error('«Tamaño real» no cambió el modo del visor')
    } finally {
      // Escape cierra el visor, pase lo que pase.
      await app.evalua(`window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`)
      if (!(await app.evalua(espera(`document.querySelector('.visor') === null`, 5))))
        throw new Error('Escape no cerró el visor')
    }
  },
)

prueba(
  'los glifos de Nerd Fonts se pintan, en la biblioteca y en el código',
  'ADR 0022: iconografía mixta; la fuente recortada carga y la completa llega al código',
  async (app) => {
    // Lo que se comprueba es lo que el ADR anterior temía de una fuente de
    // iconos: que no cargue y se vean cuadrados. La fuente de la interfaz tiene
    // que estar lista, y cada glifo tiene que ocupar sitio.
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li.card').length > 0"))))
      throw new Error('la biblioteca salió vacía; haz alguna captura antes')

    if (!(await app.evalua(espera(`document.fonts.check("12px 'Symbols Nerd Font UI'")`, 8))))
      throw new Error('la fuente recortada de Nerd Fonts no cargó en la interfaz')

    const glifos = JSON.parse(
      await app.evalua(`JSON.stringify([...document.querySelectorAll('.nerd')].slice(0, 20).map((g) => {
        const r = g.getBoundingClientRect()
        // El glifo va en el atributo y lo pinta un ::before: el texto del
        // elemento tiene que seguir vacío, para no colarse en lo que se copia.
        return { ancho: Math.round(r.width), texto: (g.dataset.glifo ?? '').length, sucio: g.textContent.trim().length }
      }))`),
    )
    if (glifos.length === 0) throw new Error('la biblioteca no pinta ningún glifo de Nerd')
    const vacios = glifos.filter((g) => g.ancho === 0 || g.texto === 0)
    if (vacios.length > 0) throw new Error(`${vacios.length} glifos sin ancho o sin carácter: ${JSON.stringify(vacios)}`)
    if (glifos.some((g) => g.sucio > 0)) throw new Error('un glifo se coló en el texto del elemento')

    // Y la pantalla de código carga la fuente completa, para el texto pegado.
    if (!(await app.evalua(ve('Código')))) throw new Error('no hay pestaña Código')
    if (!(await app.evalua(espera(`document.fonts.check("12px 'Symbols Nerd Font Mono'")`, 15))))
      throw new Error('la fuente completa de Nerd Fonts no llegó a la pantalla de código')
  },
)

prueba(
  'la galería se puede mirar en su versión editada',
  'HU-34: la vista «Ediciones» enseña la miniatura editada donde la hay',
  async (app) => {
    // Se comprueba la propiedad que no depende de los datos: encender la vista
    // no quita ni añade capturas —no es un filtro— y las que tienen edición
    // llevan el sello. Si en esta biblioteca no hay ninguna editada, el sello
    // no sale y eso es correcto.
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li.card').length > 0"))))
      throw new Error('la biblioteca salió vacía; haz alguna captura antes')
    const total = await app.evalua(`document.querySelectorAll('.grid > li.card').length`)

    const boton = `[...document.querySelectorAll('.filters .chip')].find((b) => b.textContent.trim() === 'Ediciones')`
    if (!(await app.evalua(`${boton} !== undefined`))) throw new Error('no hay botón «Ediciones» en la barra')

    await app.evalua(`(${boton}).click()`)
    try {
      if (!(await app.evalua(espera(`(${boton}).getAttribute('aria-pressed') === 'true'`, 5))))
        throw new Error('«Ediciones» no quedó encendido')
      await app.evalua(espera('true', 2))
      const ahora = await app.evalua(`document.querySelectorAll('.grid > li.card').length`)
      if (ahora !== total) throw new Error(`«Ediciones» cambió el número de capturas: ${total} → ${ahora}`)

      const sellos = await app.evalua(`document.querySelectorAll('.grid > li.card .sello-editada').length`)
      const conMiniatura = await app.evalua(`document.querySelectorAll('.grid > li.card img').length`)
      if (sellos > conMiniatura) throw new Error(`hay ${sellos} sellos y ${conMiniatura} miniaturas`)
    } finally {
      await app.evalua(`(${boton})?.click()`)
      await app.evalua(espera(`(${boton}).getAttribute('aria-pressed') === 'false'`, 5))
    }
  },
)

prueba(
  'la biblioteca se puede acotar por fechas',
  'HU-25: filtro por rango de fechas, con atajos relativos',
  async (app) => {
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li.card').length > 0"))))
      throw new Error('la biblioteca salió vacía; haz alguna captura antes')
    const total = await app.evalua(`document.querySelectorAll('.grid > li.card').length`)

    // Por `title` y no por texto: con un rango puesto el botón dice el rango.
    const abreFecha = `(() => {
      const b = document.querySelector('.filters button[title="Solo las capturas de un periodo"]')
      if (!b) return false
      b.click()
      return true
    })()`
    if (!(await app.evalua(abreFecha))) throw new Error('no hay botón «Fecha» en la barra')

    try {
      // Un rango a medida que lo abarca todo tiene que enseñar lo mismo que sin
      // filtro. No se usa «Hoy» para esto: a esta altura de la tanda la
      // biblioteca puede no tener ninguna captura de hoy —las de la batería
      // llegan en los casos siguientes y se retiran al final—, y un cero sería
      // correcto y parecería un fallo.
      const hoyISO = new Date().toISOString().slice(0, 10)
      const aplicaRango = `(() => {
        const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set
        const [desde, hasta] = document.querySelectorAll('[role=dialog] input[type=date]')
        if (!desde || !hasta) return false
        set.call(desde, '2000-01-01')
        desde.dispatchEvent(new Event('input', { bubbles: true }))
        set.call(hasta, ${JSON.stringify(hoyISO)})
        hasta.dispatchEvent(new Event('input', { bubbles: true }))
        const b = [...document.querySelectorAll('[role=dialog] button')].find((b) => b.textContent.trim() === 'Aplicar')
        if (!b) return false
        b.click()
        return true
      })()`
      if (!(await app.evalua(espera(aplicaRango, 5)))) throw new Error('el panel de fecha no tiene los campos a medida')

      const pulsado = `[...document.querySelectorAll('.filters .chip')]
        .some((b) => b.getAttribute('aria-pressed') === 'true' && b.textContent.includes('–'))`
      if (!(await app.evalua(espera(pulsado, 5)))) throw new Error('el filtro de fecha no quedó puesto')
      if (!(await app.evalua(espera(`document.querySelectorAll('.grid > li.card').length === ${total}`, 8)))) {
        const ahora = await app.evalua(`document.querySelectorAll('.grid > li.card').length`)
        throw new Error(`un rango que lo abarca todo enseña ${ahora} y sin filtro había ${total}`)
      }

      // Y un atajo relativo acota: «Última hora» no puede enseñar más que todo.
      await app.evalua(abreFecha)
      const eligeHora = `(() => {
        const b = [...document.querySelectorAll('[role=dialog] .atajos .chip')].find((b) => b.textContent.trim() === 'Última hora')
        if (!b) return false
        b.click()
        return true
      })()`
      if (!(await app.evalua(espera(eligeHora, 5)))) throw new Error('el panel de fecha no ofrece «Última hora»')
      await app.evalua(espera('true', 1))
      const hora = await app.evalua(`document.querySelectorAll('.grid > li.card').length`)
      if (hora > total) throw new Error(`«Última hora» enseña ${hora} y sin filtro había ${total}`)
    } finally {
      // Quitar el filtro para no dejar la galería acotada a los casos siguientes.
      await app.evalua(`[...document.querySelectorAll('.filters button')]
        .find((b) => b.textContent.trim() === 'Quitar filtros')?.click()`)
      await app.evalua(espera(`document.querySelector('.filters button[title="Solo las capturas de un periodo"]')?.textContent.trim() === 'Fecha'`, 5))
    }
  },
)

prueba(
  'la barra de filtros no crece con el número de etiquetas ni de espacios',
  'HU-31/26: el filtro es un desplegable de tamaño fijo, no una fila de chips',
  async (app) => {
    // El defecto reportado: «las etiquetas y los álbumes se van agregando en la
    // misma ventana…» —hoy los álbumes son espacios de trabajo, y vale igual—:
    // «la interfaz se va llenando y no es escalable». Lo que se
    // comprueba es la propiedad que lo arregla: los botones de la barra son un
    // número fijo, no uno por dato.
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    await app.evalua(espera('true', 1))

    const conteo = JSON.parse(
      await app.evalua(`(() => {
        const barras = [...document.querySelectorAll('.filters')]
        let botones = 0
        for (const barra of barras) {
          for (const b of barra.children) {
            if (b.tagName === 'BUTTON') botones += 1
            if (b.classList.contains('menu')) botones += 1
          }
        }
        return JSON.stringify({
          desplegables: document.querySelectorAll('.filters .menu').length,
          botonesEnBarra: botones,
        })
      })()`),
    )

    // Los desplegables son a lo sumo tres —fecha, etiqueta y mover a— y los
    // dos últimos aparecen solo si hay datos o selección. Lo que no puede pasar
    // es que haya decenas.
    if (conteo.desplegables > 3) {
      throw new Error(
        `la barra tiene ${conteo.desplegables} desplegables; deberían ser como mucho 3 ` +
          '(fecha, etiqueta, mover a)',
      )
    }

    // Y ninguna etiqueta o espacio debe estar suelto en la barra como chip con
    // contador: si el desplegable funciona, viven dentro de su panel.
    const chipsSueltos = await app.evalua(
      `[...document.querySelectorAll('.filters > button.chip')]
        .filter((b) => b.querySelector('.count') !== null).length`,
    )
    if (chipsSueltos > 0) {
      throw new Error(
        `hay ${chipsSueltos} chips con contador sueltos en la barra: las etiquetas o ` +
          'los espacios se están pintando en fila otra vez',
      )
    }
  },
)

prueba(
  'la marca de agua se puede encender y sale en la captura',
  'HU-32: el logo elegido se estampa en cada captura',
  async (app) => {
    // Recorre lo que pidió el usuario: que la opción se pueda dejar encendida,
    // que el logo salga de los guardados, y que se note en la captura.
    //
    // El logo se deja en la carpeta de Snat desde fuera en vez de pasar por el
    // selector de archivos: ese diálogo es nativo y no se puede conducir. Lo
    // que sí se comprueba de verdad es lo que va después, que es donde estaba
    // el trabajo.
    const { writeFileSync, mkdirSync, rmSync } = await import('node:fs')
    const { join } = await import('node:path')

    const carpeta = join(process.env.APPDATA ?? '', 'snat', 'logos')
    mkdirSync(carpeta, { recursive: true })
    const nombre = `prueba-marca-${Date.now()}.png`
    // Un cuadrado azul opaco: se distingue de cualquier escritorio.
    writeFileSync(join(carpeta, nombre), Buffer.from(PNG_AZUL_16, 'base64'))

    // La marca del usuario, entera y **antes de tocar nada**.
    //
    // Esta prueba cambia el estilo y la opacidad para poder medir, y hasta ahora
    // solo devolvía `enabled` a su sitio. El resto se quedaba puesto: la
    // configuración terminaba con el estilo a color al 70 %, que no es lo que el
    // usuario tenía. No fue inofensivo —una tanda dejó ese estilo y lo que vino
    // después se aplicó con él—, así que se guarda el objeto completo y se
    // devuelve tal cual, sin ir campo por campo: campo por campo es exactamente
    // como se olvidaron los tres que faltaban.
    const marcaOriginal = await app.evalua(`(async () => {
      try {
        const c = await window.__TAURI_INTERNALS__.invoke('get_config', {})
        return JSON.stringify(c.watermark)
      } catch { return null }
    })()`)

    let antes = null
    try {
      // Salir de Ajustes y volver, para que el panel se vuelva a montar.
      //
      // La lista de logos se lee al montarse, y pulsar la pestaña que ya está
      // activa no remonta nada: la lista se quedaría como estaba y el logo
      // recién dejado no aparecería. `alInicio` ya cerró el editor, que si no
      // taparía la aplicación entera y dejaría esta prueba midiendo otra
      // pantalla —cosa que pasó—.
      await app.evalua(ve('Capturar'))
      await app.evalua(espera("document.querySelector('.settings') === null", 10))

      if (!(await app.evalua(ve('Ajustes')))) throw new Error('no hay pestaña Ajustes')
      if (!(await app.evalua(espera("document.querySelector('.logos') !== null", 15))))
        throw new Error('no se abrió el panel de Ajustes')

      // El logo recién dejado tiene que aparecer entre los guardados.
      const salio = await app.evalua(
        espera(
          `[...document.querySelectorAll('.logos img')].some((i) => (i.alt ?? '') === ${JSON.stringify(nombre)})`,
          20,
        ),
      )
      if (!salio) {
        const cuantos = await app.evalua("document.querySelectorAll('.logos img').length")
        throw new Error(`el logo dejado en la carpeta no salió en Ajustes (hay ${cuantos})`)
      }

      // El logo tiene que **verse**, no solo estar en el DOM.
      //
      // Aquí estaba el defecto: la carpeta de logos no estaba en el ámbito del
      // protocolo `asset:`, así que el WebView se negaba a cargar la imagen y
      // los ajustes enseñaban el icono de imagen rota. Y eso no falla de forma
      // visible —no hay excepción ni error en consola—, así que una prueba que
      // solo mire si el `<img>` existe pasa con el defecto delante.
      const pintado = await app.evalua(
        espera(
          `(() => {
            const img = [...document.querySelectorAll('.logos img')]
              .find((i) => (i.alt ?? '') === ${JSON.stringify(nombre)})
            return img?.complete === true && img.naturalWidth > 0
          })()`,
          15,
        ),
      )
      if (!pintado) {
        throw new Error(
          'el logo aparece en la lista pero el WebView no llegó a cargarlo: ' +
            'seguramente su carpeta no está en el ámbito del protocolo asset:',
        )
      }

      // Elegirlo, y **esperar a que la elección se vea** antes de encender.
      //
      // Los dos cambios pasan por la misma configuración, y cada uno la copia
      // tal como la tiene el componente en ese momento. Encadenarlos sin
      // esperar hace que el segundo escriba encima con el logo anterior: se
      // enciende la marca apuntando a un logo viejo. Un humano tarda lo
      // suficiente; una prueba, no.
      await app.evalua(`(() => {
        const img = [...document.querySelectorAll('.logos img')]
          .find((i) => (i.alt ?? '') === ${JSON.stringify(nombre)})
        img.closest('button').click()
        return true
      })()`)

      const elegido = await app.evalua(
        espera(
          `(() => {
            const img = [...document.querySelectorAll('.logos img')]
              .find((i) => (i.alt ?? '') === ${JSON.stringify(nombre)})
            return img?.closest('.logo')?.classList.contains('chosen') === true
          })()`,
          10,
        ),
      )
      if (!elegido) throw new Error('el logo no quedó marcado como elegido')

      const encendida = await app.evalua(`(() => {
        const casilla = [...document.querySelectorAll('.check')]
          .find((l) => l.textContent.includes('Estampar el logo'))?.querySelector('input')
        if (!casilla) return false
        if (!casilla.checked) casilla.click()
        return true
      })()`)
      if (!encendida) throw new Error('no se encontró la casilla de la marca de agua')

      // Esperar a que **el backend** lo confirme, no a que la casilla se vea
      // marcada.
      //
      // Guardar la configuración asigna el valor en la interfaz y *luego* lo
      // manda. La casilla se pinta marcada al instante, pero la captura la hace
      // el backend con la configuración que él tiene: mirar solo la casilla
      // hacía que la prueba capturara antes de que la marca estuviera activa, y
      // fallara una de cada dos veces sin motivo aparente.
      // Con su propia espera y no con `espera`: aquella evalúa `if (expresión)`,
      // y una promesa siempre es cierta, así que daría por buena la primera
      // vuelta sin haber preguntado nada.
      const activa = await app.evalua(`(async () => {
        for (let i = 0; i < 60; i++) {
          try {
            const c = await window.__TAURI_INTERNALS__.invoke('get_config', {})
            if (c.watermark.enabled === true && c.watermark.logo === ${JSON.stringify(nombre)}) {
              return true
            }
          } catch {}
          await new Promise((r) => setTimeout(r, 250))
        }
        return false
      })()`)
      if (!activa) {
        const tiene = await app.evalua(
          `(async () => JSON.stringify(
            (await window.__TAURI_INTERNALS__.invoke('get_config', {})).watermark,
          ))()`,
        )
        throw new Error(`el backend no adoptó la marca de agua; tiene ${tiene}`)
      }

      // El estilo **a color**, que es el que esta prueba sabe medir.
      //
      // Lo que viene después cuenta píxeles azules en la esquina, y el estilo
      // por defecto —el discreto— pasa el logo a gris a propósito: sobre un
      // escritorio gris no queda nada que contar. Medir el estilo con color no
      // deja el discreto sin cubrir: de eso se encargan las pruebas de
      // `watermark`, que comprueban justamente que los tres canales salen
      // iguales.
      const conColor = await app.evalua(`(async () => {
        for (let i = 0; i < 40; i++) {
          try {
            const c = await window.__TAURI_INTERNALS__.invoke('get_config', {})
            if (c.watermark.style === 'logo' && c.watermark.opacity >= 60) return true
            await window.__TAURI_INTERNALS__.invoke('save_config', {
              config: { ...c, watermark: { ...c.watermark, style: 'logo', opacity: 70 } },
            })
          } catch {}
          await new Promise((r) => setTimeout(r, 250))
        }
        return false
      })()`)
      if (!conColor) throw new Error('el backend no adoptó el estilo con color de la marca')

      // Capturar y mirar la esquina donde va la marca.
      //
      // Se comprueba que el logo siga en su sitio justo antes: si faltara, el
      // fallo hablaría de píxeles cuando lo que pasa es que no hay logo.
      const { existsSync } = await import('node:fs')
      if (!existsSync(join(carpeta, nombre))) {
        throw new Error(`el logo desapareció de ${carpeta} antes de capturar`)
      }

      if (!(await app.evalua(ve('Capturar')))) throw new Error('no hay pestaña Capturar')

      // Qué vista previa hay **antes**, para saber cuándo llega la nueva.
      //
      // Esperar a que exista un `.preview img` no sirve: si quedó una captura
      // anterior en pantalla, la condición ya se cumple y se acaba mirando los
      // píxeles de la imagen vieja —sin marca— y culpando al estampado.
      const previa = await app.evalua(
        "document.querySelector('.preview img')?.getAttribute('src') ?? ''",
      )

      await app.evalua(pulsa('Capturar '))
      if (
        !(await app.evalua(
          espera(
            `(document.querySelector('.preview img')?.getAttribute('src') ?? '') !== ${JSON.stringify(previa)}`,
            25,
          ),
        ))
      ) {
        throw new Error('la vista previa no cambió: la captura no llegó a hacerse')
      }

      // Leer los píxeles de la esquina inferior derecha de la vista previa.
      // Es la comprobación que de verdad importa: que el logo esté en la
      // imagen, no que un ajuste diga que sí.
      antes = JSON.parse(
        await app.evalua(`(async () => {
          const vista = document.querySelector('.preview img')
          if (!vista) return JSON.stringify({ error: 'no hay vista previa' })

          // Se recarga con \`crossOrigin\` en vez de leer el <img> de la página.
          //
          // La vista previa llega por el protocolo \`asset:\`, que es otro
          // origen: dibujar ese <img> en un lienzo lo deja «contaminado» y
          // \`getImageData\` lanza un SecurityError. Es el mismo motivo por el que
          // el editor pone \`crossOrigin = 'anonymous'\` antes de asignar \`src\`.
          const img = new Image()
          img.crossOrigin = 'anonymous'
          const cargada = new Promise((listo, falla) => {
            img.onload = listo
            img.onerror = () => falla(new Error('no se pudo recargar la vista previa'))
          })
          img.src = vista.src
          await cargada

          const lienzo = document.createElement('canvas')
          lienzo.width = img.naturalWidth
          lienzo.height = img.naturalHeight
          const ctx = lienzo.getContext('2d')
          ctx.drawImage(img, 0, 0)

          // Se busca el azul en el cuarto inferior derecho, no en un píxel
          // calculado a mano. Repetir aquí la aritmética de la colocación haría
          // que la prueba pasara por acompañar al código en vez de por
          // comprobarlo, y bastaría un redondeo distinto para fallar sin que
          // nada estuviera roto.
          let azules = 0
          let muestra = null
          for (let x = Math.floor(img.naturalWidth * 0.75); x < img.naturalWidth; x += 4) {
            for (let y = Math.floor(img.naturalHeight * 0.75); y < img.naturalHeight; y += 4) {
              const [r, g, b] = ctx.getImageData(x, y, 1, 1).data
              if (b > r + 30 && b > g + 30) {
                azules += 1
                muestra ??= { x, y, r, g, b }
              }
            }
          }
          return JSON.stringify({ azules, muestra, ancho: img.naturalWidth })
        })()`),
      )
      if (antes.error) throw new Error(antes.error)

      // El logo es azul puro al 70 %: en su esquina tiene que haber un montón de
      // píxeles donde el azul domine. Un umbral generoso porque el escritorio
      // real puede traer algo azulado suelto, pero no cientos seguidos.
      if (antes.azules < 100) {
        throw new Error(
          `la esquina no lleva la marca: solo ${antes.azules} píxeles azules ` +
            `en el cuarto inferior derecho de una captura de ${antes.ancho} px`,
        )
      }

      // Y ahora la otra mitad, que es la que importa para la integridad: **el
      // archivo guardado no lleva la marca**.
      //
      // La marca es una opción que se enciende y se apaga, así que no puede
      // quedarse dentro del archivo: apagarla no la quitaría de lo ya guardado.
      // Esto no es hipotético —hubo 599 capturas marcadas sin vuelta atrás— y
      // por eso la comprobación vive aquí, donde se mira el archivo de verdad.
      //
      // Se llega a él por `edit_capture`, que copia la captura guardada a la
      // carpeta de vistas previas para que el WebView pueda leerla. Es el mismo
      // camino que usa «Anotar», así que se mira exactamente lo que hay en
      // disco.
      const enDisco = JSON.parse(
        await app.evalua(`(async () => {
          try {
            const recientes = await window.__TAURI_INTERNALS__.invoke('search_library', {
              query: { limit: 1 },
            })
            const ultima = recientes[0]
            if (!ultima) return JSON.stringify({ error: 'la biblioteca no devolvió ninguna captura' })

            const copia = await window.__TAURI_INTERNALS__.invoke('edit_capture', { id: ultima.id })
            const img = new Image()
            img.crossOrigin = 'anonymous'
            const cargada = new Promise((ok, mal) => {
              img.onload = ok
              img.onerror = () => mal(new Error('no se pudo leer el archivo guardado'))
            })
            img.src = window.__TAURI_INTERNALS__.convertFileSrc(copia.previewPath)
            await cargada

            const lienzo = document.createElement('canvas')
            lienzo.width = img.naturalWidth
            lienzo.height = img.naturalHeight
            const ctx = lienzo.getContext('2d')
            ctx.drawImage(img, 0, 0)

            let azules = 0
            for (let x = Math.floor(img.naturalWidth * 0.75); x < img.naturalWidth; x += 4) {
              for (let y = Math.floor(img.naturalHeight * 0.75); y < img.naturalHeight; y += 4) {
                const [r, g, b] = ctx.getImageData(x, y, 1, 1).data
                if (b > r + 30 && b > g + 30) azules += 1
              }
            }
            return JSON.stringify({ azules, ruta: ultima.path })
          } catch (e) {
            return JSON.stringify({ error: String(e) })
          }
        })()`),
      )
      if (enDisco.error) throw new Error(`no se pudo mirar el archivo guardado: ${enDisco.error}`)

      // Se **comparan** las dos, en vez de mirar el archivo contra un número.
      //
      // Un umbral fijo no vale aquí: el escritorio real trae sus propios azules
      // —texto en cian, iconos, la barra de tareas— y en la primera versión de
      // esta comprobación 274 píxeles de fondo hicieron fallar una captura que
      // estaba perfectamente limpia. Lo que distingue de verdad no es cuántos
      // azules hay, sino que la vista previa tenga muchos más que el archivo:
      // esa diferencia solo la puede poner la marca.
      if (enDisco.azules * 3 >= antes.azules) {
        throw new Error(
          `el archivo guardado parece llevar la marca dentro: ${enDisco.azules} píxeles azules ` +
            `frente a ${antes.azules} de la vista previa. La marca tiene que ser una capa, ` +
            `no una modificación. Archivo: ${enDisco.ruta}`,
        )
      }
    } finally {
      // Dejar la configuración **del usuario** como estaba.
      //
      // Se borra el logo con `remove_logo` y no borrando el archivo a secas: ese
      // comando es el que además limpia la elección de la configuración. Hacerlo
      // a mano dejaba `watermark.logo` apuntando a un archivo de prueba que ya
      // no existe, y en cada captura se escribía un aviso en el registro del
      // usuario por culpa de esta prueba.
      await app.evalua(`(async () => {
        try {
          const c = await window.__TAURI_INTERNALS__.invoke('get_config', {})
          // La marca entera como estaba, y si no se pudo leer, al menos apagada:
          // dejarla encendida apuntando a un logo que se va a borrar es peor.
          const original = ${JSON.stringify(marcaOriginal)}
          const marca = original === null
            ? { ...c.watermark, enabled: false }
            : JSON.parse(original)

          await window.__TAURI_INTERNALS__.invoke('save_config', {
            config: { ...c, watermark: marca },
          })
          await window.__TAURI_INTERNALS__.invoke('remove_logo', { name: ${JSON.stringify(nombre)} })
        } catch {}
        return true
      })()`)

      // Por si el comando no llegó a borrarlo, que no quede el archivo suelto.
      rmSync(join(carpeta, nombre), { force: true })
      await app.evalua(ve('Capturar'))
    }
  },
)

prueba(
  'se puede anotar una captura de la biblioteca',
  'HU-15: las anotaciones se aplican sobre una captura',
  async (app) => {
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    await app.evalua(espera("document.querySelectorAll('.grid > li.card').length > 0"))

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
  'poner marcas numeradas no deja tiradores encima',
  'HU-16: las marcas de paso se ponen de un clic',
  async (app) => {
    // Lo reportado: al poner la primera marca salía un recuadro pequeño encima,
    // y al poner la segunda el recuadro saltaba a esa y la primera volvía a
    // verse normal. Era el transformador de selección, porque la marca quedaba
    // seleccionada al colocarse.
    //
    // Se comprueba con **dos** marcas y no con una: con una sola no se
    // distingue «no se selecciona» de «se selecciona y no se ve», y era
    // justamente al poner la segunda cuando el usuario notaba el salto.
    const caja = await abreElEditor(app)

    await eligeHerramienta(app, 'Paso')

    for (const desplazamiento of [0, 120]) {
      await pulsaEn(app, {
        x: caja.x + Math.round(caja.w * 0.35) + desplazamiento,
        y: caja.y + Math.round(caja.h * 0.4),
      })
      await app.evalua(espera('true', 1))
    }

    const estado = JSON.parse(
      await app.evalua(`(() => {
        const escenario = ${VIVO}
        if (!escenario) return JSON.stringify({ error: 'no hay escenario vivo' })

        const marcas = escenario
          .getLayers()[0]
          .getChildren()
          .filter((n) => n.name() === 'annotation').length

        // El transformador existe siempre; lo que importa es a cuántos nodos
        // está enganchado. Cero significa que no hay nada seleccionado.
        const transformador = escenario.find('Transformer')[0]
        return JSON.stringify({
          marcas,
          seleccionados: transformador ? transformador.nodes().length : 0,
        })
      })()`),
    )
    if (estado.error) throw new Error(estado.error)

    if (estado.marcas < 2) {
      throw new Error(`se esperaban dos marcas y hay ${estado.marcas}`)
    }
    if (estado.seleccionados !== 0) {
      throw new Error(
        `poner una marca la deja seleccionada (${estado.seleccionados} nodos con tiradores): ` +
          'sale un recuadro encima que el usuario no ha pedido',
      )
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
    if (!dibujada) throw new Error(await porQueNoHayFigura(app))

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
    if (!dibujada) throw new Error(await porQueNoHayFigura(app))

    // Seleccionarla para que salgan los tiradores.
    await eligeHerramienta(app, 'Seleccionar')
    const centro = {
      x: caja.x + Math.round(caja.w * 0.42),
      y: caja.y + Math.round(caja.h * 0.45),
      button: 'left',
      clickCount: 1,
    }
    await pulsaEn(app, centro)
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
    await pulsaEn(app, punto)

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

prueba(
  'copiar en el editor copia y no cierra el editor',
  'HU-15: copiar la anotación al portapapeles es un paso, no el final',
  async (app) => {
    // Lo reportado: al pulsar «Copiar» en Anotar, la aplicación volvía al menú
    // principal en vez de copiar y dejar seguir. Copiar es intermedio —copiar,
    // pegar en un chat, seguir marcando— y no debe terminar la edición.
    const caja = await abreElEditor(app)

    // Dibujar algo, para comprobar luego que sigue estando: si el editor se
    // recargara o aplanara al copiar, la anotación desaparecería como objeto.
    await eligeHerramienta(app, 'Rectángulo')
    await arrastra(
      app,
      { x: caja.x + Math.round(caja.w * 0.3), y: caja.y + Math.round(caja.h * 0.3) },
      { x: caja.x + Math.round(caja.w * 0.55), y: caja.y + Math.round(caja.h * 0.6) },
    )
    await app.evalua(espera('true', 1))

    const cuenta = `(() => {
      const e = ${VIVO}
      if (!e) return -1
      return e.getLayers()[0].getChildren().filter((n) => n.name() === 'annotation').length
    })()`
    const antes = await app.evalua(cuenta)
    if (antes < 1) throw new Error('no se pudo dibujar nada que copiar')

    // Pulsar el que copia lo anotado.
    //
    // Desde la HU-34 son dos —«Copiar original» y «Copiar editado»— y este caso
    // va del segundo: el que se lleva al portapapeles lo dibujado. Buscaba un
    // botón llamado solo «Copiar», que dejó de existir con esa historia.
    const pulsado = await app.evalua(`(() => {
      const b = [...document.querySelectorAll('button')]
        .find((x) => x.textContent.trim() === 'Copiar editado')
      if (!b) return false
      b.click()
      return true
    })()`)
    if (!pulsado) throw new Error('no hay botón «Copiar editado» en el editor')

    // 1. El editor **sigue abierto**: es lo que fallaba.
    await app.evalua(espera('true', 1))
    if (!(await app.evalua(`document.querySelector('.konvajs-content') !== null`))) {
      throw new Error('copiar cerró el editor y volvió al menú; debería seguir anotando')
    }

    // 2. Las anotaciones siguen ahí como objetos, no aplanadas.
    const despues = await app.evalua(cuenta)
    if (despues < antes) {
      throw new Error(`copiar perdió anotaciones: había ${antes} y quedan ${despues}`)
    }

    // 3. Sale el aviso de que se copió. El aviso solo aparece cuando el backend
    //    devuelve `copiedToClipboard: true`, así que es señal de que copió de
    //    verdad —sin tener que leer el portapapeles del sistema, que pide
    //    permiso y desde aquí colgaría—.
    if (!(await app.evalua(espera(`document.querySelector('.copiado') !== null`, 5)))) {
      throw new Error('no salió el aviso de copiado: la copia no llegó a hacerse')
    }
  },
)

prueba(
  'se puede copiar una captura desde la biblioteca',
  'HU-30: copiar al portapapeles a demanda, no solo automático',
  async (app) => {
    // Pedido: en el detalle que se despliega al abrir una captura en la
    // biblioteca faltaba el botón de copiar. Se comprueba que está y que copia.
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li.card').length > 0"))))
      throw new Error('la biblioteca salió vacía; haz alguna captura antes')

    // Abrir el detalle de la primera captura.
    await app.evalua(`(() => {
      document.querySelector('.grid > li.card .shot').click()
      return true
    })()`)
    if (!(await app.evalua(espera("document.querySelector('.detail') !== null", 5))))
      throw new Error('el panel de detalle no se abrió')

    // El botón de copiar tiene que estar en el detalle.
    //
    // «Copiar original» desde la HU-34: es la captura tal como se tomó, que es
    // de lo que habla esta historia. Antes se buscaba un botón llamado solo
    // «Copiar», que ya no existe.
    const boton = `[...document.querySelectorAll('.detail button')]
      .find((b) => b.textContent.trim() === 'Copiar original')`
    if (!(await app.evalua(`${boton} !== undefined`)))
      throw new Error('falta el botón «Copiar original» en el detalle de la biblioteca')

    await app.evalua(`(${boton}).click()`)

    // Sale la confirmación «Copiada»; solo aparece si el backend copió.
    if (!(await app.evalua(espera(`document.querySelector('.copiado-aviso') !== null`, 5))))
      throw new Error('no salió el aviso de copiada: la copia no llegó a hacerse')
  },
)

prueba(
  'una nota se puede agrandar arrastrando su tirador',
  'HU-15: texto sobre la captura',
  async (app) => {
    // Reportado: «al anotar, asignar texto, no puedo cambiar de tamaño ni el
    // texto ni los iconos, solo moverlos».
    //
    // El motivo estaba escrito en el código: el texto se cambiaba de tamaño
    // «desde la barra». Pero ese control nunca existió, así que el cuerpo se
    // quedaba en el 24 por defecto y no había forma de tocarlo.
    const caja = await abreElEditor(app)

    await eligeHerramienta(app, 'Texto')
    const punto = { x: caja.x + 200, y: caja.y + 120, button: 'left', clickCount: 1 }
    await pulsaEn(app, punto)

    if (!(await app.evalua(espera("document.querySelector('input.typing') !== null", 5))))
      throw new Error('no apareció el campo para escribir')

    // Con reintento, como el caso de al lado: entre enfocar y teclear se cuela
    // cualquier cosa, el texto va a parar a otro sitio y el campo se queda
    // vacío. Sin esto, esta prueba fallaba con «no hay ninguna anotación», que
    // habla de la carrera y no de lo que se está comprobando.
    let escrito = ''
    for (let intento = 0; intento < 3 && escrito !== 'Grande'; intento++) {
      await app.evalua(`document.querySelector('input.typing')?.focus()`)
      await app.escribe('Grande')
      escrito = await app.evalua(`document.querySelector('input.typing')?.value ?? ''`)
    }
    if (escrito !== 'Grande') throw new Error(`se escribió «${escrito}» en vez de «Grande»`)

    await app.tecla({ key: 'Enter', windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 })
    await app.evalua(espera("document.querySelector('input.typing') === null", 5))

    // Y esperar a que la nota exista de verdad antes de medirla.
    if (!(await app.evalua(espera(`!JSON.parse(${cuerpoDeLetra}).error`, 5)))) {
      throw new Error('la nota no llegó a dibujarse en el lienzo')
    }

    const antes = JSON.parse(await app.evalua(cuerpoDeLetra))
    if (antes.error) throw new Error(`no se puede medir la nota: ${antes.error}`)

    // Seleccionarla **pulsando sobre el texto**, no en el punto donde se hizo
    // clic para crearla.
    //
    // Son dos sitios distintos: la nota se dibuja con su esquina superior
    // izquierda en el punto del clic, así que ese punto cae justo en el borde de
    // su caja, y la detección de impactos de Konva no lo cuenta. Medido: en la
    // esquina exacta `getIntersection` devuelve nada y en el centro devuelve la
    // anotación, de modo que el caso fallaba con «no hay nada seleccionado»
    // hablando de la aplicación cuando el problema era dónde pulsaba.
    //
    // El centro se calcula del `getClientRect` del nodo, que ya viene en píxeles
    // del escenario —no hay que volver a escalarlo—, así que esto funciona con
    // cualquier cuerpo de letra y con cualquier ajuste a la ventana.
    await eligeHerramienta(app, 'Seleccionar')
    const sobreLaNota = JSON.parse(
      await app.evalua(`(() => {
        const e = ${VIVO}
        const n = e.getLayers()[0].getChildren().filter((x) => x.name() === 'annotation').pop()
        if (!n) return JSON.stringify({ error: 'no hay nota que pulsar' })
        const c = e.container().getBoundingClientRect()
        const r = n.getClientRect()
        return JSON.stringify({
          x: Math.round(c.left + r.x + r.width / 2),
          y: Math.round(c.top + r.y + r.height / 2),
        })
      })()`),
    )
    if (sobreLaNota.error) throw new Error(sobreLaNota.error)

    await pulsaEn(app, sobreLaNota)
    await app.evalua(espera('true', 1))

    const tirador = JSON.parse(await app.evalua(tiradorEsquina))
    if (tirador.error) {
      throw new Error(`la nota no ofrece tiradores: ${tirador.error}`)
    }

    await arrastra(app, { x: tirador.x, y: tirador.y }, { x: tirador.x + 120, y: tirador.y + 120 })

    const despues = JSON.parse(await app.evalua(cuerpoDeLetra))
    if (despues.error) throw new Error(`no se puede medir la nota: ${despues.error}`)
    if (despues.cuerpo <= antes.cuerpo) {
      throw new Error(
        `arrastrar el tirador no agrandó la letra: sigue en ${antes.cuerpo} px`,
      )
    }
  },
)

/**
 * Cierra el lápiz de pantalla si quedó abierto. Es inofensivo si no lo está.
 *
 * Hace falta entre casos por lo mismo que `cierraElOverlay`: las dos ventanas
 * del lápiz van siempre encima y la del trazo ocupa el escritorio entero, así
 * que una olvidada se queda con los clics y **todos los casos siguientes
 * fallarían** por algo que no es un defecto de la aplicación.
 */
async function cierraElLapiz(app) {
  try {
    await app.evalua(`window.__TAURI_INTERNALS__.invoke('set_screen_drawing', { drawing: false })`)
  } catch {
    // Si no hay lápiz abierto el backend contesta que no toca; da igual.
  }
  try {
    await app.evalua(`window.__TAURI_INTERNALS__.invoke('close_screen_draw', {})`)
  } catch {
    // Igual: cerrar lo que ya está cerrado no es un fallo.
  }
}

/**
 * Las ventanas del lápiz, cada una con sus mandos, por su papel.
 *
 * Espera a que estén las dos. La segunda tarda en aparecer en el depurador
 * —es un WebView2 nuevo— y cuánto tarda depende de lo cargada que esté la
 * máquina: mirar una sola vez tras una pausa fija de 1,5 s daba un fallo que no
 * habla de la aplicación. Se vio exactamente así, con el caso pasando al
 * ejecutarlo solo y fallando al final de la tanda completa.
 */
async function ventanasDelLapiz(puerto, segundos = 15) {
  const porPapel = {}

  for (let intento = 0; intento * 0.25 < segundos; intento++) {
    const paginas = (await objetivosDe(puerto)).filter(
      (t) => t.type === 'page' && (t.url ?? '').includes('draw.html'),
    )

    for (const pagina of paginas) {
      const sesion = await mandosDe(pagina)
      const papel = await sesion.evalua(`document.body.dataset.role`)
      // Una ventana cuyo papel ya se tiene, o que todavía no lo dice porque su
      // documento no ha llegado, se suelta y se vuelve a mirar.
      if ((papel === 'canvas' || papel === 'tools') && porPapel[papel] === undefined) {
        porPapel[papel] = sesion
      } else {
        sesion.cierra()
      }
    }

    if (porPapel.canvas !== undefined && porPapel.tools !== undefined) break
    await new Promise((listo) => setTimeout(listo, 250))
  }

  return porPapel
}

/**
 * Lo que solo Win32 puede contestar sobre las ventanas del lápiz.
 *
 * Devuelve, por ventana, si lleva `WS_EX_NOACTIVATE` y su sitio en el z-order
 * real del sistema. No hay forma de preguntarlo desde la página: son propiedades
 * de la ventana, no del documento, y son justo donde estaba el defecto.
 */
async function estilosDelLapiz() {
  const { execFileSync } = await import('node:child_process')
  const guion = `
    Add-Type -TypeDefinition @'
    using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
    public class V {
      public delegate bool P(IntPtr h, IntPtr p);
      [DllImport("user32.dll")] public static extern bool EnumWindows(P cb, IntPtr p);
      [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
      [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
      [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int i);
      [StructLayout(LayoutKind.Sequential)] public struct RECT { public int left, top, right, bottom; }
      [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
      [DllImport("user32.dll")] public static extern IntPtr GetTopWindow(IntPtr h);
      [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint c);
      public static List<IntPtr> Todas() { var l = new List<IntPtr>(); EnumWindows((h,p) => { l.Add(h); return true; }, IntPtr.Zero); return l; }
      public static List<IntPtr> Z() { var l = new List<IntPtr>(); IntPtr h = GetTopWindow(IntPtr.Zero); while (h != IntPtr.Zero) { l.Add(h); h = GetWindow(h, 2); } return l; }
    }
'@
    $z = [V]::Z()
    $r = @()
    foreach ($h in [V]::Todas()) {
      if (-not [V]::IsWindowVisible($h)) { continue }
      $sb = New-Object System.Text.StringBuilder 512
      [void][V]::GetWindowTextW($h, $sb, 512)
      if ($sb.ToString() -notlike '*piz de pantalla de Snat*') { continue }
      $c = New-Object V+RECT
      [void][V]::GetWindowRect($h, [ref]$c)
      $ex = [int64][V]::GetWindowLongPtrW($h, -20)
      $r += [pscustomobject]@{
        ancho = $c.right - $c.left
        alto = $c.bottom - $c.top
        noactivate = (($ex -band 0x08000000) -ne 0)
        z = $z.IndexOf($h)
      }
    }
    ConvertTo-Json -InputObject @($r) -Compress
  `
  const salida = execFileSync(
    'powershell',
    ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', guion],
    { encoding: 'utf8', timeout: 30000 },
  )
  return JSON.parse(salida.trim())
}

prueba(
  'del lápiz de pantalla se puede salir',
  'HU-13: dibujar sobre la pantalla sin bloquear el escritorio',
  async (app) => {
    // El defecto que cierra: una vez puesto a dibujar, ni «Salir» ni Esc
    // respondían, y como el lápiz no tiene atajo global ni entrada en la bandeja,
    // la única salida era matar el proceso.
    //
    // Las dos ventanas van siempre encima. Al pulsar para dibujar, Windows
    // **activaba** la del trazo y al activarla la subía por encima de la barra de
    // mandos; desde ahí la barra quedaba debajo de algo que ocupa la pantalla
    // entera y se queda con los clics. La corrección es que la ventana del trazo
    // no sea activable, y eso no se puede comprobar desde la página: se pregunta
    // a Win32.
    try {
      await app.evalua(`window.__TAURI_INTERNALS__.invoke('open_screen_draw', {})`)

      // Sin pausa fija: esperar es trabajo de `ventanasDelLapiz`, que mira
      // hasta que las dos ventanas están.
      const { canvas, tools } = await ventanasDelLapiz(PUERTO)
      try {
        if (!canvas || !tools) {
          throw new Error(
            `se esperaban las dos ventanas del lápiz; encontradas: ${[canvas && 'trazo', tools && 'mandos'].filter(Boolean).join(', ') || 'ninguna'}`,
          )
        }

        // --- La barra tiene que enseñar «Salir» entero.
        //
        // Vive en una ventana de ancho fijo que recorta lo que no cabe, y en una
        // fila lo que no cabe es lo último: el botón de salir. Pasó al ponerle
        // iconos a «Borrar» y «Salir».
        const barra = JSON.parse(
          await tools.evalua(`(() => {
            const caja = document.querySelector('.tools')
            const salir = [...document.querySelectorAll('button')]
              .find((b) => b.textContent.trim() === 'Salir')
            const fuera = caja.getBoundingClientRect()
            const dentro = salir?.getBoundingClientRect() ?? null
            return JSON.stringify({
              desborda: caja.scrollWidth - caja.clientWidth,
              salirAncho: dentro?.width ?? 0,
              salirDerecha: dentro?.right ?? null,
              barraDerecha: fuera.right,
            })
          })()`),
        )

        if (barra.salirAncho === 0) throw new Error('no hay botón «Salir» en la barra')
        if (barra.desborda > 0) {
          throw new Error(
            `la barra recorta ${barra.desborda} px de su contenido: lo que se pierde es «Salir»`,
          )
        }
        if (barra.salirDerecha > barra.barraDerecha + 0.5) {
          throw new Error(
            `«Salir» se sale de la barra: acaba en ${barra.salirDerecha} y la barra en ${barra.barraDerecha}`,
          )
        }

        // --- El trazo no puede robar la activación ni subirse por encima.
        const ventanas = await estilosDelLapiz()
        if (ventanas.length !== 2) {
          throw new Error(`Win32 ve ${ventanas.length} ventanas del lápiz y debería ver 2`)
        }
        const [trazo, mandos] = [...ventanas].sort((a, b) => b.ancho * b.alto - a.ancho * a.alto)

        if (!trazo.noactivate) {
          throw new Error(
            'la ventana del trazo es activable: al pulsar para dibujar se subirá por ' +
              'encima de la barra de mandos y el lápiz se quedará sin salida',
          )
        }
        if (mandos.noactivate) {
          throw new Error('la barra de mandos no es activable: su Esc no recibiría el teclado')
        }
        if (mandos.z > trazo.z) {
          throw new Error(
            `la barra de mandos está por debajo del trazo en el z-order (mandos ${mandos.z}, trazo ${trazo.z}): sus botones no se pueden pulsar`,
          )
        }

        // --- Y encendido, el lienzo sigue recibiendo el ratón.
        //
        // Es el riesgo de la corrección: una ventana no activable que dejara de
        // recibir el ratón no dibujaría nada. Va con entrada sintética y no
        // moviendo el ratón de verdad, para no secuestrar el cursor de quien
        // corra la batería.
        await app.evalua(
          `window.__TAURI_INTERNALS__.invoke('set_screen_drawing', { drawing: true })`,
        )

        const zona = { x: 700, y: 400, w: 400, h: 220 }
        const cuenta = `(() => {
          const c = document.querySelector('canvas')
          const d = c.getContext('2d').getImageData(${zona.x}, ${zona.y}, ${zona.w}, ${zona.h}).data
          let n = 0
          for (let i = 3; i < d.length; i += 4) if (d[i] > 10) n++
          return n
        })()`

        const antes = await canvas.evalua(cuenta)
        await canvas.raton('mousePressed', { x: 760, y: 430, button: 'left', clickCount: 1 })
        for (let i = 1; i <= 8; i++) {
          await canvas.raton('mouseMoved', {
            x: 760 + i * 35,
            y: 430 + i * 17,
            button: 'left',
            buttons: 1,
          })
        }
        await canvas.raton('mouseReleased', { x: 1040, y: 566, button: 'left', clickCount: 1 })

        const despues = await canvas.evalua(cuenta)
        if (despues <= antes + 200) {
          throw new Error(
            `arrastrar sobre el lienzo no pintó nada: ${antes} px antes, ${despues} después`,
          )
        }
      } finally {
        canvas?.cierra()
        tools?.cierra()
      }

      // --- Cerrar el lápiz se lleva las dos ventanas.
      await cierraElLapiz(app)
      await new Promise((listo) => setTimeout(listo, 800))
      const quedan = (await objetivosDe(PUERTO)).filter((t) =>
        (t.url ?? '').includes('draw.html'),
      )
      if (quedan.length > 0) {
        throw new Error(`cerrar el lápiz dejó ${quedan.length} ventana(s) abiertas`)
      }
    } finally {
      // Un lápiz olvidado tapa el escritorio y haría fallar todo lo que venga
      // detrás por algo que no es un defecto.
      await cierraElLapiz(app)
    }
  },
)

prueba(
  'el recuadro de una marca numerada rodea al número',
  'HU-16: las marcas de paso se ponen de un clic',
  async (app) => {
    // Lo reportado: «los bordes para cambiar el tamaño de las marcas numeradas
    // no van acorde al tamaño del número, son muy pequeños».
    //
    // Konva saca los tiradores de `getSelfRect()`, y para una figura sin `width`
    // ni `height` devuelve cero. La marca se dibuja con `arc(0, 0, radio)`, así
    // que su recuadro medía 1×1 px en el centro del círculo: los tiradores
    // salían amontonados en un punto. Y como el editor descarta las cajas de
    // menos de 5 px, redimensionar desde ahí casi no respondía.
    //
    // Se mide el recuadro propio, en píxeles de la imagen, y no el del
    // transformador: ese va en coordenadas de pantalla y cambia con el ajuste a
    // la ventana, así que dependería del tamaño del monitor.
    const caja = await abreElEditor(app)

    await eligeHerramienta(app, 'Paso')
    const donde = { x: caja.x + Math.round(caja.w * 0.25), y: caja.y + Math.round(caja.h * 0.3) }
    await pulsaEn(app, donde)
    await app.evalua(espera('true', 1))

    await eligeHerramienta(app, 'Seleccionar')
    await pulsaEn(app, donde)
    await app.evalua(espera('true', 1))

    const medida = JSON.parse(
      await app.evalua(`(() => {
        const e = ${VIVO}
        if (!e) return JSON.stringify({ error: 'no hay escenario vivo' })
        const n = e.getLayers()[0].getChildren().filter((x) => x.name() === 'annotation')[0]
        if (!n) return JSON.stringify({ error: 'no se puso ninguna marca' })
        const t = e.find('Transformer')[0]
        const r = n.getSelfRect()
        return JSON.stringify({
          caja: { x: r.x, y: r.y, w: r.width, h: r.height },
          seleccionados: t ? t.nodes().length : 0,
        })
      })()`),
    )
    if (medida.error) throw new Error(medida.error)

    if (medida.seleccionados !== 1) {
      throw new Error(`pulsar la marca tenía que seleccionarla y hay ${medida.seleccionados} nodos con tiradores`)
    }

    // El círculo tiene de radio `max(10, cuerpo de letra)`, así que su caja mide
    // al menos 20. Lo que se vigila es que no vuelva a ser un punto.
    if (medida.caja.w < 20 || medida.caja.h < 20) {
      throw new Error(
        `el recuadro de la marca mide ${medida.caja.w}x${medida.caja.h}: los tiradores saldrían ` +
          'amontonados en el centro del número en vez de rodearlo',
      )
    }
    // Y que esté centrado en la marca, que es lo que dice su `at`.
    if (medida.caja.x !== -medida.caja.w / 2 || medida.caja.y !== -medida.caja.h / 2) {
      throw new Error(
        `el recuadro no está centrado en la marca: ${JSON.stringify(medida.caja)}`,
      )
    }

    // Y con ese recuadro, redimensionar responde.
    const tirador = JSON.parse(
      await app.evalua(`(() => {
        const e = ${VIVO}
        const a = e.find('Transformer')[0]?.findOne('.bottom-right')
        if (!a) return JSON.stringify({ error: 'la marca no ofrece tirador de esquina' })
        const p = a.getAbsolutePosition()
        const c = e.container().getBoundingClientRect()
        return JSON.stringify({ x: Math.round(c.left + p.x), y: Math.round(c.top + p.y) })
      })()`),
    )
    if (tirador.error) throw new Error(tirador.error)

    await arrastra(app, tirador, { x: tirador.x + 40, y: tirador.y + 40 })
    await app.evalua(espera('true', 1))

    const despues = await app.evalua(`(() => {
      const e = ${VIVO}
      const n = e.getLayers()[0].getChildren().filter((x) => x.name() === 'annotation')[0]
      return n.getSelfRect().width
    })()`)
    if (despues <= medida.caja.w) {
      throw new Error(
        `arrastrar el tirador no agrandó la marca: seguía en ${medida.caja.w} y quedó en ${despues}`,
      )
    }
  },
)

prueba(
  'la zona que amplía la lupa se puede redimensionar',
  'HU-38: la lupa amplía una zona de la captura',
  async (app) => {
    // Lo reportado, en tres entregas: «solo se me está permitiendo cambiar de
    // tamaño al segundo cuadro y no al cuadro donde está el zoom», «solo
    // aumenta todo el cuadro sin poder aumentar solo el ancho o el alto» y «el
    // borde no se actualiza [...] solo cuando dejo de presionar clic».
    //
    // Una lupa son dos recuadros pero un solo nodo de Konva: el nodo **es la
    // copia**, y la zona de origen se pinta dentro de su `sceneFunc`. El
    // transformador solo podía rodear la copia, así que la zona se elegía al
    // crear la lupa y no había vuelta atrás. Este caso cubre las tres cosas: que
    // la zona se pueda agarrar, que se estire por un solo eje y que el dibujo
    // vaya con el ratón y no espere a que se suelte.
    const caja = await abreElEditor(app)

    await eligeHerramienta(app, 'Lupa')
    const desde = { x: caja.x + Math.round(caja.w * 0.55), y: caja.y + Math.round(caja.h * 0.3) }
    const hasta = { x: caja.x + Math.round(caja.w * 0.65), y: caja.y + Math.round(caja.h * 0.45) }
    await arrastra(app, desde, hasta)
    await app.evalua(espera('true', 1))
    await eligeHerramienta(app, 'Seleccionar')

    // Se miden los dos recuadros con su escala aplicada: a mitad de un arrastre
    // el transformador deja la escala en el nodo y el tamaño sin tocar.
    const estado = `(() => {
      const e = ${VIVO}
      const n = e.getLayers()[0].getChildren().filter((x) => x.name() === 'annotation').pop()
      if (!n) return JSON.stringify({ error: 'no se creó ninguna lupa' })
      const sup = e.find('#lupa-origen')[0]
      const mide = (x) => ({
        w: Math.round(x.width() * x.scaleX()),
        h: Math.round(x.height() * x.scaleY()),
      })
      return JSON.stringify({ copia: mide(n), origen: sup ? mide(sup) : null })
    })()`

    // Pulsar la zona de origen —donde se arrastró— tiene que darle los tiradores.
    const centroDelOrigen = {
      x: Math.round((desde.x + hasta.x) / 2),
      y: Math.round((desde.y + hasta.y) / 2),
    }
    await pulsaEn(app, centroDelOrigen)
    await app.evalua(espera('true', 1))

    const antes = JSON.parse(await app.evalua(estado))
    if (antes.error) throw new Error(antes.error)
    if (antes.origen === null) {
      throw new Error(
        'pulsar la zona de origen no le pone tiradores: solo se puede redimensionar la copia',
      )
    }

    // Se tira del tirador del lado derecho, no de una esquina: es el que prueba
    // que la zona se estira por un solo eje. Que exista ya es parte de lo que
    // se vigila; con la proporción atada solo había esquinas.
    const tirador = JSON.parse(
      await app.evalua(`(() => {
        const e = ${VIVO}
        const a = e.find('Transformer')[0]?.findOne('.middle-right')
        if (!a) return JSON.stringify({ error: 'la zona de origen no ofrece tirador de lado: solo se puede escalar entera' })
        const p = a.getAbsolutePosition()
        const c = e.container().getBoundingClientRect()
        return JSON.stringify({ x: Math.round(c.left + p.x), y: Math.round(c.top + p.y) })
      })()`),
    )
    if (tirador.error) throw new Error(tirador.error)

    // A mitad del arrastre, con el botón aún pulsado, el dibujo ya tiene que
    // haberse movido: lo que se reportó es que no cambiaba nada hasta soltar.
    let enVuelo = null
    await arrastra(app, tirador, { x: tirador.x + 70, y: tirador.y }, async () => {
      enVuelo = JSON.parse(await app.evalua(estado))
    })
    await app.evalua(espera('true', 1))

    if (enVuelo === null || enVuelo.error) {
      throw new Error(enVuelo?.error ?? 'no se pudo medir la lupa a mitad del arrastre')
    }
    if (enVuelo.copia.w <= antes.copia.w) {
      throw new Error(
        `a mitad del arrastre la lupa seguía dibujada igual (copia de ${enVuelo.copia.w} px de ` +
          'ancho): el recuadro solo se actualiza al soltar el ratón',
      )
    }

    const despues = JSON.parse(await app.evalua(estado))
    if (despues.origen === null) throw new Error('la zona de origen perdió sus tiradores al soltar')
    if (despues.origen.w <= antes.origen.w) {
      throw new Error(
        `arrastrar el tirador no agrandó la zona: seguía en ${antes.origen.w} px de ancho`,
      )
    }
    // Un tirador de lado toca un eje y solo uno. Se deja un píxel de holgura
    // por el redondeo del ajuste a la ventana.
    if (Math.abs(despues.origen.h - antes.origen.h) > 1) {
      throw new Error(
        `estirar la zona a lo ancho le cambió el alto (de ${antes.origen.h} a ${despues.origen.h}): ` +
          'el gesto sigue escalando el cuadro entero',
      )
    }
    // Y la copia sigue a la zona para que lo ampliado no salga deformado: el
    // aumento es la relación entre los dos tamaños, así que las dos formas
    // tienen que coincidir.
    const formaOrigen = despues.origen.w / despues.origen.h
    const formaCopia = despues.copia.w / despues.copia.h
    if (Math.abs(formaOrigen - formaCopia) > 0.05 * formaOrigen) {
      throw new Error(
        `la copia (${despues.copia.w}x${despues.copia.h}) no tiene la forma de la zona ` +
          `(${despues.origen.w}x${despues.origen.h}): lo ampliado saldría estirado`,
      )
    }
  },
)

prueba(
  'tras recortar la captura se puede guardar la edición',
  'HU-18: la captura se puede recortar',
  async (app) => {
    // Lo reportado: «al recortar imagen luego no me aparece guardar editado».
    //
    // El botón de guardar mira si hay algo que guardar, y lo medía contando
    // anotaciones. Un recorte no es una anotación: vive en el documento, igual
    // que el giro, el margen o el acabado, así que para esa cuenta recortar y
    // no hacer nada eran lo mismo y el botón se quedaba inactivo.
    const caja = await abreElEditor(app)

    const guardarEdicion = `(() => {
      const b = [...document.querySelectorAll('button')].find((x) =>
        x.textContent.trim().startsWith('Guardar edición'),
      )
      return JSON.stringify(b === undefined ? { hay: false } : { hay: true, inactivo: b.disabled })
    })()`

    // Se deshace lo que hayan dejado los casos anteriores: así «inactivo»
    // significa de verdad «no hay nada que guardar» y no «no queda rastro».
    const limpio = await app.evalua(`(async () => {
      for (let i = 0; i < 80; i++) {
        const b = [...document.querySelectorAll('button')].find((x) =>
          x.textContent.trim().startsWith('Deshacer'),
        )
        if (!b) return false
        if (b.disabled) return true
        b.click()
        await new Promise((r) => setTimeout(r, 60))
      }
      return false
    })()`)
    if (!limpio) throw new Error('no se pudo dejar el editor sin cambios con «Deshacer»')

    const antes = JSON.parse(await app.evalua(guardarEdicion))
    if (!antes.hay) {
      throw new Error(
        'el editor no ofrece «Guardar edición»: esa captura no está en la biblioteca',
      )
    }
    if (!antes.inactivo) {
      throw new Error('con el editor sin cambios, «Guardar edición» tendría que estar inactivo')
    }

    // Recortar: se pide la zona, se arrastra y se confirma.
    if (!(await app.evalua(pulsa('Recortar…')))) throw new Error('no hay botón «Recortar…»')
    await arrastra(
      app,
      { x: caja.x + Math.round(caja.w * 0.25), y: caja.y + Math.round(caja.h * 0.25) },
      { x: caja.x + Math.round(caja.w * 0.75), y: caja.y + Math.round(caja.h * 0.7) },
    )
    if (!(await app.evalua(pulsa('Recortar')))) throw new Error('no hay botón para confirmar el recorte')

    const recortado = await app.evalua(
      espera(`document.querySelector('.toolbar [aria-label="Zona"]') === null`, 10),
    )
    if (!recortado) throw new Error('la barra se quedó pidiendo la zona: el recorte no se aplicó')

    const despues = JSON.parse(await app.evalua(guardarEdicion))
    if (despues.inactivo) {
      throw new Error('tras recortar, «Guardar edición» sigue inactivo: el recorte no se puede guardar')
    }

    // Y guardar de verdad: el aviso de debajo pasa a decir que hay una edición.
    if (!(await app.evalua(pulsa('Guardar edición')))) throw new Error('no se pudo pulsar «Guardar edición»')
    const avisado = await app.evalua(
      espera(
        `(document.querySelector('.version .nota')?.textContent ?? '').includes('Hay una edición guardada')`,
        20,
      ),
    )
    if (!avisado) {
      const nota = await app.evalua(
        `JSON.stringify(document.querySelector('.version .nota')?.textContent?.trim() ?? null)`,
      )
      throw new Error(`guardar el recorte no llegó a confirmarse; el aviso dice: ${nota}`)
    }
  },
)

prueba(
  'una imagen de código se guarda con su texto y se vuelve a editar',
  'HU-39: imágenes de código con resaltado de sintaxis',
  async (app) => {
    // Lo pedido: escribir código, elegir lenguaje, tema y marco, y guardarlo en
    // la biblioteca «no solo como imagen sino como imagen texto», para poder
    // cambiar el texto después y regenerar la imagen.
    //
    // El recorrido entero, porque es donde está el riesgo: el PNG lo dibuja el
    // lienzo del WebView y lo escribe Rust, el fragmento viaja por otro comando,
    // y lo que une las dos cosas es la ficha de la biblioteca.
    if (!(await app.evalua(ve('Código')))) throw new Error('no hay pestaña Código')
    if (!(await app.evalua(espera("document.querySelector('.codigo canvas') !== null", 10))))
      throw new Error('la pantalla de código no llegó a montarse')

    // La pantalla puede venir editando una imagen de antes: este mismo caso
    // acaba pulsando «Editar código», y la pestaña no se desmonta al salir de
    // ella. Se suelta primero, que es lo que hace el botón «Empezar una nueva».
    //
    // Hizo falta: el caso pasaba solo y fallaba al final de la tanda con «no
    // hay botón de guardar», porque el botón decía «Actualizar la imagen».
    await app.evalua(pulsa('Empezar una nueva'))
    await app.evalua(espera('true', 1))

    const CODIGO = 'fn main() {\n    println!("hola");\n}'

    // Se escribe como lo haría una persona: el valor y su evento. Sin el evento,
    // Svelte no se enteraría y la vista previa se quedaría con la muestra.
    const escribe = (selector, valor, evento) => `(() => {
      const campo = document.querySelector(${JSON.stringify(selector)})
      if (!campo) return false
      campo.value = ${JSON.stringify(valor)}
      campo.dispatchEvent(new Event(${JSON.stringify(evento)}, { bubbles: true }))
      return true
    })()`

    if (!(await app.evalua(escribe('.codigo textarea', CODIGO, 'input'))))
      throw new Error('no hay dónde escribir el código')

    const selects = '.codigo .mandos select'
    if (!(await app.evalua(escribe(`${selects}:nth-of-type(1)`, 'rust', 'change')))) {
      // Los tres desplegables son hermanos dentro de sus etiquetas, así que se
      // eligen por orden: lenguaje, tema, marco.
      throw new Error('no hay desplegable de lenguaje')
    }

    const puestos = JSON.parse(
      await app.evalua(`(() => {
        const todos = [...document.querySelectorAll(${JSON.stringify(selects)})]
        if (todos.length < 3) return JSON.stringify({ error: 'esperaba tres desplegables' })
        const pon = (indice, valor) => {
          todos[indice].value = valor
          todos[indice].dispatchEvent(new Event('change', { bubbles: true }))
        }
        pon(0, 'rust')
        pon(1, 'dia')
        pon(2, 'mac')
        return JSON.stringify({ valores: todos.map((s) => s.value) })
      })()`),
    )
    if (puestos.error) throw new Error(puestos.error)
    if (puestos.valores[0] !== 'rust') {
      throw new Error(`el lenguaje no se quedó en rust: ${JSON.stringify(puestos.valores)}`)
    }

    await app.evalua(escribe('.codigo input[type="text"]', 'main.rs', 'input'))
    await app.evalua(espera('true', 1))

    // La vista previa es la imagen: el lienzo tiene que medir algo y haber
    // crecido con las tres líneas de código.
    //
    // La barra de `\\s` va **doblada**, y las de cualquier expresión regular que
    // se cuele aquí dentro también: todo esto viaja en una plantilla de
    // JavaScript, donde `\s` es una secuencia de escape y se queda en `s`.
    // Escrito sencillo, lo que llega a la página es `/s+/g`, que en vez de
    // juntar espacios borra las eses: el fallo decía «3 línea» en vez de
    // «3 líneas» y parecía un error de la aplicación.
    const medida = JSON.parse(
      await app.evalua(`(() => {
        const c = document.querySelector('.codigo canvas')
        // Los espacios se juntan: la plantilla de Svelte parte la línea entre
        // el número y la palabra, y lo que se comprueba es lo que se lee. Ver
        // la nota de abajo sobre la barra doblada.
        const crudo = document.querySelector('.codigo .medida')?.textContent ?? ''
        const texto = crudo.replace(/\\s+/g, ' ').trim()
        return JSON.stringify({ ancho: c.width, alto: c.height, texto })
      })()`),
    )
    if (medida.ancho < 100 || medida.alto < 60) {
      throw new Error(`el lienzo salió de ${medida.ancho}x${medida.alto}: no hay imagen`)
    }
    if (!medida.texto.includes('3 líneas')) {
      throw new Error(`la pantalla no dice el tamaño de la imagen: «${medida.texto}»`)
    }

    // Guardar: la imagen al disco y el fragmento a la ficha.
    const antes = (await ipc(app, 'count_library', {})) ?? 0
    if (!(await app.evalua(pulsa('Guardar en la biblioteca')))) {
      // Con la lista de botones delante se ve en qué pantalla se quedó; sin
      // ella, «no hay botón» no dice dónde mirar. Es la misma idea que en
      // `abreElEditor`, y hizo falta por lo mismo: este caso pasaba solo y
      // fallaba al final de la tanda.
      const botones = await app.evalua(
        `JSON.stringify([...document.querySelectorAll('button')]
          .map((b) => b.textContent.trim()).filter(Boolean).slice(0, 20))`,
      )
      throw new Error(`no hay botón de guardar la imagen de código; en pantalla hay: ${botones}`)
    }

    if (!(await app.evalua(espera(`document.querySelector('.codigo .aviso') !== null`, 20))))
      throw new Error('guardar la imagen de código no llegó a confirmarse')

    const despues = (await ipc(app, 'count_library', {})) ?? 0
    if (despues !== antes + 1) {
      throw new Error(`la biblioteca pasó de ${antes} a ${despues} fichas; esperaba una más`)
    }

    // La ficha tiene que llevar el código, que es lo que la hace editable.
    const fichas = await ipc(app, 'search_library', { query: { limit: 3, offset: 0 } })
    const ficha = fichas.find((cada) => cada.snippet !== null && cada.source === 'Código')
    if (ficha === undefined) {
      throw new Error('ninguna ficha reciente es una imagen de código con su texto')
    }

    const guardado = JSON.parse(ficha.snippet)
    if (guardado.codigo !== CODIGO) {
      throw new Error(`el código guardado no es el que se escribió: ${JSON.stringify(guardado.codigo)}`)
    }
    if (guardado.lenguaje !== 'rust' || guardado.marco !== 'mac') {
      throw new Error(`se perdieron las opciones: ${JSON.stringify(guardado)}`)
    }
    if (!ficha.path.endsWith('.png')) {
      throw new Error(`una imagen de código tiene que ser PNG, y es ${ficha.path}`)
    }
    if (ficha.width !== medida.ancho || ficha.height !== medida.alto) {
      throw new Error(
        `la ficha dice ${ficha.width}x${ficha.height} y la imagen medía ` +
          `${medida.ancho}x${medida.alto}`,
      )
    }

    try {
      // Y desde la galería se vuelve al código: es la otra mitad de lo pedido.
      if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
      if (!(await app.evalua(espera("document.querySelectorAll('.grid > li.card').length > 0"))))
        throw new Error('la biblioteca salió vacía')

      await app.evalua(`(() => {
        document.querySelector('.grid > li.card .shot').click()
        return true
      })()`)
      if (!(await app.evalua(espera("document.querySelector('.detail') !== null", 5))))
        throw new Error('el detalle de la imagen no se abrió')

      const editar = `[...document.querySelectorAll('.detail button')]
        .find((b) => b.textContent.trim() === 'Editar código')`
      if (!(await app.evalua(`${editar} !== undefined`))) {
        throw new Error('la imagen de código no ofrece «Editar código» en la galería')
      }
      await app.evalua(`(${editar}).click()`)

      const vuelta = await app.evalua(
        espera(
          `(document.querySelector('.codigo textarea')?.value ?? '') === ${JSON.stringify(CODIGO)}`,
          10,
        ),
      )
      if (!vuelta) {
        const tiene = await app.evalua(
          `JSON.stringify(document.querySelector('.codigo textarea')?.value ?? null)`,
        )
        throw new Error(`editar el código no trajo el texto guardado; hay: ${tiene}`)
      }
    } finally {
      // Esta prueba crea un archivo en la carpeta del usuario; se lleva el suyo.
      await ipc(app, 'forget_capture', { id: ficha.id, deleteFile: true })

      // Y deja la pantalla de código suelta, sin ninguna imagen abierta: el
      // siguiente que pase por aquí —o esta misma otra vez— se encuentra la
      // pantalla como estaba.
      await app.evalua(pulsa('Empezar una nueva'))
    }
  },
)

/**
 * La captura más nueva de la biblioteca, o 0 si no hay ninguna.
 *
 * Es la marca de agua con la que se sabe, al acabar, qué entró durante la
 * tanda: los identificadores los pone la base de datos en orden, así que todo
 * lo que tenga uno mayor que este nació aquí dentro.
 */
async function ultimaCaptura(app) {
  const fichas = await ipc(app, 'search_library', { query: { limit: 1, offset: 0 } })
  return fichas.reduce((mayor, cada) => Math.max(mayor, cada.id), 0)
}

/**
 * Retira de la biblioteca —y del disco— lo que la batería haya capturado.
 *
 * # Por qué esto tiene que existir
 *
 * Cada pasada completa hace del orden de quince capturas **de la pantalla del
 * usuario** y las deja en su carpeta y en su galería. Eso se dejó correr
 * durante semanas y acabó donde tenía que acabar: 138 capturas de prueba
 * mezcladas por fecha con las 15 del usuario, sus imágenes enterradas entre
 * fotos de su propio escritorio, y un informe de que «se habían perdido las
 * ediciones» que costó media mañana desmentir. No se habían perdido: no se
 * encontraban.
 *
 * Una herramienta de pruebas que ensucia los datos de quien la usa deja de ser
 * gratis, por muy verde que salga.
 *
 * # Qué se lleva, y qué no
 *
 * Todo lo que haya entrado en la biblioteca **desde que arrancó la tanda**, por
 * identificador. Si el usuario captura algo con su atajo mientras esto corre,
 * se lo lleva también: la batería toma la pantalla completa cada pocos
 * segundos, así que no es momento de estar usando Snat para nada propio.
 *
 * Lo de antes no se toca nunca. Es la diferencia entre limpiar lo tuyo y
 * limpiar la casa de otro.
 */
async function recogeLoSuyo(app, desde) {
  const mias = []
  for (let salto = 0; salto < 1000; salto += 100) {
    const pagina = await ipc(app, 'search_library', { query: { limit: 100, offset: salto } })
    mias.push(...pagina.filter((cada) => cada.id > desde).map((cada) => cada.id))
    if (pagina.length < 100) break
  }

  if (mias.length === 0) return 0
  return ipc(app, 'forget_captures', { ids: mias, deleteFile: true })
}

// --- Ejecución ---

const app = await conecta(PUERTO)
let fallos = 0
const resultados = []

// Qué había antes de empezar: lo que venga detrás es de la batería y se retira
// al acabar. Ver [`recogeLoSuyo`].
const antesDeEmpezar = await ultimaCaptura(app).catch(() => null)
if (antesDeEmpezar === null) {
  console.log('aviso: no se pudo leer la biblioteca; las capturas de esta tanda se quedarán')
}

const aCorrer = SOLO
  ? casos.filter((c) => c.nombre.toLowerCase().includes(SOLO.toLowerCase()))
  : casos
if (SOLO) {
  if (aCorrer.length === 0) {
    console.error(`ningún caso contiene «${SOLO}»`)
    process.exit(2)
  }
  console.log(`solo los casos que contienen «${SOLO}»: ${aCorrer.length} de ${casos.length}`)
}

for (const { nombre, criterio, cuerpo } of aCorrer) {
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

// Lo primero al acabar, pasen o fallen los casos: la limpieza no es un premio
// por salir en verde.
if (antesDeEmpezar !== null) {
  try {
    const retiradas = await recogeLoSuyo(app, antesDeEmpezar)
    if (retiradas > 0) {
      console.log(`\n  (se retiraron ${retiradas} capturas que hizo esta tanda)`)
    }
  } catch (fallo) {
    console.log(`\n  aviso: no se pudieron retirar las capturas de la tanda: ${fallo.message}`)
  }
}

app.cierra()

// El informe, para que estas pruebas lleguen al libro de seguimiento.
//
// Son las que hablan de la aplicación de verdad —abren la ventana, pulsan los
// botones, miden lo que se dibuja— y son las que han encontrado los defectos
// que las unitarias no vieron. Que no aparecieran en la trazabilidad dejaba el
// libro contando solo la mitad que menos dice de lo que el usuario ve.
if (INFORME && SOLO) {
  console.log('no se escribe el informe: la tanda fue parcial por SNAT_SOLO')
} else if (INFORME) {
  const { writeFileSync } = await import('node:fs')
  writeFileSync(INFORME, JSON.stringify({ casos: resultados }, null, 2), 'utf8')
  console.log(`informe en ${INFORME}`)
}

console.log(
  `\n${aCorrer.length} pruebas de uso · ${aCorrer.length - fallos} pasan · ${fallos} fallan`,
)
process.exit(fallos === 0 ? 0 : 1)
