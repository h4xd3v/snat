<script lang="ts">
  /**
   * Galería de la biblioteca de capturas (HU-25, HU-26).
   *
   * Muestra miniaturas, no las capturas a tamaño real: la imagen vive en la
   * carpeta que elija el usuario, y darle al WebView acceso a toda esa carpeta
   * solo para enseñarla saldría caro. Ver a tamaño completo abre el archivo con
   * el visor del sistema.
   */
  import {
    addTag,
    addToAlbum,
    assetUrl,
    applyTemplate,
    buildSlideshow,
    cancelNarration,
    editCapture,
    compositionTemplates,
    combineCaptures,
    copyCapture,
    copyEdited,
    createAlbum,
    deleteAlbum,
    exportPdf,
    forgetCapture,
    forgetCaptures,
    importImages,
    listAlbums,
    listTags,
    ocrAvailable,
    openPath,
    recognizeText,
    removeFromAlbum,
    removeTag,
    renameAlbum,
    revealInExplorer,
    scanCaptureFolder,
    searchLibrary,
    setFavorite,
    stageVideo,
    startNarration,
    stopNarration,
  } from './ipc'
  import {
    toAppError,
    type Album,
    type AppError,
    type Capture,
    type CaptureOutcome,
    type CompositionTemplate,
    type ImportSummary,
    type TagCount,
    type WatermarkConfig,
  } from './types'
  import Icono from './icons/Icono.svelte'
  import Marca from './Marca.svelte'
  import MenuBuscable from './MenuBuscable.svelte'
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
  }

  let { onerror, onedit, oneditcode, marca, logo, refresco = 0 }: Props = $props()

  let captures = $state<Capture[]>([])
  let tags = $state<TagCount[]>([])
  let search = $state('')
  let activeTag = $state<string | null>(null)
  /**
   * Álbumes de proyecto y cuál se está mirando (HU-31).
   *
   * `activeAlbum` guarda el identificador y no el nombre porque el álbum se
   * puede renombrar: con el nombre, cambiarlo dejaría la vista mirando a un
   * proyecto que ya no se llama así.
   */
  let albums = $state<Album[]>([])
  let activeAlbum = $state<number | null>(null)
  /** Nombre que se está escribiendo para crear un álbum, o `null` si no se está creando. */
  let draftAlbum = $state<string | null>(null)
  /** Álbum cuyo nombre se está editando. */
  let renamingAlbum = $state<number | null>(null)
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

  const open = $derived(captures.find((capture) => capture.id === openId) ?? null)
  const filtered = $derived(
    search.trim() !== '' || activeTag !== null || activeAlbum !== null || favoritesOnly,
  )
  /** El álbum que se está mirando, si hay uno (HU-31). */
  const album = $derived(albums.find((each) => each.id === activeAlbum) ?? null)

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

  $effect(() => {
    // Estas cinco lecturas son las que disparan una búsqueda nueva.
    void search
    void activeTag
    void activeAlbum
    void favoritesOnly
    void refresco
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

  /** Los filtros vigentes, en el formato que espera el backend. */
  function consulta() {
    return {
      text: search.trim() === '' ? null : search,
      tag: activeTag,
      album: activeAlbum,
      favoritesOnly,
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

  async function reload() {
    loading = true
    try {
      // Con los mismos filtros se vuelve a traer **lo que ya se veía**, no
      // solo la primera página: releer tras guardar una edición no puede
      // dejar al usuario otra vez arriba del todo con lo demás desaparecido.
      const clave = JSON.stringify(consulta())
      const cuantas = clave === filtrosCargados ? Math.max(PAGINA, captures.length) : PAGINA
      filtrosCargados = clave

      const [paginas, etiquetas, albumes] = await Promise.all([
        traePaginas(cuantas),
        listTags(),
        listAlbums(),
      ])
      captures = paginas.lista
      hayMas = paginas.llena
      tags = etiquetas
      albums = albumes

      // Si el álbum que se estaba mirando ya no está —lo borró esta misma
      // pantalla, o otra ventana—, se vuelve a la biblioteca entera. Sin esto
      // la galería se quedaría vacía filtrando por un álbum inexistente, sin
      // nada en la interfaz que explicara por qué.
      if (activeAlbum !== null && !albums.some((each) => each.id === activeAlbum)) {
        activeAlbum = null
      }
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

  /** Ejecuta una acción y refresca; los fallos se muestran sin romper la vista. */
  async function act(run: () => Promise<unknown>) {
    try {
      await run()
      await reload()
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
    activeAlbum = null
    favoritesOnly = false
  }

  // --- Álbumes de proyecto (HU-31) ---

  /** Crea el álbum que se está escribiendo y lo deja abierto. */
  async function addAlbum() {
    const name = (draftAlbum ?? '').trim()
    if (name === '') {
      draftAlbum = null
      return
    }

    try {
      // **No se abre** nada más crearlo, aunque la tentación sea esa.
      //
      // Se probó al revés y el flujo salía roto: el álbum nace vacío, así que
      // abrirlo deja la galería sin nada justo cuando el usuario va a elegir
      // qué meter dentro. Habría que salir del álbum para poder llenarlo.
      //
      // Creándolo sin abrirlo, aparece en la fila y lo siguiente que se ve son
      // las capturas de siempre, listas para marcar y mandar al álbum nuevo.
      await createAlbum(name)
      draftAlbum = null
      await reload()
    } catch (failure) {
      onerror(toAppError(failure))
    }
  }

  /** Guarda el nombre que se está editando. */
  async function saveRename(id: number) {
    const name = renameDraft.trim()
    if (name === '') {
      renamingAlbum = null
      return
    }

    try {
      await renameAlbum(id, name)
      renamingAlbum = null
      await reload()
    } catch (failure) {
      onerror(toAppError(failure))
    }
  }

  /**
   * Borra el álbum abierto tras confirmarlo.
   *
   * La confirmación dice **lo que no va a pasar**: las capturas se quedan. Sin
   * eso, «¿borrar el álbum?» delante de una cuadrícula de fotos se lee como si
   * fuera a llevárselas.
   */
  async function removeAlbum(target: Album) {
    const seguro = confirm(
      `¿Borrar el álbum «${target.name}»?\n\n` +
        `Sus ${target.total} ${target.total === 1 ? 'captura sigue' : 'capturas siguen'} ` +
        `en la biblioteca: solo se deshace la agrupación.`,
    )
    if (!seguro) return

    await act(() => deleteAlbum(target.id))
  }

  /** Mete lo marcado en un álbum. */
  async function fileChosen(target: number) {
    if (chosen.length === 0) return

    await act(async () => {
      await addToAlbum(target, chosen)
      chosen = []
    })
  }

  /** Saca lo marcado del álbum que se está mirando. */
  async function unfileChosen() {
    if (activeAlbum === null || chosen.length === 0) return

    const target = activeAlbum
    await act(async () => {
      await removeFromAlbum(target, chosen)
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

<div class="library" class:dropping>
  {#if dropping}
    <!-- Sin esta señal, arrastrar sobre la ventana no da ninguna pista de que
         soltar vaya a hacer algo, y el gesto se queda sin descubrir. -->
    <p class="drop-hint" role="status">Suelta las imágenes para añadirlas a la biblioteca</p>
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
    Los álbumes van en su propia fila y no mezclados con las etiquetas (HU-31).

    Se parecen lo bastante como para confundirlos —los dos son botones que
    filtran— y hacen cosas distintas: la etiqueta describe una captura, el álbum
    reúne un proyecto. En la misma fila, «Rimac» etiqueta y «Rimac» álbum serían
    dos botones idénticos con efectos distintos.
  -->
  <!--
    Los álbumes van aparte de las etiquetas (HU-31): se parecen —los dos
    filtran— pero la etiqueta describe una captura y el álbum reúne un proyecto.

    Y como las etiquetas, en un desplegable buscable en vez de un chip cada uno,
    por el mismo motivo de que no escalaba. Renombrar y borrar dejaron de ser
    acciones sobre un chip (doble clic sobre algo que ya no existe) y pasan a ser
    botones fijos del álbum que se está mirando: aparecen solo cuando hay uno
    activo, así que la barra no crece con el número de álbumes.
  -->
  <div class="filters albums">
    <span class="rotulo">Álbumes</span>

    {#if albums.length > 0}
      <MenuBuscable
        label="Álbum"
        placeholder="Buscar álbum…"
        opciones={albums.map((a) => ({ id: String(a.id), label: a.name, count: a.total }))}
        selectedId={activeAlbum === null ? null : String(activeAlbum)}
        onelegir={(id) => (activeAlbum = id === null ? null : Number(id))}
      />
    {/if}

    {#if draftAlbum === null}
      <button
        type="button"
        class="chip"
        title="Agrupa capturas por proyecto para ver solo las de uno"
        onclick={() => (draftAlbum = '')}
      >
        <Icono nombre="agregar-chico" />
        Álbum
      </button>
    {:else}
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="new-album"
        value={draftAlbum}
        maxlength="60"
        placeholder="Nombre del proyecto"
        aria-label="Nombre del álbum nuevo"
        autofocus
        oninput={(event) => (draftAlbum = event.currentTarget.value)}
        onkeydown={(event) => {
          if (event.key === 'Enter') void addAlbum()
          if (event.key === 'Escape') draftAlbum = null
        }}
        onblur={() => void addAlbum()}
      />
    {/if}

    {#if album !== null}
      {#if renamingAlbum === album.id}
        <input
          class="new-album"
          value={renameDraft}
          maxlength="60"
          aria-label="Nuevo nombre del álbum"
          oninput={(event) => (renameDraft = event.currentTarget.value)}
          onkeydown={(event) => {
            if (event.key === 'Enter') void saveRename(album.id)
            if (event.key === 'Escape') renamingAlbum = null
          }}
          onblur={() => void saveRename(album.id)}
        />
      {:else}
        <button
          type="button"
          class="chip"
          title="Cambiar el nombre de «{album.name}»"
          onclick={() => {
            renamingAlbum = album.id
            renameDraft = album.name
          }}
        >
          Renombrar
        </button>
      {/if}

      <button
        type="button"
        class="btn btn-sutil btn-compacto"
        title="Deshace la agrupación. Las capturas se quedan en la biblioteca."
        onclick={() => void removeAlbum(album)}
      >
        Borrar «{album.name}»
      </button>
    {/if}
  </div>

  <div class="filters">
    {#if chosen.length > 0}
      <span class="rotulo">{chosen.length} marcada{chosen.length === 1 ? '' : 's'}</span>

      <!--
        «Mover a un álbum» también era un botón por álbum, y crecía igual. Mismo
        desplegable, en modo acción: no marca ninguno como activo —por eso
        `selectedId={null}`— y cada elección mete las marcadas y cierra.
      -->
      {#if albums.some((a) => a.id !== activeAlbum)}
        <MenuBuscable
          label="Mover a…"
          placeholder="Buscar álbum…"
          opciones={albums
            .filter((a) => a.id !== activeAlbum)
            .map((a) => ({ id: String(a.id), label: a.name, count: a.total }))}
          selectedId={null}
          onelegir={(id) => {
            if (id !== null) void fileChosen(Number(id))
          }}
        />
      {/if}

      {#if album !== null}
        <button
          type="button"
          class="chip"
          title="Las saca de este álbum. Siguen en la biblioteca."
          onclick={() => void unfileChosen()}
        >
          Sacar de «{album.name}»
        </button>
      {/if}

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

    {#if captures.length > 0}
      <button
        type="button"
        class="chip"
        disabled={exporting}
        title="Junta en un PDF todo lo que se ve ahora, una captura por página"
        onclick={async () => {
          exporting = true
          try {
            lastPdf = await exportPdf(captures.map((capture) => capture.id))
          } catch (failure) {
            onerror(toAppError(failure))
          } finally {
            exporting = false
          }
        }}
      >
        {exporting ? 'Exportando…' : `PDF (${captures.length})`}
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

  {#if loading && captures.length === 0}
    <p class="note">Cargando la biblioteca…</p>
  {:else if captures.length === 0}
    <div class="vacio placeholder">
      {#if filtered}
        <Icono nombre="buscar-grande" />
        <p>Ninguna captura coincide con estos filtros.</p>
        <button type="button" class="btn btn-sutil" onclick={clearFilters}>
          <Icono nombre="filtrar-chico" />
          Quitar filtros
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
        <li class="card" class:selected={openId === capture.id}>
          <label class="pick" title="Marcar para combinar, meter en un álbum o quitar (HU-21, HU-31)">
            <input
              type="checkbox"
              checked={chosen.includes(capture.id)}
              onchange={() => toggleChosen(capture.id)}
            />
            {#if chosen.includes(capture.id)}
              <span class="order data">{chosen.indexOf(capture.id) + 1}</span>
            {/if}
          </label>
          <button
            type="button"
            class="shot"
            onclick={() => (openId = openId === capture.id ? null : capture.id)}
            aria-label="Detalles de la captura de {capture.source} del {whenOf(capture)}"
          >
            {#if capture.thumbnail}
              <img src={assetUrl(capture.thumbnail)} alt="" loading="lazy" />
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
            <span class="when data">{whenOf(capture)}</span>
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
        <h3>{owner.source}</h3>
        <button type="button" class="btn btn-sutil btn-compacto" onclick={() => (openId = null)} aria-label="Cerrar">
          ✕
        </button>
      </header>

      <dl>
        <div><dt>Fecha</dt><dd class="data">{whenOf(owner)}</dd></div>
        <div><dt>Tamaño</dt><dd class="data">{owner.width} × {owner.height} px</dd></div>
        <div><dt>Archivo</dt><dd class="data">{sizeOf(owner)}</dd></div>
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
          disabled={editingId === owner.id}
          title="Abre la captura en el editor para anotarla"
          onclick={async () => {
            editingId = owner.id
            try {
              onedit(await editCapture(owner.id))
            } catch (failure) {
              onerror(toAppError(failure))
            } finally {
              editingId = null
            }
          }}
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

  /* Álbumes de proyecto (HU-31). */

  /* El rótulo dice de qué es la fila: sin él, dos filas de botones redondos
     seguidas parecen la misma lista partida en dos. */
  .rotulo {
    color: var(--text-muted);
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }

  .new-album {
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

  .card.selected .shot {
    border-color: var(--snat-red);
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
    color: var(--text-secondary);
  }

  /* El aspecto lo pone `.vacio`. Lo propio de este es ocupar el hueco que queda
     bajo las barras de filtro, en vez de ceñirse a su contenido. */
  .placeholder {
    flex: 1;
  }
</style>
