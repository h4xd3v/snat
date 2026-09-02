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

async function conecta(puerto) {
  // `localhost` y no `127.0.0.1`: el depurador de WebView2 unas veces escucha en
  // IPv4 y otras solo en `[::1]`, y con la dirección fija a secas la conexión
  // sale rechazada y parece que la aplicación no está abierta.
  const objetivos = await (await fetch(`http://localhost:${puerto}/json/list`)).json()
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

/** Arrastra el raton por la pagina, paso a paso. */
async function arrastra(app, desde, hasta) {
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
    paginas = await (await fetch(`http://localhost:${puerto}/json/list`)).json()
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
        espera("document.querySelectorAll('.grid > li').length === 1", 25),
      )
      if (!aparecio) {
        const cuantas = await app.evalua("document.querySelectorAll('.grid > li').length")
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
  'un álbum agrupa capturas y enseña solo las suyas',
  'HU-31: álbumes de proyecto, elegidos desde un desplegable buscable',
  async (app) => {
    // El recorrido que describió el usuario: abre un proyecto, marca lo suyo,
    // lo mete, y ve solo eso. Reescrita para el desplegable: etiquetas y álbumes
    // dejaron de ser un chip cada uno —no escalaba— y pasaron a MenuBuscable.
    if (!(await app.evalua(ve('Biblioteca')))) throw new Error('no hay pestaña Biblioteca')
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li').length > 0"))))
      throw new Error('la biblioteca salió vacía; haz alguna captura antes')

    const nombre = `Prueba de uso ${process.pid}`

    // Cerrar cualquier campo de crear álbum que dejara abierto una pasada
    // anterior: si está abierto, en su sitio no está el botón «+ Álbum» y el
    // primer paso falla por un estado que no es de esta prueba.
    await app.evalua(`(() => {
      const campo = document.querySelector('.new-album')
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

    // Crear el álbum. El campo aparece al pulsar «+ Álbum».
    if (!(await app.evalua(pulsa('+ Álbum')))) throw new Error('no hay botón para crear un álbum')
    if (!(await app.evalua(espera("document.querySelector('.new-album') !== null", 5))))
      throw new Error('no apareció el campo del nombre del álbum')

    await app.evalua(`(() => {
      const campo = document.querySelector('.new-album')
      campo.focus()
      const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set
      set.call(campo, ${JSON.stringify(nombre)})
      campo.dispatchEvent(new Event('input', { bubbles: true }))
      campo.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
      return true
    })()`)

    // Que se creó se comprueba abriendo el desplegable de álbumes y buscándolo.
    if (!(await app.evalua(espera(abreMenu('Álbum'), 8))))
      throw new Error('no hay desplegable de álbumes')
    const estaEnLaLista = `[...document.querySelectorAll('.menu .panel .opcion .texto')]
      .some((t) => t.textContent.includes(${JSON.stringify(nombre)}))`
    if (!(await app.evalua(espera(estaEnLaLista, 8)))) {
      const hay = await app.evalua(
        `JSON.stringify([...document.querySelectorAll('.menu .panel .opcion .texto')].map((t) => t.textContent.trim()))`,
      )
      throw new Error(`el álbum no salió en el desplegable; hay: ${hay}`)
    }
    // Cerrar el desplegable antes de seguir: el fondo tapa la galería.
    await app.evalua(`document.querySelector('.menu .fondo')?.click()`)

    try {
      const total = await app.evalua(`document.querySelectorAll('.grid > li').length`)

      // Marcar la primera captura y meterla con el desplegable «Mover a…».
      await app.evalua(`(() => {
        document.querySelector('.grid > li .pick input[type=checkbox]').click()
        return true
      })()`)
      if (!(await app.evalua(espera(abreMenu('Mover a'), 5))))
        throw new Error('marcar una captura no ofrece moverla a un álbum')
      if (!(await app.evalua(espera(eligeOpcion(nombre), 5))))
        throw new Error('el álbum no aparece en «Mover a…»')

      // Filtrar por ese álbum y comprobar que la galería se queda con una.
      if (!(await app.evalua(espera(abreMenu('Álbum'), 5))))
        throw new Error('no se pudo reabrir el desplegable de álbumes')
      if (!(await app.evalua(espera(eligeOpcion(nombre), 5))))
        throw new Error('el álbum no aparece para filtrar')

      if (!(await app.evalua(espera(`document.querySelectorAll('.grid > li').length === 1`, 8)))) {
        const ahora = await app.evalua(`document.querySelectorAll('.grid > li').length`)
        throw new Error(`ver el álbum tenía que enseñar 1 de las ${total} y enseña ${ahora}`)
      }
    } finally {
      // Borrar el álbum pase lo que pase. Con uno activo el botón «Borrar «…»»
      // es fijo; si el filtro no quedó puesto, se elige antes.
      await app.evalua(`window.confirm = () => true`)
      const borrar = `[...document.querySelectorAll('.albums button')]
        .find((b) => b.textContent.trim().startsWith('Borrar «'))`
      if (!(await app.evalua(`${borrar} !== undefined`))) {
        await app.evalua(abreMenu('Álbum'))
        await app.evalua(espera('true', 1))
        await app.evalua(eligeOpcion(nombre))
      }
      await app.evalua(`(${borrar})?.click()`)
      await app.evalua(espera('true', 1))
    }
  },
)

prueba(
  'la barra de filtros no crece con el número de etiquetas ni de álbumes',
  'HU-31/26: el filtro es un desplegable de tamaño fijo, no una fila de chips',
  async (app) => {
    // El defecto reportado: «las etiquetas y los álbumes se van agregando en la
    // misma ventana… la interfaz se va llenando y no es escalable». Lo que se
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

    // Los desplegables son a lo sumo tres —etiqueta, álbum, mover a— y aparecen
    // solo si hay datos o selección. Lo que no puede pasar es que haya decenas.
    if (conteo.desplegables > 3) {
      throw new Error(
        `la barra tiene ${conteo.desplegables} desplegables; deberían ser como mucho 3 ` +
          '(etiqueta, álbum, mover a)',
      )
    }

    // Y ninguna etiqueta o álbum debe estar suelto en la barra como chip con
    // contador: si el desplegable funciona, viven dentro de su panel.
    const chipsSueltos = await app.evalua(
      `[...document.querySelectorAll('.filters > button.chip')]
        .filter((b) => b.querySelector('.count') !== null).length`,
    )
    if (chipsSueltos > 0) {
      throw new Error(
        `hay ${chipsSueltos} chips con contador sueltos en la barra: las etiquetas o ` +
          'los álbumes se están pintando en fila otra vez',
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

    // Pulsar «Copiar».
    const pulsado = await app.evalua(`(() => {
      const b = [...document.querySelectorAll('button')].find((x) => x.textContent.trim() === 'Copiar')
      if (!b) return false
      b.click()
      return true
    })()`)
    if (!pulsado) throw new Error('no hay botón Copiar en el editor')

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
    if (!(await app.evalua(espera("document.querySelectorAll('.grid > li').length > 0"))))
      throw new Error('la biblioteca salió vacía; haz alguna captura antes')

    // Abrir el detalle de la primera captura.
    await app.evalua(`(() => {
      document.querySelector('.grid > li .shot').click()
      return true
    })()`)
    if (!(await app.evalua(espera("document.querySelector('.detail') !== null", 5))))
      throw new Error('el panel de detalle no se abrió')

    // El botón «Copiar» tiene que estar en el detalle.
    const boton = `[...document.querySelectorAll('.detail button')]
      .find((b) => b.textContent.trim() === 'Copiar')`
    if (!(await app.evalua(`${boton} !== undefined`)))
      throw new Error('falta el botón «Copiar» en el detalle de la biblioteca')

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

    // Seleccionarla para que salgan los tiradores.
    await eligeHerramienta(app, 'Seleccionar')
    await pulsaEn(app, punto)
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

// --- Ejecución ---

const app = await conecta(PUERTO)
let fallos = 0
const resultados = []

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
