<script lang="ts">
  /**
   * Galería de la biblioteca de capturas (HU-25, HU-26).
   *
   * Muestra miniaturas, no las capturas a tamaño real: la imagen vive en la
   * carpeta que elija el usuario, y darle al WebView acceso a toda esa carpeta
   * solo para enseñarla saldría caro. Ver a tamaño completo abre el archivo con
   * el visor del sistema.
   *
   * # Tres vistas (HU-31)
   *
   * La galería se mira de tres maneras, y cuál se usa depende de si se está
   * trabajando en un espacio:
   *
   * - **Este espacio**: solo lo del espacio activo. Es la vista de trabajo, y
   *   la que se abre sola al activar uno.
   * - **Todo**: la biblioteca entera mezclada por fecha, como siempre.
   * - **Por espacio**: la misma biblioteca entera, pero segregada en una sección
   *   por espacio, con las que no están en ninguno al final.
   */
  import {
    addTag,
    assetUrl,
    applyTemplate,
    buildSlideshow,
    cancelNarration,
    editCapture,
    compositionTemplates,
    combineCaptures,
    copyCapture,
    copyEdited,
    countWithoutWorkspace,
    createWorkspace,
    deleteWorkspace,
    exportPdf,
    forgetCapture,
    forgetCaptures,
    importImages,
    listTags,
    moveToWorkspace,
    ocrAvailable,
    openPath,
    recognizeText,
    refreshEditedThumbnails,
    removeTag,
    renameWorkspace,
    revealInExplorer,
    scanCaptureFolder,
    searchLibrary,
    setActiveWorkspace,
    setFavorite,
    stageVideo,
    startNarration,
    stopNarration,
  } from './ipc'
  import {
    toAppError,
    type AppError,
    type Capture,
    type CaptureOutcome,
    type CompositionTemplate,
    type ImportSummary,
    type TagCount,
    type WatermarkConfig,
    type Workspace,
  } from './types'
  import FiltroFecha, { type RangoFechas } from './FiltroFecha.svelte'
  import Icono from './icons/Icono.svelte'
  import Nerd from './icons/Nerd.svelte'
  import Origen from './icons/Origen.svelte'
  import Marca from './Marca.svelte'
  import MenuBuscable from './MenuBuscable.svelte'
  import Visor from './Visor.svelte'
  import { open as pickFiles } from '@tauri-apps/plugin-dialog'
  import { getCurrentWebview } from '@tauri-apps/api/webview'

  interface Props {
    onerror: (error: AppError) => void
    /**
     * Abrir una captura ya guardada en el editor.
     *
     * La galería no monta el editor: solo dice que se quiere anotar esta. Quien
     * decide qué se ve en pantalla es `App`, que es donde ya vive esa decisión
     * para las capturas recién hechas.
     */
    onedit: (outcome: CaptureOutcome) => void
    /**
     * Editar el código del que salió una imagen de código (HU-39).
     *
     * Igual que [`onedit`]: la galería no monta la pantalla de código, solo dice
     * de qué imagen se quiere editar el texto. Se manda el fragmento tal como
     * está guardado y es `App` quien lo interpreta, para que la galería no
     * tenga que saber qué forma tiene.
     */
    oneditcode: (id: number, snippet: string) => void
    /**
     * La marca de agua configurada ahora mismo, para pintarla sobre las
     * miniaturas (HU-32).
     *
     * Llega como propiedad y no se lee aquí para que cambiarla en Ajustes se
     * vea en la galería sin recargar nada: es el mismo objeto que tiene `App`.
     */
    marca: WatermarkConfig | null
    /**
     * Ruta en disco del logo de la marca, ya resuelta (HU-32).
     *
     * Llega hecha desde `App` en vez de buscarse aquí: la necesitan también el
     * editor, y con cada pantalla resolviéndola por su cuenta se pedía la lista
     * de logos una vez por pantalla y las dos podían discrepar un instante.
     */
    logo: string | null
    /**
     * Contador que `App` sube cada vez que el editor se cierra (HU-35).
     *
     * La galería ya no se desmonta mientras se anota —así se vuelve a la misma
     * captura, búsqueda y desplazamiento que se dejaron—, pero lo que pasó en
     * el editor cambia lo que hay que enseñar: una edición guardada, un archivo
     * nuevo exportado. Este número es la señal de releer.
     */
    refresco?: number
    /**
     * Los espacios de trabajo, con cuál está activo (HU-31).
     *
     * Vienen de `App`, que es quien tiene el selector en la cabecera: el
     * espacio activo manda sobre toda la aplicación, no solo sobre esta vista.
     */
    espacios: Workspace[]
    /** La galería cambió algo de los espacios y `App` tiene que releerlos. */
    oncambiaespacios: () => void
  }

  let {
    onerror,
    onedit,
    oneditcode,
    marca,
    logo,
    refresco = 0,
    espacios,
    oncambiaespacios,
  }: Props = $props()

  let captures = $state<Capture[]>([])
  let tags = $state<TagCount[]>([])
  let search = $state('')
  let activeTag = $state<string | null>(null)
  /** Rango de fechas del filtro, o `null` si no acota (HU-25). */
  let rango = $state<RangoFechas | null>(null)
  /**
   * Enseñar la miniatura de la versión editada donde la haya (HU-34).
   *
   * No es un filtro: se ven las mismas capturas, y las que no tienen edición
   * salen como siempre. Es cambiar **qué cara** de cada captura se mira.
   */
  let verEdiciones = $state(false)

  // Al encender la vista se rellenan las miniaturas que falten —ediciones de
  // antes de que existieran— y se relee para enseñarlas. Sin esto, esas
  // capturas saldrían con el original y parecerían sin editar.
  $effect(() => {
    if (!verEdiciones) return
    void refreshEditedThumbnails()
      .then((hechas) => {
        if (hechas > 0) void reload()
      })
      .catch((failure) => onerror(toAppError(failure)))
  })
  /**
   * Qué captura está abierta en el visor, como índice en `visibles`, o `null`.
   *
   * Índice y no identificador porque el visor navega con las flechas por lo
   * que la galería tiene en pantalla, en su mismo orden.
   */
  let viendo = $state<number | null>(null)

  // --- Espacios de trabajo (HU-31) ---

  /** El espacio en el que se está trabajando, si hay uno. */
  const activo = $derived(espacios.find((each) => each.active) ?? null)

  type Vista = 'espacio' | 'todo' | 'porEspacio'
  /**
   * Qué vista eligió el usuario, o `null` si no eligió ninguna.
   *
   * Sin elección, la vista la decide el espacio: con uno activo se enseña lo
   * suyo, sin ninguno se enseña todo. Y al cambiar de espacio se vuelve a esa
   * decisión automática —quien activa un espacio quiere ver ese espacio—, que
   * es para lo que sirve el `null` en vez de un valor fijo.
   */
  let vistaElegida = $state<Vista | null>(null)
  const vista = $derived<Vista>(
    // «Este espacio» sin espacio activo no existe: se cae a «Todo».
    vistaElegida !== null && vistaElegida !== 'espacio'
      ? vistaElegida
      : activo === null
        ? 'todo'
        : 'espacio',
  )

  let ultimoActivo: number | null = null
  $effect(() => {
    const ahora = activo?.id ?? null
    if (ahora !== ultimoActivo) {
      ultimoActivo = ahora
      vistaElegida = null
    }
  })

  /** Nombre que se está escribiendo para crear un espacio, o `null` si no se está creando. */
  let draftEspacio = $state<string | null>(null)
  /** Espacio cuyo nombre se está editando. */
  let renombrando = $state<number | null>(null)
  let renameDraft = $state('')
  /**
   * Qué borrado está esperando confirmación (HU-31).
   *
   * Borrar varias a la vez no se puede deshacer, así que se pregunta antes. El
   * campo distingue **las dos cosas que el usuario puede querer**: sacarlas del
   * índice dejando los archivos, o borrar los archivos del disco. Confundirlas
   * sería el peor fallo posible de esta pantalla.
   */
  let pendingDelete = $state<'forget' | 'delete' | null>(null)
  let deleting = $state(false)
  let favoritesOnly = $state(false)
  let loading = $state(true)
  /** Captura cuyo panel de detalle está abierto. */
  let openId = $state<number | null>(null)
  /** `true` un momento tras copiar desde el detalle, para confirmar. */
  let copiadoDetalle = $state(false)

  // El aviso se borra solo a los pocos segundos.
  $effect(() => {
    if (!copiadoDetalle) return
    const id = setTimeout(() => (copiadoDetalle = false), 2500)
    return () => clearTimeout(id)
  })

  // Y también al cambiar de captura: si no, quedaría pegado en el detalle de
  // otra que no se ha copiado.
  $effect(() => {
    void openId
    copiadoDetalle = false
  })
  /** Etiqueta que se está escribiendo en el panel de detalle. */
  let draftTag = $state('')
  /** `true` si Windows puede reconocer texto; si no, el botón sobra. */
  let canRecognize = $state(false)
  /** Captura cuyo OCR está en marcha. */
  let recognizing = $state<number | null>(null)
  /** Ruta del último PDF exportado, para poder abrirlo. */
  let lastPdf = $state<string | null>(null)
  let exporting = $state(false)
  /**
   * Capturas marcadas para combinar (HU-21).
   *
   * El PDF actúa sobre todo lo que se ve, porque un informe de una etiqueta
   * entera tiene sentido. Combinar no: poner cincuenta capturas en fila daría
   * una imagen de decenas de miles de píxeles que no sirve para nada. Aquí se
   * eligen a mano, que además fija el orden.
   */
  let chosen = $state<number[]>([])
  let combining = $state(false)
  /** Segundos por imagen al montar un vídeo (HU-14). */
  let perSlide = $state(3)
  /** Ruta del último vídeo montado, para poder ir a verlo. */
  let lastVideo = $state<string | null>(null)
  let building = $state(false)
  /**
   * Narración sobre el montaje (HU-14).
   *
   * `narrating` es lo que distingue «viendo el montaje» de «grabando la voz»:
   * el vídeo se reproduce en los dos casos, pero solo en el segundo hay
   * micrófono abierto.
   */
  let narrationSrc = $state<string | null>(null)
  let narrating = $state(false)
  let narrationBusy = $state(false)
  /** Captura que se está abriendo en el editor. */
  let editingId = $state<number | null>(null)
  let narrated = $state(false)
  let player = $state<HTMLVideoElement | null>(null)
  /**
   * Plantillas de composición (HU-24).
   *
   * La lista viene del backend con cuántas capturas acepta cada una, así que la
   * interfaz no tiene que repetir esos números ni puede desincronizarse.
   */
  let templates = $state<CompositionTemplate[]>([])
  let templateId = $state('steps')
  let templateTitle = $state('')
  let composing = $state(false)

  const template = $derived(templates.find((each) => each.id === templateId) ?? null)
  const templateFits = $derived(
    template !== null && chosen.length >= template.min && chosen.length <= template.max,
  )

  $effect(() => {
    void compositionTemplates()
      .then((list) => (templates = list))
      .catch(() => (templates = []))
  })

  function toggleChosen(id: number) {
    chosen = chosen.includes(id) ? chosen.filter((each) => each !== id) : [...chosen, id]
  }

  $effect(() => {
    void ocrAvailable()
      .then((available) => (canRecognize = available))
      .catch(() => (canRecognize = false))
  })

  /**
   * Una sección de la vista por espacios: un espacio —o ninguno— y lo suyo.
   *
   * Cada sección pagina por su cuenta: una biblioteca con un espacio de mil
   * capturas y cuatro de diez no puede traerse las mil para enseñar las cuatro
   * secciones pequeñas.
   */
  interface Seccion {
    espacio: Workspace | null
    /** Cuántas hay en total, con los filtros puestos o no. */
    total: number
    capturas: Capture[]
    hayMas: boolean
    cargando: boolean
  }
  let secciones = $state<Seccion[]>([])
  /** Cuántas capturas se traen de golpe por sección. Menos que en la rejilla plana: hay varias. */
  const POR_SECCION = 24

  /** Todo lo que está en pantalla, venga de la rejilla plana o de las secciones. */
  const visibles = $derived(
    vista === 'porEspacio' ? secciones.flatMap((seccion) => seccion.capturas) : captures,
  )
  const open = $derived(visibles.find((capture) => capture.id === openId) ?? null)
  const filtered = $derived(
    search.trim() !== '' || activeTag !== null || favoritesOnly || rango !== null,
  )

  /** Nombre de un espacio por su identificador, para el detalle. */
  function nombreDeEspacio(id: number | null): string {
    if (id === null) return 'Ninguno'
    return espacios.find((each) => each.id === id)?.name ?? 'Desconocido'
  }

  // --- Traer imágenes que Snat no capturó (HU-25) ---

  let importing = $state(false)
  /** Qué pasó en la última importación; se enseña bajo la barra y se puede cerrar. */
  let importNote = $state<string | null>(null)
  /** Hay archivos encima de la ventana ahora mismo. */
  let dropping = $state(false)

  /** Frase para el usuario a partir del resumen que devuelve el backend. */
  function describe(summary: ImportSummary): string | null {
    const partes: string[] = []
    if (summary.imported > 0) {
      partes.push(`${summary.imported} ${summary.imported === 1 ? 'imagen añadida' : 'imágenes añadidas'}`)
    }
    const primera = summary.failed[0]
    if (primera !== undefined) {
      // Con el motivo de la primera: repetir veinte veces «formato no
      // reconocido» no ayuda, y saber cuál falló y por qué sí.
      const resto = summary.failed.length - 1
      partes.push(
        `${summary.failed.length} sin poder leer (${primera.name}: ${primera.reason}` +
          `${resto > 0 ? `, y ${resto} más` : ''})`,
      )
    }
    if (partes.length === 0) return null
    return partes.join(' · ')
  }

  /** Trae las imágenes indicadas y refresca la galería. */
  async function bring(paths: string[]) {
    if (paths.length === 0) return

    importing = true
    try {
      const summary = await importImages(paths)
      importNote = describe(summary)
      await reload()
      // Lo importado cayó en el espacio activo: su contador cambió.
      oncambiaespacios()
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      importing = false
    }
  }

  /** Abre el selector de archivos y trae lo que se elija. */
  async function chooseFiles() {
    const chosenPaths = await pickFiles({
      multiple: true,
      title: 'Elige las imágenes que quieres añadir a la biblioteca',
      // Las mismas que acepta el backend, ni una más: ver `import::EXTENSIONS`.
      // Ofrecer aquí un formato que luego no se puede decodificar es dejar que
      // el usuario elija un archivo para que le salga un error que no entiende.
      filters: [{ name: 'Imágenes', extensions: ['png', 'jpg', 'jpeg', 'bmp', 'webp'] }],
    })
    if (chosenPaths === null) return

    await bring(Array.isArray(chosenPaths) ? chosenPaths : [chosenPaths])
  }

  /**
   * Recorre la carpeta de capturas al abrir la galería.
   *
   * Es lo que hace que copiar una imagen ahí baste para verla: la biblioteca es
   * un índice y no una vista de la carpeta, así que sin este paso el archivo
   * queda invisible por mucho que se llame como los demás.
   *
   * Sin dependencias reactivas a propósito: corre una vez al montar. Un escaneo
   * por cada búsqueda sería releer la carpeta cada vez que se teclea una letra.
   */
  $effect(() => {
    void scanCaptureFolder()
      .then(async (summary) => {
        if (summary.imported === 0) return

        // Solo lo que entró. Los fallos del escaneo se quedan en el registro a
        // propósito: el usuario no señaló esos archivos, y como un archivo que
        // no se puede decodificar nunca llega a indexarse, cada apertura de la
        // galería volvería a quejarse de lo mismo para siempre.
        //
        // En la importación explícita sí se dicen: ahí los eligió él.
        importNote = `${summary.imported} ${summary.imported === 1 ? 'imagen añadida' : 'imágenes añadidas'} desde la carpeta de capturas`
        await reload()
        oncambiaespacios()
      })
      // Que el escaneo falle no puede dejar la galería inservible: lo que ya
      // estaba indexado se sigue viendo.
      .catch((failure) => console.warn('no se pudo escanear la carpeta', failure))
  })

  /**
   * Soltar archivos sobre la ventana los trae a la biblioteca.
   *
   * Va por los eventos de Tauri y no por los de HTML: con `dragDropEnabled` la
   * webview no entrega los del navegador, y además solo estos traen la ruta
   * real en disco, que es lo que el backend necesita.
   */
  $effect(() => {
    const listening = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === 'over') {
        dropping = true
      } else if (event.payload.type === 'drop') {
        dropping = false
        void bring(event.payload.paths)
      } else {
        dropping = false
      }
    })

    return () => {
      void listening.then((stop) => stop())
    }
  })

  /**
   * Qué espacios hay, como clave estable.
   *
   * La vista por espacios tiene que releerse cuando aparece o desaparece un
   * espacio, pero no cada vez que `App` refresca los contadores: eso pasa
   * después de cada acción, y la galería ya releyó por su cuenta.
   */
  const claveEspacios = $derived(espacios.map((each) => each.id).join(','))

  $effect(() => {
    // Estas lecturas son las que disparan una búsqueda nueva.
    void search
    void activeTag
    void favoritesOnly
    void rango
    void refresco
    void vista
    void activo?.id
    if (vista === 'porEspacio') void claveEspacios
    void reload()
  })

  /**
   * Cuántas capturas se piden de una vez.
   *
   * La galería va por páginas (incidencia 0007): el backend acota cada
   * consulta y la primera versión pedía una sola, así que a partir de la
   * sexagésima captura la biblioteca «se acababa» sin decir nada. Lo que se ve
   * ahora es una página, más las que el usuario haya pedido con «Mostrar más»
   * o bajando hasta el final.
   */
  const PAGINA = 60
  /** `true` si la última página vino llena y puede haber más detrás. */
  let hayMas = $state(false)
  /** `true` mientras se trae la página siguiente. */
  let cargandoMas = $state(false)
  /** Con qué filtros se cargó lo que se ve, para saber si empezar de cero. */
  let filtrosCargados = ''
  /** Elemento al final de la rejilla: cuando asoma, se pide la página siguiente. */
  let centinela = $state<HTMLElement | null>(null)

  /** Los filtros comunes a cualquier vista: texto, etiqueta y favoritas. */
  function filtrosComunes() {
    return {
      text: search.trim() === '' ? null : search,
      tag: activeTag,
      favoritesOnly,
      from: rango?.from ?? null,
      to: rango?.to ?? null,
    }
  }

  /** El filtro que acota a un espacio, o a ninguno. */
  function filtroDe(espacio: Workspace | null) {
    return espacio === null ? { withoutWorkspace: true } : { workspace: espacio.id }
  }

  /** Los filtros de la rejilla plana, en el formato que espera el backend. */
  function consulta() {
    return {
      ...filtrosComunes(),
      ...(vista === 'espacio' && activo !== null ? filtroDe(activo) : {}),
    }
  }

  /**
   * Trae páginas seguidas hasta juntar `cuantas` capturas, o hasta que no haya más.
   *
   * Devuelve también si la última página vino llena, que es la única señal
   * de que quede algo detrás: el backend no cuenta con filtros.
   */
  async function traePaginas(cuantas: number): Promise<{ lista: Capture[]; llena: boolean }> {
    const lista: Capture[] = []
    let llena = true
    while (llena && lista.length < cuantas) {
      const pagina = await searchLibrary({ ...consulta(), limit: PAGINA, offset: lista.length })
      lista.push(...pagina)
      llena = pagina.length === PAGINA
    }
    return { lista, llena }
  }

  /** Trae la primera página de cada espacio, y de las que no están en ninguno. */
  async function traeSecciones(): Promise<Seccion[]> {
    const grupos: (Workspace | null)[] = [...espacios, null]
    const [paginas, sinEspacio] = await Promise.all([
      Promise.all(
        grupos.map((grupo) =>
          searchLibrary({ ...filtrosComunes(), ...filtroDe(grupo), limit: POR_SECCION, offset: 0 }),
        ),
      ),
      countWithoutWorkspace(),
    ])

    return grupos.map((grupo, index) => {
      const capturas = paginas[index] ?? []
      return {
        espacio: grupo,
        total: grupo === null ? sinEspacio : grupo.total,
        capturas,
        hayMas: capturas.length === POR_SECCION,
        cargando: false,
      }
    })
  }

  async function reload() {
    loading = true
    try {
      if (vista === 'porEspacio') {
        const [lista, etiquetas] = await Promise.all([traeSecciones(), listTags()])
        secciones = lista
        tags = etiquetas
        filtrosCargados = ''
        return
      }

      // Con los mismos filtros se vuelve a traer **lo que ya se veía**, no
      // solo la primera página: releer tras guardar una edición no puede
      // dejar al usuario otra vez arriba del todo con lo demás desaparecido.
      const clave = JSON.stringify(consulta())
      const cuantas = clave === filtrosCargados ? Math.max(PAGINA, captures.length) : PAGINA
      filtrosCargados = clave

      const [paginas, etiquetas] = await Promise.all([traePaginas(cuantas), listTags()])
      captures = paginas.lista
      hayMas = paginas.llena
      tags = etiquetas
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      loading = false
    }
  }

  /** Trae la página siguiente y la añade a lo que ya se ve. */
  async function cargarMas() {
    if (!hayMas || cargandoMas || loading) return

    cargandoMas = true
    try {
      const pagina = await searchLibrary({ ...consulta(), limit: PAGINA, offset: captures.length })
      captures = [...captures, ...pagina]
      hayMas = pagina.length === PAGINA
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      cargandoMas = false
    }
  }

  /** Trae la página siguiente de una sección de la vista por espacios. */
  async function masDeSeccion(index: number) {
    const seccion = secciones[index]
    if (seccion === undefined || !seccion.hayMas || seccion.cargando) return

    seccion.cargando = true
    try {
      const pagina = await searchLibrary({
        ...filtrosComunes(),
        ...filtroDe(seccion.espacio),
        limit: POR_SECCION,
        offset: seccion.capturas.length,
      })
      seccion.capturas = [...seccion.capturas, ...pagina]
      seccion.hayMas = pagina.length === POR_SECCION
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      seccion.cargando = false
    }
  }

  // Bajar hasta el final pide la página siguiente sola. El botón se queda para
  // quien prefiera pedirla, y para cuando la rejilla cabe entera en pantalla y
  // el centinela ya está a la vista sin haber bajado nada.
  $effect(() => {
    const target = centinela
    if (target === null) return

    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) void cargarMas()
    })
    observer.observe(target)
    return () => observer.disconnect()
  })

  /**
   * Ejecuta una acción y refresca; los fallos se muestran sin romper la vista.
   *
   * Avisa también a `App`: casi todo lo que se hace aquí cambia cuántas
   * capturas tiene cada espacio, y esos números los enseña la cabecera.
   */
  async function act(run: () => Promise<unknown>) {
    try {
      await run()
      await reload()
      oncambiaespacios()
    } catch (failure) {
      onerror(toAppError(failure))
    }
  }

  /**
   * Abre el montaje para poder narrarlo (HU-14).
   *
   * Hace falta una copia en la carpeta temporal: el protocolo `asset:` no
   * alcanza la carpeta de vídeos del usuario.
   */
  async function openNarration(video: string) {
    narrationBusy = true
    try {
      narrationSrc = assetUrl(await stageVideo(video))
      narrated = false
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      narrationBusy = false
    }
  }

  /**
   * Empieza a narrar, y arranca el vídeo desde el principio.
   *
   * El orden importa: primero se abre el micrófono y luego se da al play. El
   * reloj de la narración empieza cuando se pide, así que abrir el dispositivo
   * —que tarda cerca de un segundo— antes de que corra la imagen es lo que hace
   * que la voz caiga donde toca.
   */
  async function beginNarration(video: string) {
    narrationBusy = true
    try {
      await startNarration(video)
      narrating = true
      if (player) {
        player.currentTime = 0
        await player.play()
      }
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      narrationBusy = false
    }
  }

  /** Corta la narración: la guarda en el montaje o la tira. */
  async function endNarration(keep: boolean) {
    narrationBusy = true
    player?.pause()
    try {
      if (keep) {
        await stopNarration()
        narrated = true
        // La copia que se está viendo es de antes de narrar y ya no vale.
        narrationSrc = null
      } else {
        await cancelNarration()
      }
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      narrating = false
      narrationBusy = false
    }
  }

  function commitTag(capture: Capture) {
    const name = draftTag.trim()
    draftTag = ''
    if (name === '') return
    void act(() => addTag(capture.id, name))
  }

  /** Fecha en el formato corto que cabe bajo una miniatura. */
  function whenOf(capture: Capture): string {
    return new Date(capture.capturedAt).toLocaleString('es-ES', {
      day: '2-digit',
      month: 'short',
      hour: '2-digit',
      minute: '2-digit',
    })
  }

  function sizeOf(capture: Capture): string {
    const mb = capture.bytes / 1024 / 1024
    return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(capture.bytes / 1024)} KB`
  }

  function clearFilters() {
    search = ''
    activeTag = null
    favoritesOnly = false
    rango = null
  }

  /** Abre una captura en el editor; el mismo camino desde la ficha y desde el visor. */
  async function anota(id: number) {
    editingId = id
    try {
      onedit(await editCapture(id))
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      editingId = null
    }
  }

  /** Abre el visor sobre una captura de lo que hay en pantalla. */
  function mira(id: number) {
    const indice = visibles.findIndex((each) => each.id === id)
    if (indice !== -1) viendo = indice
  }

  // --- Espacios de trabajo (HU-31) ---

  /**
   * Crea el espacio que se está escribiendo y **se pone a trabajar en él**.
   *
   * Es al revés que con los álbumes de antes, que se creaban sin abrirse. Un
   * álbum se llenaba a mano, así que abrirlo vacío estorbaba; un espacio se
   * abre para capturar dentro, y lo primero que quiere quien lo crea es que lo
   * siguiente que capture caiga ahí. La galería vacía que resulta lo dice, y
   * dice cómo traer lo anterior.
   */
  async function addEspacio() {
    const name = (draftEspacio ?? '').trim()
    if (name === '') {
      draftEspacio = null
      return
    }

    try {
      const id = await createWorkspace(name)
      draftEspacio = null
      await setActiveWorkspace(id)
      oncambiaespacios()
    } catch (failure) {
      onerror(toAppError(failure))
    }
  }

  /** Guarda el nombre que se está editando. */
  async function saveRename(id: number) {
    const name = renameDraft.trim()
    if (name === '') {
      renombrando = null
      return
    }

    try {
      await renameWorkspace(id, name)
      renombrando = null
      oncambiaespacios()
    } catch (failure) {
      onerror(toAppError(failure))
    }
  }

  /**
   * Borra el espacio activo tras confirmarlo.
   *
   * La confirmación dice **lo que no va a pasar**: las capturas se quedan. Sin
   * eso, «¿borrar el espacio?» delante de una cuadrícula de fotos se lee como
   * si fuera a llevárselas.
   */
  async function removeEspacio(target: Workspace) {
    const seguro = confirm(
      `¿Borrar el espacio de trabajo «${target.name}»?\n\n` +
        `Sus ${target.total} ${target.total === 1 ? 'captura sigue' : 'capturas siguen'} ` +
        `en la biblioteca, sin espacio: solo se deshace la agrupación.`,
    )
    if (!seguro) return

    await act(() => deleteWorkspace(target.id))
  }

  /** Pasa a trabajar en un espacio; desde la vista por espacios. */
  async function trabajarEn(id: number) {
    try {
      await setActiveWorkspace(id)
      oncambiaespacios()
    } catch (failure) {
      onerror(toAppError(failure))
    }
  }

  /** Mueve lo marcado a un espacio, o lo saca de todos con `null`. */
  async function moverMarcadas(target: number | null) {
    if (chosen.length === 0) return

    await act(async () => {
      await moveToWorkspace(target, chosen)
      chosen = []
    })
  }

  /**
   * Quita o borra lo marcado, según lo que se confirmó.
   *
   * `pendingDelete` guarda cuál de las dos se pidió, así que este código no
   * tiene que volver a decidirlo: la pregunta y la acción no pueden discrepar.
   */
  async function confirmDelete() {
    if (pendingDelete === null || chosen.length === 0) return

    const borrarArchivos = pendingDelete === 'delete'
    const pedidas = chosen.length

    deleting = true
    try {
      const hechas = await forgetCaptures(chosen, borrarArchivos)
      chosen = []
      pendingDelete = null
      await reload()
      oncambiaespacios()

      // Solo se avisa cuando el número no cuadra. Decir «30 de 30» cada vez
      // sería ruido; decir «28 de 30» y callarlo sería mentir.
      if (hechas < pedidas) {
        importNote =
          `${hechas} de ${pedidas} ${pedidas === 1 ? 'captura' : 'capturas'}: ` +
          `${pedidas - hechas} no se pudieron quitar. El registro dice cuáles.`
      }
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      deleting = false
    }
  }
</script>

<!--
  Una tarjeta de la rejilla. Es un fragmento y no un componente porque la usan
  dos sitios de este mismo archivo —la rejilla plana y cada sección de la vista
  por espacios— y comparte con ellos el estado de lo marcado y lo abierto.
-->
{#snippet tarjeta(capture: Capture)}
  <!-- Qué cara se enseña: la editada solo si la vista está encendida y existe. -->
  {@const editada = verEdiciones && capture.editedThumbnail !== null}
  {@const miniatura = editada ? capture.editedThumbnail : capture.thumbnail}
  <li class="card" class:selected={openId === capture.id}>
    <label class="pick" title="Marcar para combinar, mover de espacio o quitar (HU-21, HU-31)">
      <input
        type="checkbox"
        checked={chosen.includes(capture.id)}
        onchange={() => toggleChosen(capture.id)}
      />
      {#if chosen.includes(capture.id)}
        <span class="order data">{chosen.indexOf(capture.id) + 1}</span>
      {/if}
    </label>
    <!--
      Ver a tamaño real sin abrir el editor (HU-25): el botón de la esquina y
      el doble clic sobre la miniatura hacen lo mismo. El clic sencillo sigue
      abriendo la ficha, que es lo que siempre hizo.
    -->
    <button
      type="button"
      class="ver"
      title="Ver a tamaño real"
      aria-label="Ver a tamaño real la captura de {capture.source} del {whenOf(capture)}"
      onclick={() => mira(capture.id)}
    >
      <Icono nombre="lupa" />
    </button>
    <button
      type="button"
      class="shot"
      onclick={() => (openId = openId === capture.id ? null : capture.id)}
      ondblclick={() => mira(capture.id)}
      aria-label="Detalles de la captura de {capture.source} del {whenOf(capture)}"
    >
      {#if miniatura}
        <img src={assetUrl(miniatura)} alt="" loading="lazy" />
        {#if editada}
          <!-- Dice qué cara se está viendo: sin esto, una anotación discreta
               no se distingue del original a tamaño de miniatura. -->
          <span class="sello-editada">Editada</span>
        {/if}
        <!--
          La marca va encima de la miniatura, no dentro del archivo: así
          la galería enseña la que está configurada ahora y apagarla la
          quita de todas a la vez. Ver `Marca.svelte`.

          Salvo en las que ya la llevan quemada dentro. A esas les puso el
          logo una versión anterior reescribiendo el archivo, y ponerles
          la capa encima enseñaría **dos marcas**: la que no se puede
          quitar y la de ahora, casi en el mismo sitio y un poco
          desplazadas. Se les respeta la que tienen.
        -->
        <Marca marca={capture.watermark === null ? marca : null} {logo} />
      {:else}
        <span class="missing">
          <Icono nombre="sin-imagen" />
          sin miniatura
        </span>
      {/if}
    </button>

    <div class="meta">
      <span class="when data" title={capture.source}>
        <Origen origen={capture.source} tamanyo={16} />
        {whenOf(capture)}
      </span>
      <button
        type="button"
        class="star"
        class:on={capture.favorite}
        title={capture.favorite ? 'Quitar de favoritas' : 'Marcar como favorita'}
        aria-label={capture.favorite ? 'Quitar de favoritas' : 'Marcar como favorita'}
        aria-pressed={capture.favorite}
        onclick={() => act(() => setFavorite(capture.id, !capture.favorite))}
      >
        <Icono nombre="favorito-chico" relleno={capture.favorite} />
      </button>
    </div>

    {#if capture.tags.length > 0}
      <p class="tags">
        <Icono nombre="etiqueta" />
        {capture.tags.join(' · ')}
      </p>
    {/if}
  </li>
{/snippet}

<div class="library" class:dropping>
  {#if dropping}
    <!-- Sin esta señal, arrastrar sobre la ventana no da ninguna pista de que
         soltar vaya a hacer algo, y el gesto se queda sin descubrir. -->
    <p class="drop-hint" role="status">
      Suelta las imágenes para añadirlas
      {activo === null ? 'a la biblioteca' : `al espacio «${activo.name}»`}
    </p>
  {/if}

  <div class="filters">
    <!-- La lupa va dentro del campo, no al lado: así el icono dice qué es el
         campo y no parece un botón que haga algo al pulsarlo. -->
    <div class="buscador">
      <Icono nombre="buscar" clase="lupa" />
      <input
        type="search"
        class="campo search"
        placeholder="Buscar por nombre, origen o texto…"
        bind:value={search}
        aria-label="Buscar en la biblioteca"
      />
    </div>

    <button
      type="button"
      class="chip"
      aria-pressed={favoritesOnly}
      onclick={() => (favoritesOnly = !favoritesOnly)}
    >
      <Icono nombre="favorito-chico" relleno={favoritesOnly} />
      Favoritas
    </button>

    <FiltroFecha {rango} onelegir={(nuevo) => (rango = nuevo)} />

    <button
      type="button"
      class="chip"
      aria-pressed={verEdiciones}
      title="Enseña la versión editada de las capturas que la tengan; las demás, como siempre"
      onclick={() => (verEdiciones = !verEdiciones)}
    >
      <Icono nombre="editar" />
      Ediciones
    </button>

    <button
      type="button"
      class="chip"
      disabled={importing}
      title="Añade imágenes que Snat no capturó, para poder anotarlas. También puedes soltarlas sobre la ventana."
      onclick={chooseFiles}
    >
      <Icono nombre="imagen-chico" />
      {importing ? 'Añadiendo…' : 'Importar imágenes…'}
    </button>

    <!--
      Las etiquetas van en un desplegable buscable y no en un chip cada una.

      Con tres etiquetas una fila de chips va bien; con trescientas la barra se
      llena y deja de servir —fue lo que se reportó—. El desplegable ocupa
      siempre lo mismo. Ver `MenuBuscable`.
    -->
    {#if tags.length > 0}
      <MenuBuscable
        label="Etiqueta"
        placeholder="Buscar etiqueta…"
        opciones={tags.map(([name, count]) => ({ id: name, label: name, count }))}
        selectedId={activeTag}
        onelegir={(id) => (activeTag = id)}
      />
    {/if}
  </div>

  <!--
    Los espacios de trabajo van en su propia fila (HU-31): la vista que se usa y
    lo que se puede hacer con el espacio activo.

    La vista son tres botones fijos y no un desplegable porque son tres y no
    van a crecer: es una elección de **cómo** mirar, no de **qué** mirar. Qué
    espacio se mira lo decide el selector de la cabecera, que es el mismo que
    decide dónde caen las capturas.
  -->
  <div class="filters espacios">
    <span class="rotulo">Vista</span>

    <div class="vistas" role="group" aria-label="Qué se enseña de la biblioteca">
      {#if activo !== null}
        <button
          type="button"
          class="chip"
          aria-pressed={vista === 'espacio'}
          title="Solo lo del espacio «{activo.name}», en el que estás trabajando"
          onclick={() => (vistaElegida = 'espacio')}
        >
          Este espacio
        </button>
      {/if}
      <button
        type="button"
        class="chip"
        aria-pressed={vista === 'todo'}
        title="La biblioteca entera, de todos los espacios, mezclada por fecha"
        onclick={() => (vistaElegida = 'todo')}
      >
        Todo
      </button>
      <button
        type="button"
        class="chip"
        aria-pressed={vista === 'porEspacio'}
        title="La biblioteca entera, separada en una sección por espacio"
        onclick={() => (vistaElegida = 'porEspacio')}
      >
        Por espacio
      </button>
    </div>

    {#if draftEspacio === null}
      <button
        type="button"
        class="chip"
        title="Abre un espacio de trabajo: lo que captures mientras esté activo caerá en él"
        onclick={() => (draftEspacio = '')}
      >
        <Icono nombre="agregar-chico" />
        Espacio
      </button>
    {:else}
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="new-workspace"
        value={draftEspacio}
        maxlength="60"
        placeholder="Nombre del espacio"
        aria-label="Nombre del espacio de trabajo nuevo"
        autofocus
        oninput={(event) => (draftEspacio = event.currentTarget.value)}
        onkeydown={(event) => {
          if (event.key === 'Enter') void addEspacio()
          if (event.key === 'Escape') draftEspacio = null
        }}
        onblur={() => void addEspacio()}
      />
    {/if}

    {#if activo !== null}
      {#if renombrando === activo.id}
        <input
          class="new-workspace"
          value={renameDraft}
          maxlength="60"
          aria-label="Nuevo nombre del espacio de trabajo"
          oninput={(event) => (renameDraft = event.currentTarget.value)}
          onkeydown={(event) => {
            if (event.key === 'Enter') void saveRename(activo.id)
            if (event.key === 'Escape') renombrando = null
          }}
          onblur={() => void saveRename(activo.id)}
        />
      {:else}
        <button
          type="button"
          class="chip"
          title="Cambiar el nombre de «{activo.name}»"
          onclick={() => {
            renombrando = activo.id
            renameDraft = activo.name
          }}
        >
          Renombrar
        </button>
      {/if}

      <button
        type="button"
        class="btn btn-sutil btn-compacto"
        title="Deshace la agrupación. Las capturas se quedan en la biblioteca, sin espacio."
        onclick={() => void removeEspacio(activo)}
      >
        Borrar «{activo.name}»
      </button>
    {/if}
  </div>

  <div class="filters">
    {#if chosen.length > 0}
      <span class="rotulo">{chosen.length} marcada{chosen.length === 1 ? '' : 's'}</span>

      <!--
        Mover a un espacio: el mismo desplegable buscable que las etiquetas, en
        modo acción —no marca ninguno como activo, por eso `selectedId={null}`—
        y cada elección mueve las marcadas y cierra. «Sin espacio» va al final
        y es lo que antes era «sacar del álbum».
      -->
      <MenuBuscable
        label="Mover a…"
        placeholder="Buscar espacio…"
        vacio="No hay espacios todavía"
        opciones={[
          ...espacios.map((e) => ({ id: String(e.id), label: e.name, count: e.total })),
          ...(espacios.length > 0 ? [{ id: 'ninguno', label: 'Sin espacio' }] : []),
        ]}
        selectedId={null}
        onelegir={(id) => {
          if (id !== null) void moverMarcadas(id === 'ninguno' ? null : Number(id))
        }}
      />

      <!--
        Las dos formas de deshacerse de una captura, cada una con su botón
        (HU-31).

        Estaban en un solo sitio con una casilla «borrar también el archivo», y
        una casilla marcada de una vez anterior es justo lo que hace que alguien
        borre treinta archivos creyendo que solo los descataloga. Dos botones
        que dicen lo que hacen no tienen memoria que confundir.
      -->
      <button
        type="button"
        class="chip"
        disabled={deleting}
        title="Las saca de la galería y deja los archivos donde están"
        onclick={() => (pendingDelete = 'forget')}
      >
        Quitar de la galería
      </button>
      <button
        type="button"
        class="chip chip-peligro"
        disabled={deleting}
        title="Borra los archivos del disco. No se puede deshacer."
        onclick={() => (pendingDelete = 'delete')}
      >
        Borrar del disco…
      </button>

      <button type="button" class="btn btn-sutil btn-compacto" onclick={() => (chosen = [])}>Desmarcar</button>
    {/if}

    {#if filtered}
      <button type="button" class="btn btn-sutil btn-compacto" onclick={clearFilters}>
        <Icono nombre="filtrar-chico" />
        Quitar filtros
      </button>
    {/if}

    {#if chosen.length >= 1}
      <button
        type="button"
        class="chip"
        disabled={combining || chosen.length < 2}
        title="Junta las capturas marcadas en una sola imagen, en el orden en que las marcaste"
        onclick={async () => {
          combining = true
          try {
            await combineCaptures(chosen, { layout: 'row', align: 'center', gap: 16, padding: 16, background: [255, 255, 255, 255] })
            chosen = []
            await reload()
            oncambiaespacios()
          } catch (failure) {
            onerror(toAppError(failure))
          } finally {
            combining = false
          }
        }}
      >
        {combining ? 'Combinando…' : `Combinar (${chosen.length})`}
      </button>

      <button
        type="button"
        class="chip"
        disabled={building || chosen.length < 2}
        title="Monta un vídeo pasando las capturas marcadas, en el orden en que las marcaste"
        onclick={async () => {
          building = true
          try {
            lastVideo = await buildSlideshow(chosen, perSlide)
          } catch (failure) {
            onerror(toAppError(failure))
          } finally {
            building = false
          }
        }}
      >
        {building ? 'Montando…' : `Vídeo (${chosen.length})`}
      </button>

      <select
        aria-label="Plantilla"
        title={template?.hint ?? 'Cómo se colocan las capturas'}
        bind:value={templateId}
      >
        {#each templates as each (each.id)}
          <option value={each.id}>{each.label}</option>
        {/each}
      </select>

      {#if template?.wantsTitle}
        <input
          class="title"
          type="text"
          placeholder="Título"
          aria-label="Título de la ficha"
          bind:value={templateTitle}
        />
      {/if}

      <button
        type="button"
        class="chip"
        disabled={composing || !templateFits}
        title={templateFits
          ? (template?.hint ?? '')
          : `Esta plantilla acepta de ${template?.min ?? 0} a ${template?.max ?? 0} capturas`}
        onclick={async () => {
          composing = true
          try {
            await applyTemplate(chosen, templateId, templateTitle)
            chosen = []
          } catch (failure) {
            onerror(toAppError(failure))
          } finally {
            composing = false
          }
        }}
      >
        {composing ? 'Montando…' : 'Aplicar plantilla'}
      </button>

      <label class="per-slide" title="Cuánto se queda cada imagen en pantalla">
        <input type="number" min="0.5" max="30" step="0.5" bind:value={perSlide} />
        <span>s por imagen</span>
      </label>
    {/if}

    {#if visibles.length > 0}
      <button
        type="button"
        class="chip"
        disabled={exporting}
        title="Junta en un PDF todo lo que se ve ahora, una captura por página"
        onclick={async () => {
          exporting = true
          try {
            lastPdf = await exportPdf(visibles.map((capture) => capture.id))
          } catch (failure) {
            onerror(toAppError(failure))
          } finally {
            exporting = false
          }
        }}
      >
        {exporting ? 'Exportando…' : `PDF (${visibles.length})`}
      </button>
    {/if}
  </div>

  {#if importNote}
    {@const nota = importNote}
    <p class="exported" role="status">
      {nota}
      <button type="button" class="btn btn-sutil btn-compacto" onclick={() => (importNote = null)}>Entendido</button>
    </p>
  {/if}

  <!--
    Confirmación del borrado en lote (HU-31).

    Dice cuántas y **qué le pasa al archivo**, que es lo único que distingue las
    dos operaciones. El botón repite la acción en vez de decir «Aceptar»: quien
    llega aquí de un clic de más lee el botón, no el párrafo.

    `role="alert"` y no `alertdialog`: lo segundo promete un diálogo modal que
    atrapa el foco, y esto no lo hace. Anunciar el mensaje en cuanto aparece es
    verdad; decir que es un diálogo cuando se puede seguir tabulando fuera
    dejaría a quien usa lector de pantalla peor que sin la etiqueta.
  -->
  {#if pendingDelete !== null}
    {@const borrar = pendingDelete === 'delete'}
    {@const cuantas = chosen.length}
    <p class="exported confirmacion" role="alert">
      {#if borrar}
        Se van a <strong>borrar del disco</strong> {cuantas}
        {cuantas === 1 ? 'captura' : 'capturas'}. No se puede deshacer.
      {:else}
        Se van a quitar {cuantas} {cuantas === 1 ? 'captura' : 'capturas'} de la galería.
        Los archivos se quedan donde están.
      {/if}
      <button
        type="button"
        class="chip"
        class:peligro={borrar}
        disabled={deleting}
        onclick={() => void confirmDelete()}
      >
        {#if deleting}
          Quitando…
        {:else}
          {borrar ? 'Borrar del disco' : 'Quitar de la galería'}
        {/if}
      </button>
      <button
        type="button"
        class="btn btn-sutil btn-compacto"
        disabled={deleting}
        onclick={() => (pendingDelete = null)}
      >
        Cancelar
      </button>
    </p>
  {/if}

  {#if lastVideo}
    {@const montado = lastVideo}
    <p class="exported">
      {narrated ? 'Vídeo montado y narrado.' : 'Vídeo montado.'}
      <button type="button" class="btn btn-sutil btn-compacto" onclick={() => act(() => openPath(montado))}>Abrir</button>
      <button type="button" class="btn btn-sutil btn-compacto" onclick={() => act(() => revealInExplorer(montado))}>
        Ver en la carpeta
      </button>
      {#if !narrationSrc}
        <button
          type="button"
          class="btn btn-sutil btn-compacto"
          disabled={narrationBusy}
          title="Graba tu voz sobre el montaje mientras lo ves"
          onclick={() => openNarration(montado)}
        >
          {narrationBusy ? 'Preparando…' : narrated ? 'Volver a narrar' : 'Narrar'}
        </button>
      {/if}
      {#if !narrating}
        <button
          type="button"
          class="btn btn-sutil btn-compacto"
          onclick={() => {
            lastVideo = null
            narrationSrc = null
            narrated = false
          }}
        >
          Descartar
        </button>
      {/if}
    </p>

    {#if narrationSrc}
      <section class="narration">
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          bind:this={player}
          src={narrationSrc}
          controls={!narrating}
          onended={() => narrating && endNarration(true)}
        ></video>

        <p class="hint">
          {#if narrating}
            Grabando tu voz. Al acabar el vídeo se guarda sola; si te callas
            antes, el resto queda en silencio y el montaje no se recorta.
          {:else}
            Míralo una vez si quieres. Al darle a grabar, el vídeo empieza desde
            el principio y se graba lo que digas.
          {/if}
        </p>

        <div class="row">
          {#if narrating}
            <button
              type="button"
              class="chip"
              disabled={narrationBusy}
              onclick={() => endNarration(true)}
            >
              {narrationBusy ? 'Guardando…' : 'Detener y guardar'}
            </button>
            <button
              type="button"
              class="btn btn-sutil btn-compacto"
              disabled={narrationBusy}
              onclick={() => endNarration(false)}
            >
              Descartar la toma
            </button>
          {:else}
            <button
              type="button"
              class="chip"
              disabled={narrationBusy}
              onclick={() => beginNarration(montado)}
            >
              {narrationBusy ? 'Abriendo el micrófono…' : 'Grabar narración'}
            </button>
            <button type="button" class="btn btn-sutil btn-compacto" onclick={() => (narrationSrc = null)}>
              Cerrar
            </button>
          {/if}
        </div>
      </section>
    {/if}
  {/if}

  {#if lastPdf}
    {@const written = lastPdf}
    <p class="exported">
      PDF guardado.
      <button type="button" class="btn btn-sutil btn-compacto" onclick={() => act(() => openPath(written))}>
        Abrir
      </button>
      <button type="button" class="btn btn-sutil btn-compacto" onclick={() => act(() => revealInExplorer(written))}>
        Ver en la carpeta
      </button>
      <button type="button" class="btn btn-sutil btn-compacto" onclick={() => (lastPdf = null)}>Descartar</button>
    </p>
  {/if}

  {#if loading && visibles.length === 0}
    <p class="note">Cargando la biblioteca…</p>
  {:else if vista === 'porEspacio'}
    <!--
      La vista segregada: una sección por espacio, en el orden de la lista, y
      al final las que no están en ninguno. Cada sección pagina por su cuenta.
    -->
    <div class="secciones">
      {#each secciones as seccion, index (seccion.espacio?.id ?? 'ninguno')}
        <section class="seccion" class:activa={seccion.espacio?.active === true}>
          <header class="seccion-cabecera">
            <h3 class="con-icono">
              <Nerd nombre={seccion.espacio?.active ? 'espacio-activo' : 'espacio'} />
              {seccion.espacio?.name ?? 'Sin espacio'}
            </h3>
            <span class="cuenta data">
              {seccion.total} {seccion.total === 1 ? 'captura' : 'capturas'}
            </span>
            {#if seccion.espacio?.active}
              <span class="pastilla">Trabajando aquí</span>
            {:else if seccion.espacio !== null}
              {@const id = seccion.espacio.id}
              <button
                type="button"
                class="btn btn-sutil btn-compacto"
                title="Pasar a trabajar en este espacio: lo que captures caerá aquí"
                onclick={() => void trabajarEn(id)}
              >
                Trabajar aquí
              </button>
            {/if}
          </header>

          {#if seccion.capturas.length === 0}
            <p class="note">
              {#if filtered}
                Nada de este espacio coincide con los filtros.
              {:else if seccion.espacio === null}
                Todas las capturas están en algún espacio.
              {:else}
                Vacío todavía.
              {/if}
            </p>
          {:else}
            <ul class="grid plana">
              {#each seccion.capturas as capture (capture.id)}
                {@render tarjeta(capture)}
              {/each}

              {#if seccion.hayMas}
                <li class="mas">
                  <span class="cuenta">{seccion.capturas.length} hasta aquí</span>
                  <button
                    type="button"
                    class="chip"
                    disabled={seccion.cargando}
                    onclick={() => void masDeSeccion(index)}
                  >
                    <Icono nombre="chevron-abajo" />
                    {seccion.cargando ? 'Cargando…' : 'Mostrar más'}
                  </button>
                </li>
              {/if}
            </ul>
          {/if}
        </section>
      {/each}
    </div>
  {:else if captures.length === 0}
    <div class="vacio placeholder">
      {#if filtered}
        <Icono nombre="buscar-grande" />
        <p>Ninguna captura coincide con estos filtros.</p>
        <button type="button" class="btn btn-sutil" onclick={clearFilters}>
          <Icono nombre="filtrar-chico" />
          Quitar filtros
        </button>
      {:else if vista === 'espacio' && activo !== null}
        <Nerd nombre="espacio-activo" tamanyo="28px" />
        <p>El espacio «{activo.name}» está vacío.</p>
        <p class="pista">
          Lo que captures, importes o dibujes mientras estés trabajando aquí caerá en
          este espacio.
        </p>
        <p class="pista">
          Para traer capturas anteriores, ve a «Todo», márcalas y usa «Mover a…».
        </p>
        <button type="button" class="btn btn-sutil" onclick={() => (vistaElegida = 'todo')}>
          Ver todo
        </button>
      {:else}
        <Icono nombre="biblioteca-grande" />
        <p>La biblioteca está vacía.</p>
        <p class="pista">
          Cada captura que se guarde en disco aparecerá aquí. Las que solo van al
          portapapeles no dejan archivo que catalogar.
        </p>
        <p class="pista">
          También puedes traer imágenes que Snat no capturó: suéltalas sobre la
          ventana, cópialas en la carpeta de capturas o usa «Importar imágenes…».
          Una vez aquí se pueden anotar como cualquier otra.
        </p>
      {/if}
    </div>
  {:else}
    <ul class="grid">
      {#each captures as capture (capture.id)}
        {@render tarjeta(capture)}
      {/each}

      <!--
        Va dentro de la rejilla, que es lo que se desplaza: fuera de ella el
        centinela estaría siempre a la vista y pediría todas las páginas de
        golpe nada más abrir la galería.
      -->
      <li class="mas">
        <span class="cuenta">
          {captures.length} {captures.length === 1 ? 'captura' : 'capturas'}{hayMas ? ' hasta aquí' : ''}
        </span>
        {#if hayMas}
          <button type="button" class="chip" disabled={cargandoMas} onclick={() => void cargarMas()}>
            <Icono nombre="chevron-abajo" />
            {cargandoMas ? 'Cargando…' : 'Mostrar más'}
          </button>
          <span class="centinela" bind:this={centinela} aria-hidden="true"></span>
        {/if}
      </li>
    </ul>
  {/if}

  {#if open}
    <!-- Se fija aquí una sola vez: dentro de los manejadores, `open` ya no está
         acotado a «no nulo» y TypeScript no puede saber que sigue habiendo una. -->
    {@const owner = open}
    <aside class="detail">
      <header>
        <h3 class="con-icono"><Origen origen={owner.source} /> {owner.source}</h3>
        <button type="button" class="btn btn-sutil btn-compacto" onclick={() => (openId = null)} aria-label="Cerrar">
          ✕
        </button>
      </header>

      <dl>
        <div><dt>Fecha</dt><dd class="data">{whenOf(owner)}</dd></div>
        <div><dt>Tamaño</dt><dd class="data">{owner.width} × {owner.height} px</dd></div>
        <div><dt>Archivo</dt><dd class="data">{sizeOf(owner)}</dd></div>
        <div><dt>Espacio</dt><dd>{nombreDeEspacio(owner.workspace)}</dd></div>
      </dl>

      <p class="path data selectable" title={owner.path}>{owner.path}</p>

      <!--
        Decirlo cuando la marca está dentro del archivo (HU-32).

        Sin esto no hay forma de entender por qué unas capturas se quedan con la
        marca al apagarla y otras no. No es un detalle técnico: es lo único que
        explica una diferencia que se ve.
      -->
      {#if owner.watermark !== null}
        <p class="avisoMarca">
          Esta captura tiene «{owner.watermark}» estampado dentro del archivo, de una versión
          anterior de Snat. No se puede quitar, y por eso no se le pinta la marca de ahora encima.
        </p>
      {/if}

      {#if owner.edits !== null}
        <p class="hint">Tiene una edición guardada. El archivo sigue siendo el original.</p>
      {/if}

      {#if owner.text !== null}
        <p class="eyebrow">Texto reconocido</p>
        {#if owner.text.trim() === ''}
          <p class="ocr empty">No se encontró texto legible en esta captura.</p>
        {:else}
          <p class="ocr">{owner.text}</p>
        {/if}
      {/if}

      <p class="eyebrow">Etiquetas</p>
      <div class="tag-editor">
        {#each owner.tags as name (name)}
          <button
            type="button"
            class="chip removable"
            title="Quitar «{name}»"
            onclick={() => act(() => removeTag(owner.id, name))}
          >
            {name} ✕
          </button>
        {/each}
        <input
          class="new-tag"
          placeholder="Añadir…"
          bind:value={draftTag}
          onkeydown={(event) => {
            if (event.key === 'Enter') commitTag(owner)
          }}
          onblur={() => commitTag(owner)}
        />
      </div>

      <div class="actions">
        {#if canRecognize}
          <button
            type="button"
            disabled={recognizing === owner.id}
            title="Lee el texto de la imagen y lo deja buscable"
            onclick={async () => {
              recognizing = owner.id
              try {
                await act(() => recognizeText(owner.id))
              } finally {
                recognizing = null
              }
            }}
            class="btn btn-compacto"
          >
            <Icono nombre="ocr" />
            {recognizing === owner.id ? 'Leyendo…' : owner.text ? 'Releer texto' : 'Extraer texto'}
          </button>
        {/if}
        <button
          type="button"
          class="btn btn-compacto"
          title="Ver la captura entera, y su versión editada si la tiene, sin abrir el editor"
          onclick={() => mira(owner.id)}
        >
          <Icono nombre="lupa" />
          Ver
        </button>
        <button
          type="button"
          disabled={editingId === owner.id}
          title="Abre la captura en el editor para anotarla"
          onclick={() => void anota(owner.id)}
          class="btn btn-compacto"
        >
          <Icono nombre="editar" />
          {editingId === owner.id ? 'Abriendo…' : 'Anotar'}
        </button>
        <!--
          «Editar código» solo sale en las imágenes que Snat fabricó desde
          código (HU-39): son las únicas que llevan el texto del que salieron, y
          por tanto las únicas en las que cambiar una línea y volver a dibujar
          la imagen significa algo.
        -->
        {#if owner.snippet !== null}
          <button
            type="button"
            class="btn btn-compacto"
            title="Abre el código de esta imagen para cambiarlo y volver a dibujarla"
            onclick={() => oneditcode(owner.id, owner.snippet ?? '')}
          >
            <Icono nombre="codigo" />
            Editar código
          </button>
        {/if}
        <button
          type="button"
          title="Copiar la captura tal como se tomó, sin lo dibujado"
          onclick={() =>
            act(async () => {
              // El archivo de la biblioteca está limpio: la marca es una capa
              // que solo se ve en pantalla. Al copiar hay que componerla —salvo
              // en las que ya la llevan quemada dentro, donde ponerla otra vez
              // haría dos—. Ver `copy_capture`.
              await copyCapture(owner.path, owner.watermark === null)
              copiadoDetalle = true
            })}
          class="btn btn-compacto"
        >
          <Icono nombre="copiar" />
          Copiar original
        </button>
        <!--
          La versión editada solo se ofrece cuando existe (HU-34). Con una
          edición guardada por una versión anterior de Snat hay documento pero
          no imagen: el botón se ve, deshabilitado, y el título dice qué hacer.
          Esconderlo dejaría al usuario buscando algo que la galería promete.
        -->
        {#if owner.edits !== null}
          <button
            type="button"
            disabled={owner.edited === null}
            title={owner.edited === null
              ? 'Esta edición se guardó con una versión anterior: ábrela con «Anotar» y pulsa «Guardar edición» para poder copiarla'
              : 'Copiar la imagen con la edición guardada'}
            onclick={() =>
              act(async () => {
                await copyEdited(owner.id)
                copiadoDetalle = true
              })}
            class="btn btn-compacto"
          >
            <Icono nombre="copiar" />
            Copiar editado
          </button>
        {/if}
        <button
          type="button"
          class="btn btn-compacto"
          onclick={() => act(() => openPath(owner.path))}
        >
          <Icono nombre="abrir" />
          Abrir
        </button>
        <button
          type="button"
          class="btn btn-compacto"
          onclick={() => act(() => revealInExplorer(owner.path))}
        >
          <Icono nombre="carpeta" />
          Ver en la carpeta
        </button>
        <button
          type="button"
          class="btn btn-compacto btn-peligro"
          title="La quita de la biblioteca; el archivo se queda donde está"
          onclick={() => {
            openId = null
            void act(() => forgetCapture(owner.id, false))
          }}
        >
          <Icono nombre="quitar" />
          Quitar del índice
        </button>
        <!--
          El aviso va el último, no junto a los botones de copiar: aparece y
          desaparece, y en medio de la fila empujaba de sitio a «Quitar del
          índice», que es el botón que menos debe moverse de todos.
        -->
        {#if copiadoDetalle}
          <span class="copiado-aviso" role="status">Copiada</span>
        {/if}
      </div>
    </aside>
  {/if}

  {#if viendo !== null}
    <Visor
      capturas={visibles}
      indice={viendo}
      {marca}
      {logo}
      {onerror}
      onclose={() => (viendo = null)}
      onnavegar={(indice) => (viendo = indice)}
      onanotar={(id) => {
        viendo = null
        void anota(id)
      }}
    />
  {/if}
</div>

<style>
  .library {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    flex: 1;
    min-height: 0;
    /* Para anclar el aviso de soltar, que va por encima de la rejilla. */
    position: relative;
  }

  .library.dropping {
    outline: 2px dashed var(--action);
    outline-offset: var(--space-2);
    border-radius: var(--radius);
  }

  .drop-hint {
    position: absolute;
    inset-inline: 0;
    top: 0;
    z-index: 5;
    margin: 0;
    padding: var(--space-3);
    text-align: center;
    font-weight: 600;
    color: var(--snat-red-text);
    background: var(--surface-2);
    border: 1px solid var(--action);
    border-radius: var(--radius);
  }

  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  /* La lupa se superpone dentro del campo y el texto se aparta para dejarle
     sitio. `pointer-events: none` para que pulsar sobre ella enfoque el campo. */
  .buscador {
    position: relative;
    display: flex;
    flex: 1;
    min-width: 18ch;
    align-items: center;
  }

  .buscador :global(.lupa) {
    position: absolute;
    left: var(--space-3);
    color: var(--text-muted);
    pointer-events: none;
  }

  .search {
    width: 100%;
    padding-left: calc(var(--space-3) + 20px + var(--space-2));
  }

  /* Espacios de trabajo (HU-31). */

  /* El rótulo dice de qué es la fila: sin él, dos filas de botones redondos
     seguidas parecen la misma lista partida en dos. */
  .rotulo {
    color: var(--text-muted);
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  /* Los tres botones de la vista van pegados, como una sola pieza con tres
     posiciones: así se lee que son excluyentes y no tres acciones sueltas. */
  .vistas {
    display: inline-flex;
    gap: 2px;
  }

  .new-workspace {
    width: 18ch;
    padding: var(--space-1) var(--space-3);
    background: var(--surface-1);
    border: 1px dashed var(--line-strong);
    border-radius: 999px;
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  /* La confirmación se separa de los avisos corrientes: es lo único de esta
     pantalla que puede borrar archivos, y leerla como un mensaje más es
     exactamente lo que no debe pasar. */
  /* El aviso de la marca quemada: no es un error, es una explicación, así que
     no lleva el rojo de los peligros. */
  .avisoMarca {
    color: var(--text-secondary);
    font-size: var(--text-sm);
    border-left: 2px solid var(--line-strong);
    padding-left: var(--space-2);
  }

  .confirmacion {
    border: 1px solid var(--snat-red);
    border-radius: var(--radius);
    padding: var(--space-2) var(--space-3);
  }

  .exported {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: baseline;
    margin: 0;
    padding: var(--space-2) var(--space-3);
    background: var(--surface-2);
    border-left: 3px solid var(--snat-red);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  /* Panel de narración (HU-14). */
  .narration {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-3);
    background: var(--surface-2);
    border-radius: var(--radius);
  }

  .narration video {
    /* El montaje puede ser de un escritorio 4K; se encaja sin desbordar y sin
       estirarlo, que dejaría las capturas ilegibles. */
    align-self: center;
    max-width: 100%;
    max-height: 46vh;
    background: var(--surface-3, #000);
    border-radius: var(--radius);
  }

  .narration .hint {
    margin: 0;
  }

  .narration .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: var(--space-4);
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  /*
   * La vista por espacios (HU-31): lo que se desplaza es el conjunto de
   * secciones, no cada rejilla. Con cada rejilla desplazándose por su cuenta
   * habría cinco barras de scroll, una por espacio, y ninguna sería la de la
   * página.
   */
  .secciones {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    overflow-y: auto;
    min-height: 0;
  }

  .grid.plana {
    overflow: visible;
  }

  .seccion {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  /* La cabecera de la sección lleva una línea por debajo, que es lo que separa
     un espacio del siguiente cuando las dos rejillas tienen el mismo aspecto. */
  .seccion-cabecera {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: baseline;
    padding-bottom: var(--space-2);
    border-bottom: 1px solid var(--line);
  }

  /* El espacio en el que se trabaja lleva la línea en rojo: es el único de la
     lista en el que va a entrar algo. */
  .seccion.activa .seccion-cabecera {
    border-bottom-color: var(--snat-red);
  }

  .seccion-cabecera h3 {
    margin: 0;
    font-size: var(--text-base, 1rem);
  }

  .seccion-cabecera .cuenta {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  /* El pie de la rejilla: cuántas se ven y cómo pedir más (incidencia 0007). */
  .mas {
    display: flex;
    gap: var(--space-3);
    align-items: center;
    justify-content: center;
    grid-column: 1 / -1;
    padding: var(--space-3) 0;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .centinela {
    width: 1px;
    height: 1px;
  }

  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .shot {
    display: flex;
    align-items: center;
    justify-content: center;
    aspect-ratio: 4 / 3;
    padding: 0;
    background: var(--surface-1);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    overflow: hidden;
    /* La capa de la marca se posiciona contra esto; sin ello se iría a buscar
       el primer antepasado posicionado y acabaría sobre la cuadrícula entera. */
    position: relative;
  }

  .per-slide {
    display: flex;
    gap: var(--space-1);
    align-items: center;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .title {
    width: 18ch;
    padding: 2px var(--space-2);
    background: var(--surface-1);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-xs);
  }

  .per-slide input {
    width: 5ch;
    padding: 2px var(--space-1);
    background: var(--surface-1);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-xs);
  }

  .pick {
    position: absolute;
    top: var(--space-1);
    left: var(--space-1);
    z-index: 1;
    display: flex;
    gap: var(--space-1);
    align-items: center;
    padding: 2px var(--space-1);
    background: color-mix(in srgb, var(--surface-1) 85%, transparent);
    border-radius: var(--radius);
  }

  .order {
    color: var(--snat-red-text);
    font-size: var(--text-xs);
  }

  /* El botón de ver, en la esquina opuesta a la casilla. Casi invisible hasta
     que el ratón pasa por la tarjeta: en una rejilla de sesenta, sesenta lupas
     fijas serían más ruido que ayuda. */
  .ver {
    position: absolute;
    top: var(--space-1);
    right: var(--space-1);
    z-index: 1;
    display: flex;
    padding: 2px;
    background: color-mix(in srgb, var(--surface-1) 85%, transparent);
    border: none;
    border-radius: var(--radius);
    color: var(--text-secondary);
    opacity: 0;
    transition: opacity var(--salida);
  }

  .card:hover .ver,
  .ver:focus-visible {
    opacity: 1;
  }

  .ver:hover {
    color: var(--text-primary);
  }

  .card.selected .shot {
    border-color: var(--snat-red);
  }

  /* El sello de «Editada», abajo a la izquierda de la miniatura: lejos de la
     casilla y de la lupa, y fuera de la esquina donde suele ir la marca. */
  .sello-editada {
    position: absolute;
    bottom: var(--space-1);
    left: var(--space-1);
    padding: 1px var(--space-2);
    background: color-mix(in srgb, var(--surface-1) 85%, transparent);
    border-radius: 999px;
    color: var(--snat-red-text);
    font-size: var(--text-xs);
  }

  .shot img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .missing {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    align-items: center;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .meta {
    display: flex;
    gap: var(--space-2);
    align-items: baseline;
    justify-content: space-between;
  }

  .when {
    display: inline-flex;
    gap: var(--space-1);
    align-items: center;
    color: var(--text-secondary);
    font-size: var(--text-xs);
  }

  /* Ya no es el carácter ★ sino un icono, así que no lleva tamaño de letra:
     el botón se ciñe al dibujo y el color lo hereda el `currentColor`. */
  .star {
    padding: 0;
    background: none;
    border: none;
    /* Apagada casi no se ve; encendida es lo único rojo de la tarjeta. */
    color: var(--text-muted);
    line-height: 1;
  }

  .star.on {
    color: var(--snat-red);
  }

  .tags {
    display: flex;
    gap: var(--space-1);
    align-items: center;
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .detail {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-4);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
  }

  .detail header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }

  .detail h3 {
    margin: 0;
    font-size: var(--text-base, 1rem);
  }

  .detail dl {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-4);
    margin: 0;
  }

  .detail dt {
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .detail dd {
    margin: 0;
    font-size: var(--text-sm);
  }

  .path {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  /* Confirmación breve de «Copiada», junto a los botones del detalle. */
  .copiado-aviso {
    align-self: center;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .ocr {
    max-height: 8em;
    margin: 0;
    padding: var(--space-2);
    background: var(--surface-1);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
    overflow-y: auto;
    white-space: pre-wrap;
  }

  .ocr.empty {
    color: var(--text-muted);
    font-style: italic;
  }

  .tag-editor {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  .new-tag {
    width: 12ch;
    padding: var(--space-1) var(--space-2);
    background: var(--surface-1);
    border: 1px dashed var(--line-strong);
    border-radius: 999px;
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-2);
  }

  .note {
    margin: 0;
    color: var(--text-secondary);
  }

  /* El aspecto lo pone `.vacio`. Lo propio de este es ocupar el hueco que queda
     bajo las barras de filtro, en vez de ceñirse a su contenido. */
  .placeholder {
    flex: 1;
  }
</style>
