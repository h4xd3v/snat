<script lang="ts">
  /**
   * Mapa del escritorio virtual.
   *
   * Dibuja cada monitor en su posición y proporción reales, no como una lista.
   * Es la forma en que el usuario ya piensa en sus pantallas —«la de la
   * izquierda»— y convierte elegir monitor en señalar, no en leer.
   */
  import type { MonitorInfo } from './types'

  interface Props {
    monitors: MonitorInfo[]
    selectedId: number | null
    onselect: (id: number) => void
  }

  let { monitors, selectedId, onselect }: Props = $props()

  /** Rectángulo que engloba todos los monitores. */
  const desktop = $derived.by(() => {
    if (monitors.length === 0) return { x: 0, y: 0, width: 1, height: 1 }

    const left = Math.min(...monitors.map((m) => m.bounds.x))
    const top = Math.min(...monitors.map((m) => m.bounds.y))
    const right = Math.max(...monitors.map((m) => m.bounds.x + m.bounds.width))
    const bottom = Math.max(...monitors.map((m) => m.bounds.y + m.bounds.height))

    return { x: left, y: top, width: right - left, height: bottom - top }
  })

  /** Posición del monitor dentro del mapa, en porcentaje del escritorio. */
  function place(monitor: MonitorInfo): string {
    const { bounds } = monitor
    const left = ((bounds.x - desktop.x) / desktop.width) * 100
    const top = ((bounds.y - desktop.y) / desktop.height) * 100
    const width = (bounds.width / desktop.width) * 100
    const height = (bounds.height / desktop.height) * 100

    return `left:${left}%; top:${top}%; width:${width}%; height:${height}%`
  }
</script>

<div class="map" style="aspect-ratio: {desktop.width} / {desktop.height}">
  {#each monitors as monitor (monitor.id)}
    <button
      type="button"
      class="screen"
      class:selected={monitor.id === selectedId}
      style={place(monitor)}
      aria-pressed={monitor.id === selectedId}
      onclick={() => onselect(monitor.id)}
    >
      <span class="name">{monitor.name}</span>
      <span class="dims data">{monitor.bounds.width} × {monitor.bounds.height}</span>
      <span class="meta data">
        {Math.round(monitor.scaleFactor * 100)}%
        {#if monitor.isPrimary}<span class="principal">primario</span>{/if}
      </span>
    </button>
  {/each}
</div>

<style>
  .map {
    position: relative;
    width: 100%;
    max-height: 260px;
    /* El mapa se limita por altura en escritorios muy anchos; `margin-inline`
       lo mantiene centrado cuando eso ocurre. */
    margin-inline: auto;
  }

  .screen {
    position: absolute;
    /* Cada pantalla es su propio contenedor de consulta: lo que decide si cabe
       el texto es el ancho del rectángulo, no el de la ventana. */
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    gap: 2px;
    padding: var(--space-2);
    overflow: hidden;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-secondary);
    text-align: center;
    transition:
      background-color 120ms ease,
      border-color 120ms ease,
      color 120ms ease;
  }

  .screen:hover {
    background: var(--surface-3);
    color: var(--text-primary);
  }

  .screen.selected {
    background: var(--surface-3);
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  /* Escuadras de encuadre: el lenguaje del marco de selección de una captura,
     reutilizado para marcar el monitor elegido. */
  .screen.selected::before,
  .screen.selected::after {
    content: '';
    position: absolute;
    width: 12px;
    height: 12px;
    border: 2px solid var(--snat-red);
  }

  .screen.selected::before {
    top: 4px;
    left: 4px;
    border-right: none;
    border-bottom: none;
  }

  .screen.selected::after {
    right: 4px;
    bottom: 4px;
    border-left: none;
    border-top: none;
  }

  .name {
    max-width: 100%;
    overflow: hidden;
    font-size: var(--text-sm);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dims {
    font-size: var(--text-xs);
  }

  .meta {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .principal {
    padding: 1px 5px;
    background: color-mix(in srgb, var(--snat-red) 18%, transparent);
    border-radius: 3px;
    color: var(--snat-red-text);
    font-family: var(--font-ui);
    letter-spacing: 0.02em;
  }

  /* En un rectángulo estrecho el texto secundario estorba más que ayuda. */
  @container (max-width: 150px) {
    .meta {
      display: none;
    }
  }

  @container (max-width: 90px) {
    .dims {
      display: none;
    }
  }
</style>
