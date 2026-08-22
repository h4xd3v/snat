<script lang="ts">
  /**
   * Gestión de presets (HU-07).
   *
   * Un preset es una captura completa guardada: qué se captura, a dónde va y
   * con qué atajo se dispara. Existe para que las capturas que uno repite todos
   * los días sean una sola pulsación.
   */
  import HotkeyField from './HotkeyField.svelte'
  import { runPreset } from './ipc'
  import type { CaptureKind, Config, Destination, ImageFormat, Preset } from './types'

  interface Props {
    config: Config
    onchange: (config: Config) => void
  }

  let { config, onchange }: Props = $props()

  const KINDS: { value: CaptureKind; label: string }[] = [
    { value: 'monitor', label: 'Pantalla completa' },
    { value: 'region', label: 'Región' },
    { value: 'window', label: 'Ventana' },
    { value: 'all_monitors', label: 'Todos los monitores' },
  ]

  const DESTINATIONS: { value: Destination; label: string }[] = [
    { value: 'file', label: 'Archivo' },
    { value: 'clipboard', label: 'Portapapeles' },
    { value: 'editor', label: 'Ventana de Snat' },
  ]

  const FORMATS: ImageFormat[] = ['png', 'jpeg', 'bmp']

  /** Identificador estable derivado del reloj; basta para distinguir presets. */
  function newId(): string {
    return `preset-${Date.now().toString(36)}`
  }

  function replaceAll(presets: Preset[]) {
    onchange({ ...config, presets })
  }

  function add() {
    replaceAll([
      ...config.presets,
      {
        id: newId(),
        name: `Preset ${config.presets.length + 1}`,
        kind: 'region',
        destinations: ['file'],
        format: 'png',
      },
    ])
  }

  function update(id: string, patch: Partial<Preset>) {
    replaceAll(config.presets.map((p) => (p.id === id ? { ...p, ...patch } : p)))
  }

  function remove(id: string) {
    replaceAll(config.presets.filter((p) => p.id !== id))
  }

  /** Alterna un destino, garantizando que siempre quede al menos uno. */
  function toggleDestination(preset: Preset, destination: Destination) {
    const active = preset.destinations.includes(destination)
    const next = active
      ? preset.destinations.filter((d) => d !== destination)
      : [...preset.destinations, destination]

    // Un preset sin destinos captura y descarta la imagen; el backend lo
    // rechazaría al validar, así que se impide aquí.
    if (next.length === 0) return
    update(preset.id, { destinations: next })
  }
</script>

<div class="presets">
  {#if config.presets.length === 0}
    <div class="empty">
      <p>Sin presets todavía.</p>
      <p class="hint">
        Un preset guarda un tipo de captura con sus destinos y su propio atajo, para
        repetir de una pulsación lo que haces a diario.
      </p>
    </div>
  {/if}

  {#each config.presets as preset (preset.id)}
    <article class="preset">
      <header>
        <input
          class="title"
          type="text"
          value={preset.name}
          aria-label="Nombre del preset"
          onchange={(e) => update(preset.id, { name: e.currentTarget.value })}
        />
        <div class="tools">
          <button type="button" class="run" onclick={() => runPreset(preset.id)}>Ejecutar</button>
          <button
            type="button"
            class="delete"
            aria-label="Eliminar {preset.name}"
            onclick={() => remove(preset.id)}
          >
            Eliminar
          </button>
        </div>
      </header>

      <div class="row">
        <span class="name">Captura</span>
        <span class="chips">
          {#each KINDS as kind (kind.value)}
            <button
              type="button"
              class="chip"
              class:active={preset.kind === kind.value}
              onclick={() => update(preset.id, { kind: kind.value })}
            >
              {kind.label}
            </button>
          {/each}
        </span>
      </div>

      <div class="row">
        <span class="name">Destino</span>
        <span class="chips">
          {#each DESTINATIONS as destination (destination.value)}
            <button
              type="button"
              class="chip"
              class:active={preset.destinations.includes(destination.value)}
              onclick={() => toggleDestination(preset, destination.value)}
            >
              {destination.label}
            </button>
          {/each}
        </span>
      </div>

      {#if preset.destinations.includes('file')}
        <div class="row">
          <span class="name">Formato</span>
          <span class="chips">
            {#each FORMATS as format (format)}
              <button
                type="button"
                class="chip"
                class:active={preset.format === format}
                onclick={() => update(preset.id, { format })}
              >
                {format.toUpperCase()}
              </button>
            {/each}
          </span>
        </div>
      {/if}

      <HotkeyField
        label="Atajo"
        value={preset.hotkey ?? ''}
        onchange={(v) => update(preset.id, { hotkey: v || undefined })}
      />
    </article>
  {/each}

  <button type="button" class="add" onclick={add}>Nuevo preset</button>
</div>

<style>
  .presets {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    max-width: 620px;
  }

  .preset {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4);
    background: var(--surface-1);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
  }

  header {
    display: flex;
    gap: var(--space-3);
    align-items: center;
    justify-content: space-between;
  }

  .title {
    flex: 1;
    min-width: 0;
    padding: var(--space-1) var(--space-2);
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius);
    color: var(--text-primary);
    font-family: inherit;
    font-size: var(--text-base);
    font-weight: 600;
  }

  /* El nombre se edita en el sitio: solo se comporta como campo al enfocarlo. */
  .title:hover {
    border-color: var(--line);
  }

  .title:focus {
    background: var(--surface-2);
    border-color: var(--snat-red);
    outline: none;
  }

  .tools {
    display: flex;
    gap: var(--space-2);
  }

  .run,
  .delete {
    padding: var(--space-1) var(--space-3);
    background: none;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .run:hover {
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .delete:hover {
    border-color: var(--snat-red);
    color: var(--snat-red-text);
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

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .chip {
    padding: var(--space-1) var(--space-3);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .chip.active {
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .add {
    align-self: start;
    padding: var(--space-2) var(--space-4);
    background: transparent;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .add:hover {
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .empty {
    padding: var(--space-6);
    background: var(--surface-1);
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-lg);
    color: var(--text-secondary);
    text-align: center;
  }

  .empty p {
    margin: 0;
  }

  .empty .hint {
    max-width: 46ch;
    margin: var(--space-2) auto 0;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }
</style>
