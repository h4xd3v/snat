<script lang="ts">
  /** Ajustes de captura, salida y atajos. */
  import { open } from '@tauri-apps/plugin-dialog'
  import { onMount } from 'svelte'

  import HotkeyField from './HotkeyField.svelte'
  import { cameras } from './ipc'
  import type {
    CameraCorner,
    CameraDevice,
    CameraShape,
    Config,
    ImageFormat,
    UploadHeader,
    VideoQuality,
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

  code {
    font-family: var(--font-data);
  }
</style>
