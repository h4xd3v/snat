<script lang="ts">
  /**
   * Barra de mandos del lápiz de pantalla (HU-13).
   *
   * Vive en su propia ventana pequeña porque la del trazo tiene que poder pasar
   * los clics al escritorio, y una ventana que los pasa no puede tener botones.
   * El porqué completo está en `src-tauri/src/draw.rs`.
   */
  import { emit } from '@tauri-apps/api/event'

  import Icono from '../icons/Icono.svelte'
  import { closeScreenDraw, setScreenDrawing } from '../ipc'

  /** Paleta de la guía de estilo, más los colores que se leen sobre cualquier fondo. */
  const COLORS = ['#E63946', '#F4A261', '#2A9D8F', '#457B9D', '#F1FAEE', '#0D1B2A']

  /** Grosores en píxeles. */
  const WIDTHS = [3, 6, 12]

  let drawing = $state(false)
  let color = $state(COLORS[0]!)
  let width = $state(6)

  // El lienzo está en otra ventana; el estilo viaja por evento.
  $effect(() => {
    void emit('snat://draw-style', { color, width })
  })

  async function toggle() {
    const next = !drawing
    try {
      await setScreenDrawing(next)
      drawing = next
    } catch {
      // Si el sistema rechaza el cambio, dejar el botón mintiendo sería peor.
      drawing = false
    }
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault()
      void closeScreenDraw()
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="tools">
  <button
    type="button"
    class="toggle"
    class:on={drawing}
    title={drawing ? 'Devolver el ratón al escritorio' : 'Coger el ratón para dibujar'}
    onclick={toggle}
  >
    {drawing ? 'Dibujando' : 'Dibujar'}
  </button>

  <div class="swatches" role="group" aria-label="Color">
    {#each COLORS as tone (tone)}
      <button
        type="button"
        class="swatch"
        class:active={color === tone}
        style="--tone: {tone}"
        aria-label="Color {tone}"
        aria-pressed={color === tone}
        onclick={() => (color = tone)}
      ></button>
    {/each}
  </div>

  <div class="widths" role="group" aria-label="Grosor">
    {#each WIDTHS as size (size)}
      <button
        type="button"
        class="width"
        class:active={width === size}
        aria-label="Grosor {size}"
        aria-pressed={width === size}
        onclick={() => (width = size)}
      >
        <span style="--size: {size}px"></span>
      </button>
    {/each}
  </div>

  <button type="button" class="ghost" title="Quita todo lo dibujado" onclick={() => emit('snat://draw-clear')}>
    <Icono nombre="borrar" />
    Borrar
  </button>
  <button type="button" class="ghost" title="Cerrar el lápiz (Esc)" onclick={() => closeScreenDraw()}>
    <Icono nombre="cerrar" />
    Salir
  </button>
</div>

<style>
  .tools {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    height: 100vh;
    padding: 0 var(--space-3);
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    /* La ventana es transparente; el redondeo tiene que verse. */
    overflow: hidden;
  }

  /*
   * Si falta sitio, lo que se encoge son los colores y los grosores. Nunca
   * «Salir».
   *
   * Esta barra vive en una ventana de ancho fijo que recorta lo que sobra
   * (`overflow: hidden`), y en una fila lo que sobra es lo último: el botón de
   * salir. Pasó: al ponerle iconos a «Borrar» y «Salir» el contenido creció por
   * encima del ancho de la ventana y «Salir» se quedó fuera, dejando el lápiz sin
   * forma de cerrarse.
   *
   * Con esto no puede repetirse, y además cubre el escalado de Windows: la
   * ventana se dimensiona en píxeles físicos y el CSS cuenta en lógicos, así que
   * al 150 % la barra tiene un tercio menos de ancho del que parece.
   */
  .toggle,
  .ghost {
    flex: none;
  }

  .swatches,
  .widths {
    min-width: 0;
    overflow: hidden;
  }

  button {
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .toggle {
    display: inline-flex;
    gap: var(--space-1);
    align-items: center;
    padding: var(--space-1) var(--space-3);
    border-color: var(--line-strong);
    white-space: nowrap;
  }

  /* Como la barra del editor: esta flota sobre el escritorio y la densidad es a
     propósito, así que no usa el `.btn-sutil` general. */
  .ghost {
    display: inline-flex;
    gap: var(--space-1);
    align-items: center;
    padding: var(--space-1) var(--space-2);
  }

  .toggle.on {
    background: var(--action);
    border-color: transparent;
    color: var(--snat-bone);
    font-weight: 600;
  }

  .swatches,
  .widths {
    display: flex;
    gap: var(--space-1);
    align-items: center;
  }

  .swatch {
    width: 20px;
    height: 20px;
    background: var(--tone);
    border: 2px solid transparent;
    border-radius: 50%;
  }

  .swatch.active {
    border-color: var(--text-primary);
  }

  .width {
    display: flex;
    width: 24px;
    height: 24px;
    align-items: center;
    justify-content: center;
  }

  .width span {
    width: var(--size);
    height: var(--size);
    background: var(--text-secondary);
    border-radius: 50%;
  }

  .width.active span {
    background: var(--snat-red);
  }

  .ghost:hover {
    color: var(--text-primary);
    border-color: var(--line-strong);
  }
</style>
