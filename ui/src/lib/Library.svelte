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
    assetUrl,
    applyTemplate,
    buildSlideshow,
    cancelNarration,
    editCapture,
    compositionTemplates,
    combineCaptures,
    exportPdf,
    forgetCapture,
    importImages,
    listTags,
    ocrAvailable,
    openPath,
    recognizeText,
    removeTag,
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
    type AppError,
    type Capture,
    type CaptureOutcome,
    type CompositionTemplate,
    type ImportSummary,
    type TagCount,
  } from './types'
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
  }

  let { onerror, onedit }: Props = $props()

  let captures = $state<Capture[]>([])
  let tags = $state<TagCount[]>([])
  let search = $state('')
  let activeTag = $state<string | null>(null)
  let favoritesOnly = $state(false)
  let loading = $state(true)
  /** Captura cuyo panel de detalle está abierto. */
  let openId = $state<number | null>(null)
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
  const filtered = $derived(search.trim() !== '' || activeTag !== null || favoritesOnly)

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
    // Estas tres lecturas son las que disparan una búsqueda nueva.
    void search
    void activeTag
    void favoritesOnly
    void reload()
  })

  async function reload() {
    loading = true
    try {
      ;[captures, tags] = await Promise.all([
        searchLibrary({
          text: search.trim() === '' ? null : search,
          tag: activeTag,
          favoritesOnly,
        }),
        listTags(),
      ])
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      loading = false
    }
  }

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
    favoritesOnly = false
  }
</script>

<div class="library" class:dropping>
  {#if dropping}
    <!-- Sin esta señal, arrastrar sobre la ventana no da ninguna pista de que
         soltar vaya a hacer algo, y el gesto se queda sin descubrir. -->
    <p class="drop-hint" role="status">Suelta las imágenes para añadirlas a la biblioteca</p>
  {/if}

  <div class="filters">
    <input
      type="search"
      class="search"
      placeholder="Buscar por nombre, origen o texto…"
      bind:value={search}
      aria-label="Buscar en la biblioteca"
    />

    <button
      type="button"
      class="chip"
      class:active={favoritesOnly}
      aria-pressed={favoritesOnly}
      onclick={() => (favoritesOnly = !favoritesOnly)}
    >
      ★ Favoritas
    </button>

    <button
      type="button"
      class="chip"
      disabled={importing}
      title="Añade imágenes que Snat no capturó, para poder anotarlas. También puedes soltarlas sobre la ventana."
      onclick={chooseFiles}
    >
      {importing ? 'Añadiendo…' : 'Importar imágenes…'}
    </button>

    {#each tags as [name, count] (name)}
      <button
        type="button"
        class="chip"
        class:active={activeTag === name}
        aria-pressed={activeTag === name}
        onclick={() => (activeTag = activeTag === name ? null : name)}
      >
        {name}<span class="count">{count}</span>
      </button>
    {/each}

    {#if filtered}
      <button type="button" class="clear" onclick={clearFilters}>Quitar filtros</button>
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
      <button type="button" class="clear" onclick={() => (importNote = null)}>Entendido</button>
    </p>
  {/if}

  {#if lastVideo}
    {@const montado = lastVideo}
    <p class="exported">
      {narrated ? 'Vídeo montado y narrado.' : 'Vídeo montado.'}
      <button type="button" class="clear" onclick={() => act(() => openPath(montado))}>Abrir</button>
      <button type="button" class="clear" onclick={() => act(() => revealInExplorer(montado))}>
        Ver en la carpeta
      </button>
      {#if !narrationSrc}
        <button
          type="button"
          class="clear"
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
          class="clear"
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
              class="clear"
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
            <button type="button" class="clear" onclick={() => (narrationSrc = null)}>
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
      <button type="button" class="clear" onclick={() => act(() => openPath(written))}>
        Abrir
      </button>
      <button type="button" class="clear" onclick={() => act(() => revealInExplorer(written))}>
        Ver en la carpeta
      </button>
      <button type="button" class="clear" onclick={() => (lastPdf = null)}>Descartar</button>
    </p>
  {/if}

  {#if loading && captures.length === 0}
    <p class="note">Cargando la biblioteca…</p>
  {:else if captures.length === 0}
    <div class="placeholder">
      {#if filtered}
        <p>Ninguna captura coincide con estos filtros.</p>
        <button type="button" class="clear" onclick={clearFilters}>Quitar filtros</button>
      {:else}
        <p>La biblioteca está vacía.</p>
        <p class="hint">
          Cada captura que se guarde en disco aparecerá aquí. Las que solo van al
          portapapeles no dejan archivo que catalogar.
        </p>
        <p class="hint">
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
          <label class="pick" title="Marcar para combinar (HU-21)">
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
            {:else}
              <span class="missing">sin miniatura</span>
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
              ★
            </button>
          </div>

          {#if capture.tags.length > 0}
            <p class="tags">{capture.tags.join(' · ')}</p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if open}
    <!-- Se fija aquí una sola vez: dentro de los manejadores, `open` ya no está
         acotado a «no nulo» y TypeScript no puede saber que sigue habiendo una. -->
    {@const owner = open}
    <aside class="detail">
      <header>
        <h3>{owner.source}</h3>
        <button type="button" class="clear" onclick={() => (openId = null)} aria-label="Cerrar">
          ✕
        </button>
      </header>

      <dl>
        <div><dt>Fecha</dt><dd class="data">{whenOf(owner)}</dd></div>
        <div><dt>Tamaño</dt><dd class="data">{owner.width} × {owner.height} px</dd></div>
        <div><dt>Archivo</dt><dd class="data">{sizeOf(owner)}</dd></div>
      </dl>

      <p class="path data" title={owner.path}>{owner.path}</p>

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
          >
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
        >
          {editingId === owner.id ? 'Abriendo…' : 'Anotar'}
        </button>
        <button type="button" onclick={() => act(() => openPath(owner.path))}>Abrir</button>
        <button type="button" onclick={() => act(() => revealInExplorer(owner.path))}>
          Ver en la carpeta
        </button>
        <button
          type="button"
          class="danger"
          title="La quita de la biblioteca; el archivo se queda donde está"
          onclick={() => {
            openId = null
            void act(() => forgetCapture(owner.id, false))
          }}
        >
          Quitar del índice
        </button>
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

  .search {
    flex: 1;
    min-width: 18ch;
    padding: var(--space-2) var(--space-3);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-primary);
  }

  .chip {
    display: inline-flex;
    gap: var(--space-1);
    align-items: center;
    padding: var(--space-1) var(--space-3);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .chip:hover {
    color: var(--text-primary);
  }

  .chip.active {
    background: color-mix(in srgb, var(--snat-red) 18%, transparent);
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .chip .count {
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .clear {
    padding: 0;
    background: none;
    border: none;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    text-decoration: underline;
    text-underline-offset: 3px;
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

  .actions button {
    padding: var(--space-2) var(--space-3);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  .actions button:hover {
    border-color: var(--snat-red);
  }

  .actions .danger:hover {
    color: var(--snat-red-text);
  }

  .note,
  .placeholder {
    color: var(--text-secondary);
  }

  .placeholder {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    align-items: center;
    justify-content: center;
    flex: 1;
    padding: var(--space-6);
    background: var(--surface-1);
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-lg);
    text-align: center;
  }

  .placeholder p {
    margin: 0;
  }

  .placeholder .hint {
    max-width: 46ch;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }
</style>
