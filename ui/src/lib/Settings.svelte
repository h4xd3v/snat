<script lang="ts">
  /** Ajustes de captura, salida y atajos. */
  import { open } from '@tauri-apps/plugin-dialog'
  import { onMount } from 'svelte'

  import HotkeyField from './HotkeyField.svelte'
  import {
    addLogo,
    applyWatermarkToLibrary,
    assetUrl,
    cameras,
    countWithoutWatermark,
    listLogos,
    removeLogo,
  } from './ipc'
  import { toAppError } from './types'
  import type {
    CameraCorner,
    CameraDevice,
    CameraShape,
    Config,
    ImageFormat,
    Logo,
    UploadHeader,
    VideoQuality,
    WatermarkCorner,
    WatermarkStyle,
  } from './types'

  interface Props {
    config: Config
    onchange: (config: Config) => void
  }

  let { config, onchange }: Props = $props()

  const FORMATS: { value: ImageFormat; label: string; hint: string }[] = [
    { value: 'png', label: 'PNG', hint: 'Sin pérdida. Lo mejor para texto e interfaces.' },
    { value: 'jpeg', label: 'JPEG', hint: 'Con pérdida. Archivos pequeños, texto borroso.' },
    { value: 'bmp', label: 'BMP', hint: 'Sin comprimir. Archivos enormes.' },
    {
      value: 'webp',
      label: 'WebP',
      hint: 'Sin pérdida como PNG, pero más pequeño. Algún programa viejo no lo abre.',
    },
  ]

  /**
   * Esquinas de la marca de agua.
   *
   * Van aparte de las de la cámara aunque coincidan hoy: son dos tipos
   * distintos, y unirlas ataría dos funciones que no tienen por qué cambiar a la
   * vez.
   */
  const WATERMARK_CORNERS: { value: WatermarkCorner; label: string }[] = [
    { value: 'topLeft', label: 'Arriba a la izquierda' },
    { value: 'topRight', label: 'Arriba a la derecha' },
    { value: 'bottomLeft', label: 'Abajo a la izquierda' },
    { value: 'bottomRight', label: 'Abajo a la derecha' },
  ]

  /**
   * Estilos de marca de agua, con la opacidad y el tamaño que les sientan bien.
   *
   * Los números repiten los de `WatermarkStyle` en el núcleo, que es donde
   * mandan. Aquí están para poder proponerlos al cambiar de estilo sin una ida
   * y vuelta al backend por cada clic en un desplegable.
   */
  const WATERMARK_STYLES: {
    value: WatermarkStyle
    label: string
    hint: string
    opacity: number
    scale: number
  }[] = [
    {
      value: 'discreet',
      label: 'Discreta, sin color',
      hint: 'En gris y translúcida: se ve sin tapar lo de debajo.',
      opacity: 35,
      scale: 12,
    },
    {
      value: 'logo',
      label: 'Logo en una esquina',
      hint: 'El logo con sus colores, como una firma.',
      opacity: 70,
      scale: 12,
    },
    {
      value: 'tiled',
      label: 'Repetida en diagonal',
      hint: 'Por toda la imagen; no se puede quitar recortando.',
      opacity: 12,
      scale: 14,
    },
    {
      value: 'centered',
      label: 'Grande y centrada',
      hint: 'Una sola, grande, sobre el centro de la imagen.',
      opacity: 18,
      scale: 45,
    },
  ]

  /**
   * La explicación del estilo elegido.
   *
   * El respaldo es un texto y no `WATERMARK_STYLES[0]` porque indexar una lista
   * puede dar `undefined` para el compilador, y encadenar un `?.` en la
   * plantilla solo escondería el hueco: si algún día llegara un estilo que esta
   * lista no conoce, es mejor una línea que lo diga.
   */
  const estilo = $derived(
    WATERMARK_STYLES.find((each) => each.value === config.watermark.style) ?? {
      value: config.watermark.style,
      label: config.watermark.style,
      hint: 'Estilo desconocido para esta versión de la interfaz.',
      opacity: config.watermark.opacity,
      scale: config.watermark.scale,
    },
  )
  /** `true` si el estilo elegido usa la esquina; los demás la ignoran. */
  const usaEsquina = $derived(
    config.watermark.style === 'logo' || config.watermark.style === 'discreet',
  )

  /**
   * Cambia de estilo y trae consigo su opacidad y su tamaño.
   *
   * Sin esto, pasar de una firma de esquina a la marca repetida dejaría la
   * opacidad de la firma, y la imagen quedaría cubierta de logos sólidos: el
   * usuario probaría el estilo, vería un desastre y lo descartaría sin saber
   * que solo había que mover un control.
   */
  function cambiaEstilo(value: WatermarkStyle) {
    const elegido = WATERMARK_STYLES.find((each) => each.value === value)
    if (elegido === undefined) return

    update({
      watermark: {
        ...config.watermark,
        style: value,
        opacity: elegido.opacity,
        scale: elegido.scale,
      },
    })
  }

  // --- Aplicar la marca a lo que ya estaba guardado (HU-32) ---

  /** Cuántas capturas guardadas no llevan la marca actual. */
  let sinMarca = $state<number | null>(null)
  let aplicando = $state(false)
  /** Qué pasó en la última aplicación, para decirlo sin un diálogo. */
  let notaMarca = $state<string | null>(null)

  /**
   * Relee cuántas faltan.
   *
   * Se pregunta al backend en vez de contar en la interfaz porque la respuesta
   * depende de qué logo está elegido ahora, y esa comparación vive en la
   * biblioteca.
   */
  async function cuentaPendientes() {
    try {
      sinMarca = await countWithoutWatermark()
    } catch {
      // Que no se pueda contar no es motivo para romper la pantalla de
      // ajustes; simplemente no se ofrece el botón.
      sinMarca = null
    }
  }

  $effect(() => {
    // Cambiar de logo cambia la cuenta: lo que ya llevaba el logo anterior
    // vuelve a estar pendiente.
    void config.watermark.logo
    void config.watermark.enabled
    void cuentaPendientes()
  })

  /** Estampa la marca en las capturas ya guardadas, tras confirmarlo. */
  async function aplicaALoGuardado() {
    const total = sinMarca ?? 0
    if (total === 0) return

    const seguro = confirm(
      `Se va a estampar la marca en ${total} ${total === 1 ? 'captura ya guardada' : 'capturas ya guardadas'}.\n\n` +
        'Se modifican los archivos en disco y no se puede deshacer: la imagen sin marca deja de existir.',
    )
    if (!seguro) return

    aplicando = true
    notaMarca = null
    try {
      const hechas = await applyWatermarkToLibrary()
      notaMarca =
        hechas === total
          ? `Marca aplicada a ${hechas} ${hechas === 1 ? 'captura' : 'capturas'}.`
          : `Marca aplicada a ${hechas} de ${total}. El resto no se pudo abrir o el logo no cabía; el registro dice cuáles.`
      await cuentaPendientes()
    } catch (failure) {
      logoError = toAppError(failure).message
    } finally {
      aplicando = false
    }
  }

  // --- Logos de la marca de agua (HU-32) ---

  let logos = $state<Logo[]>([])
  let busyLogo = $state(false)
  let logoError = $state<string | null>(null)

  /** Relee la lista de logos guardados. */
  async function recargaLogos() {
    try {
      logos = await listLogos()
      logoError = null
    } catch (failure) {
      // Que no se puedan leer los logos no puede tumbar los ajustes enteros: el
      // resto de opciones sigue siendo utilizable.
      logos = []
      logoError = toAppError(failure).message
    }
  }

  $effect(() => {
    void recargaLogos()
  })

  /** Pide un archivo y lo guarda como logo. */
  async function subeLogo() {
    const elegido = await open({
      multiple: false,
      title: 'Elige el logo para la marca de agua',
      // Las mismas que acepta el backend; ver `logos::EXTENSIONS`.
      filters: [{ name: 'Imágenes', extensions: ['png', 'jpg', 'jpeg', 'bmp', 'webp'] }],
    })
    if (elegido === null || Array.isArray(elegido)) return

    busyLogo = true
    try {
      const guardado = await addLogo(elegido)
      await recargaLogos()
      // Recién subido y sin ninguno elegido: se elige solo. Obligar a un
      // segundo clic para lo único que se puede querer hacer sobra.
      if (config.watermark.logo === null) {
        update({ watermark: { ...config.watermark, logo: guardado.name } })
      }
      logoError = null
    } catch (failure) {
      logoError = toAppError(failure).message
    } finally {
      busyLogo = false
    }
  }

  /** Borra un logo guardado. */
  async function borraLogo(name: string) {
    busyLogo = true
    try {
      await removeLogo(name)
      await recargaLogos()
      logoError = null
    } catch (failure) {
      logoError = toAppError(failure).message
    } finally {
      busyLogo = false
    }
  }

  const QUALITIES: { value: VideoQuality; label: string; hint: string }[] = [
    { value: 'high', label: 'Alta', hint: 'Casi sin pérdida. Archivos grandes.' },
    { value: 'balanced', label: 'Equilibrada', hint: 'El compromiso razonable.' },
    { value: 'small', label: 'Ligera', hint: 'Pequeña, con el texto algo sucio.' },
  ]

  const CORNERS: { value: CameraCorner; label: string }[] = [
    { value: 'topLeft', label: 'Arriba a la izquierda' },
    { value: 'topRight', label: 'Arriba a la derecha' },
    { value: 'bottomLeft', label: 'Abajo a la izquierda' },
    { value: 'bottomRight', label: 'Abajo a la derecha' },
  ]

  const SHAPES: { value: CameraShape; label: string }[] = [
    { value: 'rectangle', label: 'Rectángulo' },
    { value: 'circle', label: 'Círculo' },
  ]

  /**
   * Cámaras que ve el sistema (HU-09).
   *
   * Se piden una vez al abrir los ajustes. La lista vacía no es un error: un
   * sobremesa sin webcam es un sobremesa normal, y entonces la casilla se
   * deshabilita en vez de ofrecer algo que no existe.
   */
  let devices = $state<CameraDevice[]>([])

  onMount(async () => {
    devices = await cameras().catch(() => [])
  })

  /** Cambia un ajuste de la cámara sin tocar los demás. */
  function overlay(patch: Partial<Config['video']['cameraOverlay']>) {
    update({
      video: { ...config.video, cameraOverlay: { ...config.video.cameraOverlay, ...patch } },
    })
  }

  /** Cambia un ajuste de la subida sin tocar los demás (HU-28). */
  function upload(patch: Partial<Config['upload']>) {
    update({ upload: { ...config.upload, ...patch } })
  }

  /** Cambia una cabecera de la lista, o la quita si queda vacía del todo. */
  function setHeader(index: number, patch: Partial<UploadHeader>) {
    const headers = config.upload.headers.map((header, at) =>
      at === index ? { ...header, ...patch } : header,
    )
    upload({ headers })
  }

  /** Aplica un cambio parcial sin mutar el objeto que llegó por props. */
  function update(patch: Partial<Config>) {
    onchange({ ...config, ...patch })
  }

  async function chooseDirectory() {
    const chosen = await open({
      directory: true,
      multiple: false,
      defaultPath: config.output.directory,
      title: 'Carpeta donde guardar las capturas',
    })
    if (typeof chosen === 'string') {
      update({ output: { ...config.output, directory: chosen } })
    }
  }
</script>

<div class="settings">
  <section>
    <h2 class="eyebrow">Al capturar</h2>

    <label class="row">
      <span class="name">Retraso</span>
      <span class="control">
        <input
          type="range"
          min="0"
          max="60"
          value={config.capture.delaySeconds}
          oninput={(e) =>
            update({
              capture: { ...config.capture, delaySeconds: e.currentTarget.valueAsNumber },
            })}
        />
        <span class="value data">
          {config.capture.delaySeconds === 0
            ? 'sin retraso'
            : `${config.capture.delaySeconds} s`}
        </span>
      </span>
    </label>
    <p class="hint">Tiempo antes de disparar, para colocar menús o ventanas.</p>

    <label class="check">
      <input
        type="checkbox"
        checked={config.capture.includeCursor}
        onchange={(e) =>
          update({ capture: { ...config.capture, includeCursor: e.currentTarget.checked } })}
      />
      <span>Incluir el puntero del ratón</span>
    </label>
    <p class="hint">
      El puntero se dibuja encima de la captura. En la selección de región o
      ventana es el que había al abrir la selección, no el que mueves al elegir.
    </p>
  </section>

  <section>
    <h2 class="eyebrow">Al terminar</h2>

    <label class="check">
      <input
        type="checkbox"
        checked={config.output.copyToClipboard}
        onchange={(e) =>
          update({ output: { ...config.output, copyToClipboard: e.currentTarget.checked } })}
      />
      <span>Copiar al portapapeles</span>
    </label>

    <label class="check">
      <input
        type="checkbox"
        checked={config.output.autoSave}
        onchange={(e) =>
          update({ output: { ...config.output, autoSave: e.currentTarget.checked } })}
      />
      <span>Guardar el archivo</span>
    </label>

    <label class="check">
      <input
        type="checkbox"
        checked={config.output.openEditor}
        onchange={(e) =>
          update({ output: { ...config.output, openEditor: e.currentTarget.checked } })}
      />
      <span>Abrir el editor con la captura</span>
    </label>
  </section>

  <section>
    <h2 class="eyebrow">Marca de agua</h2>

    <label class="check">
      <input
        type="checkbox"
        checked={config.watermark.enabled}
        disabled={logos.length === 0}
        onchange={(e) =>
          update({ watermark: { ...config.watermark, enabled: e.currentTarget.checked } })}
      />
      <span>Estampar el logo en cada captura</span>
    </label>

    {#if logos.length === 0}
      <p class="hint">
        Sube un logo para poder activarla. Se estampa en la captura que se guarda, en la
        que se copia y en la vista previa; lo que salga del editor no se vuelve a marcar,
        porque ya la trae.
      </p>
    {/if}

    {#if logoError}
      <p class="warn" role="status">{logoError}</p>
    {/if}

    <div class="logos">
      {#each logos as logo (logo.name)}
        <div class="logo" class:chosen={config.watermark.logo === logo.name}>
          <button
            type="button"
            class="pick-logo"
            aria-pressed={config.watermark.logo === logo.name}
            title="Usar «{logo.name}» como marca de agua"
            onclick={() => update({ watermark: { ...config.watermark, logo: logo.name } })}
          >
            <img src={assetUrl(logo.path)} alt={logo.name} />
          </button>
          <span class="logo-name data" title={logo.name}>{logo.name}</span>
          <span class="logo-size data">{logo.width} × {logo.height}</span>
          <button
            type="button"
            class="clear"
            disabled={busyLogo}
            title="Borra «{logo.name}» de los logos guardados"
            onclick={() => borraLogo(logo.name)}
          >
            Borrar
          </button>
        </div>
      {/each}

      <button type="button" class="add-logo" disabled={busyLogo} onclick={subeLogo}>
        {busyLogo ? 'Guardando…' : '+ Subir un logo'}
      </button>
    </div>

    {#if config.watermark.enabled && config.watermark.logo === null}
      <p class="warn" role="status">
        Activada pero sin logo elegido: no se estampará nada hasta que marques uno.
      </p>
    {/if}

    <label class="row">
      <span class="name">Estilo</span>
      <span class="control">
        <select
          value={config.watermark.style}
          onchange={(e) => cambiaEstilo(e.currentTarget.value as WatermarkStyle)}
        >
          {#each WATERMARK_STYLES as each (each.value)}
            <option value={each.value}>{each.label}</option>
          {/each}
        </select>
      </span>
    </label>
    <p class="hint">{estilo.hint}</p>

    <!--
      La esquina solo se enseña cuando el estilo la usa (HU-32).

      Un control que no hace nada es peor que no tenerlo: quien cambia la
      esquina con la marca repetida por toda la imagen cree que ha hecho algo y
      no ha pasado nada.
    -->
    {#if usaEsquina}
      <label class="row">
        <span class="name">Esquina</span>
        <span class="control">
          <select
            value={config.watermark.corner}
            onchange={(e) =>
              update({
                watermark: { ...config.watermark, corner: e.currentTarget.value as WatermarkCorner },
              })}
          >
            {#each WATERMARK_CORNERS as corner (corner.value)}
              <option value={corner.value}>{corner.label}</option>
            {/each}
          </select>
        </span>
      </label>
    {/if}

    <label class="row">
      <span class="name">Tamaño</span>
      <span class="control">
        <input
          type="range"
          min="1"
          max="50"
          value={config.watermark.scale}
          oninput={(e) =>
            update({ watermark: { ...config.watermark, scale: e.currentTarget.valueAsNumber } })}
        />
        <span class="value data">{config.watermark.scale} % del ancho</span>
      </span>
    </label>

    <label class="row">
      <span class="name">Separación</span>
      <span class="control">
        <input
          type="range"
          min="0"
          max="25"
          value={config.watermark.margin}
          oninput={(e) =>
            update({ watermark: { ...config.watermark, margin: e.currentTarget.valueAsNumber } })}
        />
        <span class="value data">
          {config.watermark.margin === 0 ? 'pegada al borde' : `${config.watermark.margin} %`}
        </span>
      </span>
    </label>

    <label class="row">
      <span class="name">Opacidad</span>
      <span class="control">
        <input
          type="range"
          min="1"
          max="100"
          value={config.watermark.opacity}
          oninput={(e) =>
            update({ watermark: { ...config.watermark, opacity: e.currentTarget.valueAsNumber } })}
        />
        <span class="value data">{config.watermark.opacity} %</span>
      </span>
    </label>

    <!--
      Aplicar la marca a lo que ya estaba guardado (HU-32).

      Se reportó que la marca «solo se muestra para las imágenes en adelante» y
      que al ser una configuración debería valer también para las que ya
      estaban. Vale, pero no puede pasar solo al activar la casilla: reescribe
      los archivos del usuario y no hay vuelta atrás. Por eso es un botón
      aparte, que dice cuántas va a tocar antes de tocarlas.
    -->
    {#if config.watermark.enabled && config.watermark.logo !== null}
      <div class="row">
        <span class="name">Capturas ya guardadas</span>
        <span class="control">
          {#if sinMarca === null}
            <span class="hint">No se pudo consultar la biblioteca.</span>
          {:else if sinMarca === 0}
            <span class="hint">Todas llevan ya esta marca.</span>
          {:else}
            <button type="button" disabled={aplicando} onclick={() => void aplicaALoGuardado()}>
              {aplicando ? 'Aplicando…' : `Aplicar a ${sinMarca}`}
            </button>
          {/if}
        </span>
      </div>
      {#if sinMarca !== null && sinMarca > 0}
        <p class="hint">
          Modifica los archivos en disco y no se puede deshacer. Las nuevas se marcan solas.
        </p>
      {/if}
      {#if notaMarca !== null}
        <p class="hint" role="status">{notaMarca}</p>
      {/if}
    {/if}
  </section>

  <section>
    <h2 class="eyebrow">Al grabar</h2>

    <label class="row">
      <span class="name">Fotogramas</span>
      <span class="control">
        <input
          type="range"
          min="1"
          max="60"
          value={config.video.fps}
          oninput={(e) =>
            update({ video: { ...config.video, fps: e.currentTarget.valueAsNumber } })}
        />
        <span class="value data">{config.video.fps} fps</span>
      </span>
    </label>
    <p class="hint">
      Más fotogramas dan un vídeo más fluido y un archivo más grande. 30 es
      suficiente para mostrar una interfaz.
    </p>

    <label class="row">
      <span class="name">Calidad</span>
      <span class="control">
        <select
          value={config.video.quality}
          onchange={(e) =>
            update({
              video: { ...config.video, quality: e.currentTarget.value as VideoQuality },
            })}
        >
          {#each QUALITIES as option (option.value)}
            <option value={option.value}>{option.label}</option>
          {/each}
        </select>
      </span>
    </label>
    <p class="hint">
      {QUALITIES.find((option) => option.value === config.video.quality)?.hint}
    </p>

    <label class="check">
      <input
        type="checkbox"
        checked={config.video.includeCursor}
        onchange={(e) =>
          update({ video: { ...config.video, includeCursor: e.currentTarget.checked } })}
      />
      <span>Incluir el puntero en el vídeo</span>
    </label>

    <label class="check">
      <input
        type="checkbox"
        disabled={devices.length === 0}
        checked={config.video.camera}
        onchange={(e) => update({ video: { ...config.video, camera: e.currentTarget.checked } })}
      />
      <span>Superponer la cámara web</span>
    </label>

    {#if devices.length === 0}
      <p class="hint">No se ve ninguna cámara conectada.</p>
    {:else if config.video.camera}
      {#if devices.length > 1}
        <div class="row">
          <span class="name">Cámara</span>
          <span class="control">
            <select
              value={config.video.cameraIndex}
              onchange={(e) =>
                update({ video: { ...config.video, cameraIndex: Number(e.currentTarget.value) } })}
            >
              {#each devices as device (device.index)}
                <option value={device.index}>{device.label}</option>
              {/each}
            </select>
          </span>
        </div>
      {/if}

      <div class="row">
        <span class="name">Esquina</span>
        <span class="control">
          <select
            value={config.video.cameraOverlay.corner}
            onchange={(e) => overlay({ corner: e.currentTarget.value as CameraCorner })}
          >
            {#each CORNERS as option (option.value)}
              <option value={option.value}>{option.label}</option>
            {/each}
          </select>
        </span>
      </div>

      <div class="row">
        <span class="name">Silueta</span>
        <span class="control">
          <select
            value={config.video.cameraOverlay.shape}
            onchange={(e) => overlay({ shape: e.currentTarget.value as CameraShape })}
          >
            {#each SHAPES as option (option.value)}
              <option value={option.value}>{option.label}</option>
            {/each}
          </select>
        </span>
      </div>

      <div class="row">
        <span class="name">Tamaño</span>
        <span class="control">
          <input
            type="range"
            min="8"
            max="50"
            step="1"
            aria-label="Tamaño de la cámara"
            value={config.video.cameraOverlay.scale}
            onchange={(e) => overlay({ scale: Number(e.currentTarget.value) })}
          />
          <span class="data">{config.video.cameraOverlay.scale} % del ancho</span>
        </span>
      </div>
      <p class="hint">
        La cámara se coloca antes de empezar a grabar: la posición y el tamaño ya
        no cambian durante la grabación.
      </p>
    {/if}

    <label class="check">
      <input
        type="checkbox"
        checked={config.video.microphone}
        onchange={(e) =>
          update({ video: { ...config.video, microphone: e.currentTarget.checked } })}
      />
      <span>Grabar el micrófono</span>
    </label>

    <label class="check">
      <input
        type="checkbox"
        checked={config.video.systemAudio}
        onchange={(e) =>
          update({ video: { ...config.video, systemAudio: e.currentTarget.checked } })}
      />
      <span>Grabar el sonido del sistema</span>
    </label>
    <p class="hint">
      Las dos fuentes son independientes: se pueden grabar por separado o juntas.
      El sonido del sistema es lo que suena por los altavoces, sin necesidad de
      «Stereo Mix».
    </p>
  </section>

  <section>
    <h2 class="eyebrow">Enlace para compartir</h2>

    <p class="hint">
      Esta es la única función que <strong>saca tus capturas de este equipo</strong>.
      Viene apagada: hasta que escribas una dirección aquí, Snat no sube nada a
      ninguna parte. Sirve cualquier servicio que acepte un formulario con el
      archivo y conteste con el enlace: un S3 propio, una instancia self-hosted o
      un servicio de imágenes.
    </p>

    <div class="row">
      <span class="name">Dirección</span>
      <span class="control">
        <input
          class="wide"
          type="url"
          placeholder="https://ejemplo.com/subir"
          aria-label="Dirección del servicio de subida"
          value={config.upload.endpoint}
          onchange={(e) => upload({ endpoint: e.currentTarget.value.trim() })}
        />
      </span>
    </div>

    {#if config.upload.endpoint.trim() !== ''}
      <div class="row">
        <span class="name">Campo del archivo</span>
        <span class="control">
          <input
            type="text"
            placeholder="file"
            aria-label="Nombre del campo del formulario"
            value={config.upload.field}
            onchange={(e) => upload({ field: e.currentTarget.value.trim() })}
          />
        </span>
      </div>
      <p class="hint">Cómo llama tu servicio al archivo: <code>file</code>, <code>image</code>…</p>

      <div class="row">
        <span class="name">Enlace en la respuesta</span>
        <span class="control">
          <input
            type="text"
            placeholder="data.link"
            aria-label="Dónde está el enlace en la respuesta"
            value={config.upload.linkPath}
            onchange={(e) => upload({ linkPath: e.currentTarget.value.trim() })}
          />
        </span>
      </div>
      <p class="hint">
        La ruta hasta el enlace dentro del JSON, con puntos:
        <code>data.link</code>, <code>files.0.url</code>. Déjalo en blanco si tu
        servicio devuelve el enlace a secas.
      </p>

      <div class="row">
        <span class="name">Cabeceras</span>
        <span class="control">
          <button
            type="button"
            class="ghost"
            onclick={() =>
              upload({ headers: [...config.upload.headers, { name: '', value: '' }] })}
          >
            Añadir
          </button>
        </span>
      </div>

      {#each config.upload.headers as header, index (index)}
        <div class="row header">
          <span class="control">
            <input
              type="text"
              placeholder="Authorization"
              aria-label="Nombre de la cabecera"
              value={header.name}
              onchange={(e) => setHeader(index, { name: e.currentTarget.value })}
            />
            <input
              type="password"
              placeholder="valor"
              aria-label="Valor de la cabecera"
              value={header.value}
              onchange={(e) => setHeader(index, { value: e.currentTarget.value })}
            />
            <button
              type="button"
              class="ghost"
              aria-label="Quitar la cabecera"
              onclick={() =>
                upload({ headers: config.upload.headers.filter((_, at) => at !== index) })}
            >
              Quitar
            </button>
          </span>
        </div>
      {/each}
      <p class="hint">
        Aquí va la autenticación que pida tu servicio. Se guarda en tu equipo y
        no se escribe en el registro de Snat.
      </p>
    {/if}
  </section>

  <section>
    <h2 class="eyebrow">Guardar en</h2>

    <div class="row">
      <span class="name">Carpeta</span>
      <span class="control">
        <span class="path data" title={config.output.directory}>{config.output.directory}</span>
        <button type="button" class="ghost" onclick={chooseDirectory}>Cambiar…</button>
      </span>
    </div>

    <label class="row">
      <span class="name">Nombre</span>
      <span class="control">
        <input
          class="text data"
          type="text"
          value={config.output.filenameTemplate}
          onchange={(e) =>
            update({
              output: { ...config.output, filenameTemplate: e.currentTarget.value },
            })}
        />
      </span>
    </label>
    <p class="hint">
      Marcadores: <code>{'{yyyy} {MM} {dd} {HH} {mm} {ss}'}</code> y
      <code>{'{app}'}</code>.
    </p>

    <div class="row">
      <span class="name">Formato</span>
      <span class="control formats">
        {#each FORMATS as format (format.value)}
          <button
            type="button"
            class="chip"
            class:active={config.output.format === format.value}
            title={format.hint}
            onclick={() => update({ output: { ...config.output, format: format.value } })}
          >
            {format.label}
          </button>
        {/each}
      </span>
    </div>

    {#if config.output.format === 'jpeg'}
      <label class="row">
        <span class="name">Calidad</span>
        <span class="control">
          <input
            type="range"
            min="1"
            max="100"
            value={config.output.jpegQuality}
            oninput={(e) =>
              update({
                output: { ...config.output, jpegQuality: e.currentTarget.valueAsNumber },
              })}
          />
          <span class="value data">{config.output.jpegQuality}</span>
        </span>
      </label>
    {/if}
  </section>

  <section>
    <h2 class="eyebrow">Atajos globales</h2>

    <HotkeyField
      label="Pantalla completa"
      value={config.hotkeys.fullscreen}
      onchange={(v) => update({ hotkeys: { ...config.hotkeys, fullscreen: v } })}
    />
    <HotkeyField
      label="Región"
      value={config.hotkeys.region}
      onchange={(v) => update({ hotkeys: { ...config.hotkeys, region: v } })}
    />
    <HotkeyField
      label="Ventana"
      value={config.hotkeys.window}
      onchange={(v) => update({ hotkeys: { ...config.hotkeys, window: v } })}
    />
    <p class="hint">Funcionan con Snat en la bandeja. Si otra aplicación ya usa una
      combinación, Snat la omite y lo anota en el registro.</p>
  </section>

  <section>
    <h2 class="eyebrow">Arranque</h2>

    <label class="check">
      <input
        type="checkbox"
        checked={config.startMinimized}
        onchange={(e) => update({ startMinimized: e.currentTarget.checked })}
      />
      <span>Arrancar en la bandeja, sin ventana</span>
    </label>
  </section>
</div>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
    max-width: 620px;
  }

  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  h2 {
    margin: 0 0 var(--space-1);
  }

  .row {
    display: grid;
    grid-template-columns: 130px 1fr;
    gap: var(--space-3);
    align-items: center;
  }

  .name {
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .control {
    display: flex;
    gap: var(--space-3);
    align-items: center;
    min-width: 0;
  }

  /* La dirección del servicio es larga; se lleva el ancho que haya (HU-28). */
  .wide {
    flex: 1;
    min-width: 20ch;
  }

  /* Una cabecera no necesita etiqueta: sus dos campos ya se explican. */
  .row.header {
    grid-template-columns: 1fr;
  }

  .value {
    min-width: 9ch;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .path {
    flex: 1;
    overflow: hidden;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }

  .text {
    flex: 1;
    min-width: 0;
    padding: var(--space-2) var(--space-3);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  .text:focus {
    border-color: var(--snat-red);
    outline: none;
  }

  input[type='range'] {
    flex: 1;
    accent-color: var(--snat-red);
  }

  input[type='checkbox'] {
    width: 15px;
    height: 15px;
    accent-color: var(--snat-red);
  }

  .check {
    display: flex;
    gap: var(--space-3);
    align-items: center;
    font-size: var(--text-sm);
    cursor: pointer;
  }

  .formats {
    gap: var(--space-2);
  }

  .chip {
    padding: var(--space-1) var(--space-3);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .chip.active {
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .ghost {
    padding: var(--space-1) var(--space-3);
    background: none;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
    white-space: nowrap;
  }

  .ghost:hover {
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .hint {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  /* --- Logos de la marca de agua (HU-32) --- */

  .warn {
    margin: 0;
    color: var(--snat-red-text);
    font-size: var(--text-xs);
  }

  .logos {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: flex-start;
  }

  .logo {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-1);
    width: 120px;
  }

  .pick-logo {
    display: grid;
    place-items: center;
    width: 120px;
    height: 80px;
    padding: var(--space-2);
    cursor: pointer;
    background:
      /* Damero: un logo con fondo transparente tiene que verse como tal antes
         de estamparlo, no sobre un color que no va a estar ahí. */
      repeating-conic-gradient(var(--surface-2) 0% 25%, var(--surface-3) 0% 50%) 50% / 12px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }

  .logo.chosen .pick-logo {
    border-color: var(--action);
    box-shadow: 0 0 0 1px var(--action);
  }

  .pick-logo img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }

  .logo-name {
    max-width: 100%;
    overflow: hidden;
    font-size: var(--text-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .logo-size {
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .add-logo {
    width: 120px;
    height: 80px;
    color: var(--text-secondary);
    cursor: pointer;
    background: transparent;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius);
  }

  .add-logo:hover:not(:disabled) {
    color: var(--text-primary);
    border-color: var(--action);
  }

  .clear {
    padding: 0;
    color: var(--snat-red-text);
    font-size: var(--text-xs);
    cursor: pointer;
    background: none;
    border: 0;
  }

  code {
    font-family: var(--font-data);
  }
</style>
