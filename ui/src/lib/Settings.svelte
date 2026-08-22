<script lang="ts">
  /** Ajustes de captura, salida y atajos. */
  import { open } from '@tauri-apps/plugin-dialog'

  import HotkeyField from './HotkeyField.svelte'
  import type { Config, ImageFormat } from './types'

  interface Props {
    config: Config
    onchange: (config: Config) => void
  }

  let { config, onchange }: Props = $props()

  const FORMATS: { value: ImageFormat; label: string; hint: string }[] = [
    { value: 'png', label: 'PNG', hint: 'Sin pérdida. Lo mejor para texto e interfaces.' },
    { value: 'jpeg', label: 'JPEG', hint: 'Con pérdida. Archivos pequeños, texto borroso.' },
    { value: 'bmp', label: 'BMP', hint: 'Sin comprimir. Archivos enormes.' },
  ]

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
      <span>Traer Snat al frente con el resultado</span>
    </label>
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
