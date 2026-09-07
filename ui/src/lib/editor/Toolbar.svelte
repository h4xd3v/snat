<script lang="ts">
  /** Barra del editor: herramienta, estilo, historial y salida. */
  import type { ExportTargets } from '../ipc'
  import type { SimplifyDetail } from '../types'
  import type { Effects, RegionMode, StampGlyph, Style, Tool } from './model'

  interface Props {
    tool: Tool
    style: Style
    busy: boolean
    canUndo: boolean
    canRedo: boolean
    hasSelection: boolean
    /** `true` si no hay ninguna anotación todavía. */
    empty: boolean
    /** Qué se está haciendo con la zona elegida, si es que hay algo. */
    regionMode: RegionMode | null
    /** `true` si ya hay una zona elegida que se pueda aplicar. */
    canApplyRegion: boolean
    ontool: (tool: Tool) => void
    onstyle: (style: Style) => void
    onundo: () => void
    onredo: () => void
    ondelete: () => void
    onexport: (targets: ExportTargets) => void
    onregion: (mode: RegionMode) => void
    onapplyregion: () => void
    oncancelregion: () => void
    /** Sello que se pone con la herramienta de sellos (HU-16). */
    glyph: StampGlyph
    onglyph: (glyph: StampGlyph) => void
    /** Giros de un cuarto aplicados a la imagen (HU-18). */
    turns: number
    /** Factor de tamaño de la imagen (HU-18). */
    zoom: number
    /** Margen del lienzo extendido (HU-18). */
    margin: number
    onrotate: () => void
    onzoom: (zoom: number) => void
    onmargin: (margin: number) => void
    /** Acabado de la imagen entera (HU-22). */
    effects: Effects
    oneffects: (effects: Effects) => void
    /** Nivel de detalle de la simplificación (HU-19). */
    detail: SimplifyDetail
    ondetail: (detail: SimplifyDetail) => void
    /** Sustituir el contenido por bloques de color (HU-19). */
    onsimplify: () => void
    /** Copiar la captura tal como se tomó, sin lo dibujado (HU-34). */
    oncopyoriginal: () => void
    onclose: () => void
  }

  let {
    tool,
    style,
    busy,
    canUndo,
    canRedo,
    hasSelection,
    empty,
    ontool,
    onstyle,
    onundo,
    onredo,
    ondelete,
    onexport,
    regionMode,
    canApplyRegion,
    onregion,
    onapplyregion,
    oncancelregion,
    glyph,
    onglyph,
    turns,
    zoom,
    margin,
    onrotate,
    onzoom,
    onmargin,
    effects,
    oneffects,
    detail,
    ondetail,
    onsimplify,
    oncopyoriginal,
    onclose,
  }: Props = $props()

  /** Los tres niveles de simplificación, del más fino al más grueso. */
  const DETAILS: { id: SimplifyDetail; label: string }[] = [
    { id: 'fine', label: 'Detalle fino' },
    { id: 'normal', label: 'Detalle medio' },
    { id: 'coarse', label: 'Solo bultos' },
  ]

  /**
   * Herramientas en el orden en que se usan: primero elegir, luego señalar,
   * luego encuadrar, luego explicar.
   */
  const TOOLS: { id: Tool; label: string; hint: string; glyph: string }[] = [
    { id: 'select', label: 'Seleccionar', hint: 'Mover y redimensionar (V)', glyph: '⬉' },
    { id: 'arrow', label: 'Flecha', hint: 'Señalar algo concreto (A)', glyph: '↗' },
    { id: 'line', label: 'Línea', hint: 'Subrayar o tachar (L)', glyph: '╱' },
    { id: 'rect', label: 'Rectángulo', hint: 'Encuadrar una zona (R)', glyph: '▭' },
    { id: 'ellipse', label: 'Elipse', hint: 'Rodear un detalle (E)', glyph: '◯' },
    { id: 'text', label: 'Texto', hint: 'Escribir una nota (T)', glyph: 'T' },
    {
      id: 'step',
      label: 'Paso',
      hint: 'Marca numerada; cada clic pone la siguiente (S)',
      glyph: '①',
    },
  ]

  /**
   * Herramientas para tapar (HU-17), separadas de las de dibujar.
   *
   * La redacción va la última y es la que la interfaz recomienda: es la única
   * que garantiza que lo tapado no se puede recuperar. Ver `Mask` en el modelo.
   */
  const MASKS: { id: Tool; label: string; hint: string; glyph: string }[] = [
    {
      id: 'stamp',
      label: 'Sello',
      hint: 'Pone un icono de un clic (M): visto, aspa, aviso o estrella',
      glyph: '✔',
    },
    {
      id: 'highlight',
      label: 'Resaltador',
      hint: 'Resalta sin tapar (H): el texto de debajo se sigue leyendo',
      glyph: '▬',
    },
    {
      id: 'blur',
      label: 'Difuminar',
      hint: 'Emborrona la zona (B). No garantiza que no se pueda recuperar',
      glyph: '◍',
    },
    {
      id: 'pixelate',
      label: 'Pixelar',
      hint: 'Cuadricula la zona (P). No garantiza que no se pueda recuperar',
      glyph: '▩',
    },
    {
      id: 'redact',
      label: 'Tapar',
      hint: 'Sustituye la zona por un bloque (X). La única opción segura',
      glyph: '█',
    },
  ]

  /**
   * Los acabados con sus escalones (HU-22).
   *
   * En una tabla y no en tres bloques escritos a mano: los tres son «elige un
   * número de esta lista» y solo cambian la etiqueta y los valores.
   */
  const FINISHES: { key: 'border' | 'shadow' | 'corners'; label: string; hint: string; steps: [string, number][] }[] = [
    {
      key: 'border',
      label: 'Borde',
      hint: 'Enmarca la captura para separarla del fondo de la página',
      steps: [['Sin borde', 0], ['Fino', 3], ['Grueso', 8]],
    },
    {
      key: 'shadow',
      label: 'Sombra',
      hint: 'Despega la captura del fondo',
      steps: [['Sin sombra', 0], ['Suave', 14], ['Marcada', 30]],
    },
    {
      key: 'corners',
      label: 'Esquinas',
      hint: 'Redondea las esquinas; el rasgado manda sobre esto',
      steps: [['Rectas', 0], ['Redondeadas', 16], ['Muy redondeadas', 40]],
    },
  ]

  /** Los sellos disponibles, con el dibujo que los representa en la barra. */
  const STAMPS: { id: StampGlyph; label: string; glyph: string }[] = [
    { id: 'tick', label: 'Visto', glyph: '✔' },
    { id: 'cross', label: 'Aspa', glyph: '✘' },
    { id: 'warning', label: 'Aviso', glyph: '⚠' },
    { id: 'star', label: 'Estrella', glyph: '★' },
  ]

  const stamping = $derived(tool === 'stamp')

  /** Tamaños que se ofrecen, como porcentaje del original. */
  const ZOOMS = [0.25, 0.5, 1, 2]

  /** Márgenes del lienzo extendido, en píxeles. */
  const MARGINS = [0, 40, 120]

  /** Intensidades de ocultación, en píxeles. */
  const STRENGTHS = [6, 14, 28]

  const masking = $derived(tool === 'blur' || tool === 'pixelate' || tool === 'redact')
  const reversible = $derived(tool === 'blur' || tool === 'pixelate')

  /** Paleta de la guía de estilo, más los colores que se leen sobre cualquier fondo. */
  const COLORS = ['#E63946', '#F1FAEE', '#0D1B2A', '#F4A261', '#2A9D8F', '#457B9D']

  /** Grosores en píxeles de la imagen. */
  const WIDTHS = [2, 4, 8, 14]
</script>

<div class="toolbar">
  {#if regionMode !== null}
    <!-- Eligiendo una zona la barra se reduce a lo único que se puede hacer: no
         tiene sentido ofrecer una flecha mientras se arrastra un rectángulo. -->
    <div class="group" role="group" aria-label="Zona">
      <span class="prompt">
        {regionMode === 'crop'
          ? 'Arrastra sobre la imagen la zona que quieres conservar.'
          : 'Arrastra sobre lo que quieres quitar; se rellenará con lo que lo rodea.'}
      </span>
    </div>

    <div class="group end" role="group" aria-label="Confirmar">
      <button type="button" class="ghost" onclick={oncancelregion}>Cancelar (Esc)</button>
      <button type="button" class="primary" disabled={!canApplyRegion} onclick={onapplyregion}>
        {regionMode === 'crop' ? 'Recortar' : 'Quitar'}
      </button>
    </div>
  {:else}
  <div class="group" role="group" aria-label="Herramientas">
    {#each TOOLS as item (item.id)}
      <button
        type="button"
        class="tool"
        class:active={tool === item.id}
        title={item.hint}
        aria-label={item.label}
        aria-pressed={tool === item.id}
        onclick={() => ontool(item.id)}
      >
        <span aria-hidden="true">{item.glyph}</span>
      </button>
    {/each}
  </div>

  <div class="group" role="group" aria-label="Ocultar">
    {#each MASKS as item (item.id)}
      <button
        type="button"
        class="tool"
        class:active={tool === item.id}
        title={item.hint}
        aria-label={item.label}
        aria-pressed={tool === item.id}
        onclick={() => ontool(item.id)}
      >
        <span aria-hidden="true">{item.glyph}</span>
      </button>
    {/each}
  </div>

  <div class="group" role="group" aria-label="Color">
    {#each COLORS as color (color)}
      <button
        type="button"
        class="swatch"
        class:active={style.color === color}
        style="--swatch: {color}"
        title="Color {color}"
        aria-label="Color {color}"
        aria-pressed={style.color === color}
        onclick={() => onstyle({ ...style, color })}
      ></button>
    {/each}
  </div>

  {#if stamping}
    <div class="group" role="group" aria-label="Sello">
      {#each STAMPS as item (item.id)}
        <button
          type="button"
          class="tool"
          class:active={glyph === item.id}
          title={item.label}
          aria-label={item.label}
          aria-pressed={glyph === item.id}
          onclick={() => onglyph(item.id)}
        >
          {item.glyph}
        </button>
      {/each}
    </div>
  {/if}

  {#if masking && tool !== 'redact'}
    <div class="group" role="group" aria-label="Intensidad">
      {#each STRENGTHS as amount (amount)}
        <button
          type="button"
          class="width"
          class:active={style.maskStrength === amount}
          title="Intensidad {amount}"
          aria-label="Intensidad {amount}"
          aria-pressed={style.maskStrength === amount}
          onclick={() => onstyle({ ...style, maskStrength: amount })}
        >
          <span class="bar" style="height: {Math.min(amount / 2, 14)}px"></span>
        </button>
      {/each}
    </div>
  {/if}

  <div class="group" role="group" aria-label="Grosor">
    {#each WIDTHS as width (width)}
      <button
        type="button"
        class="width"
        class:active={style.strokeWidth === width}
        title="Grosor {width} px"
        aria-label="Grosor {width} píxeles"
        aria-pressed={style.strokeWidth === width}
        onclick={() => onstyle({ ...style, strokeWidth: width })}
      >
        <span class="bar" style="height: {Math.min(width, 12)}px"></span>
      </button>
    {/each}

    <label class="fill">
      <input
        type="checkbox"
        checked={style.fill !== null}
        onchange={(e) => onstyle({ ...style, fill: e.currentTarget.checked ? style.color : null })}
      />
      <span>Relleno</span>
    </label>
  </div>

  <div class="group" role="group" aria-label="Imagen">
    <button
      type="button"
      class="ghost"
      title="Quedarse solo con una parte de la captura (C)"
      onclick={() => onregion('crop')}
    >
      Recortar…
    </button>
    <button
      type="button"
      class="ghost"
      disabled={busy}
      title="Quitar algo de la captura rellenando con lo que lo rodea (Q)"
      onclick={() => onregion('heal')}
    >
      Quitar objeto…
    </button>
    <button
      type="button"
      class="ghost"
      disabled={busy}
      title="Sustituir el contenido por bloques de color, para ilustrar sin enseñar datos (HU-19)"
      onclick={onsimplify}
    >
      Simplificar
    </button>
    <button
      type="button"
      class="ghost"
      title="Gira la imagen un cuarto de vuelta a la derecha; las anotaciones giran con ella"
      onclick={onrotate}
    >
      Girar{turns === 0 ? '' : ` (${turns * 90}°)`}
    </button>
    <select
      aria-label="Tamaño"
      title="Cambia el tamaño de la imagen; las anotaciones se escalan con ella"
      value={String(zoom)}
      onchange={(e) => onzoom(Number(e.currentTarget.value))}
    >
      {#each ZOOMS as step (step)}
        <option value={String(step)}>{Math.round(step * 100)} %</option>
      {/each}
    </select>
    <select
      aria-label="Lienzo"
      title="Hace sitio alrededor de la captura para anotar sin taparla"
      value={String(margin)}
      onchange={(e) => onmargin(Number(e.currentTarget.value))}
    >
      {#each MARGINS as step (step)}
        <option value={String(step)}>{step === 0 ? 'Sin margen' : `Margen ${step}`}</option>
      {/each}
    </select>
    <select
      aria-label="Nivel de simplificación"
      title="Cuánto se agrupa: de una pieza por palabra a una por panel"
      value={detail}
      onchange={(e) => ondetail(e.currentTarget.value as SimplifyDetail)}
    >
      {#each DETAILS as item (item.id)}
        <option value={item.id}>{item.label}</option>
      {/each}
    </select>
  </div>

  <div class="group" role="group" aria-label="Acabado">
    {#each FINISHES as finish (finish.key)}
      <select
        aria-label={finish.label}
        title={finish.hint}
        value={String(effects[finish.key])}
        onchange={(e) =>
          oneffects({ ...effects, [finish.key]: Number(e.currentTarget.value) })}
      >
        {#each finish.steps as [etiqueta, valor] (valor)}
          <option value={String(valor)}>{etiqueta}</option>
        {/each}
      </select>
    {/each}
    <label class="check" title="Recorta el contorno como papel rasgado">
      <input
        type="checkbox"
        checked={effects.torn}
        onchange={(e) => oneffects({ ...effects, torn: e.currentTarget.checked })}
      />
      <span>Rasgado</span>
    </label>
  </div>

  <div class="group" role="group" aria-label="Historial">
    <button type="button" class="ghost" disabled={!canUndo} onclick={onundo} title="Deshacer (Ctrl+Z)">
      Deshacer
    </button>
    <button type="button" class="ghost" disabled={!canRedo} onclick={onredo} title="Rehacer (Ctrl+Y)">
      Rehacer
    </button>
    <button
      type="button"
      class="ghost"
      disabled={!hasSelection}
      onclick={ondelete}
      title="Borrar la anotación seleccionada (Supr)"
    >
      Borrar
    </button>
  </div>

  {#if reversible}
    <p class="warning" role="status">
      Difuminar y pixelar transforman los píxeles, no los borran: sobre textos
      cortos se han publicado ataques que recuperan el original. Para un secreto
      de verdad, usa <strong>Tapar</strong>.
    </p>
  {/if}

  <div class="group end" role="group" aria-label="Salida">
    <button type="button" class="ghost" onclick={onclose} title="Volver sin exportar (Esc)">
      Cerrar
    </button>
    <!--
      Dos «copiar», no uno (HU-34). Lo normal es querer la anotada, pero a
      veces hace falta pegar la captura limpia sin deshacer lo dibujado; antes
      la única forma era cerrar el editor e ir a buscarla.
    -->
    <button
      type="button"
      disabled={busy}
      onclick={oncopyoriginal}
      title="Copiar la captura tal como se tomó, sin lo dibujado"
    >
      Copiar original
    </button>
    <button
      type="button"
      disabled={busy}
      onclick={() => onexport({ save: false, clipboard: true })}
      title="Copiar la imagen con las anotaciones al portapapeles"
    >
      Copiar editado
    </button>
    <button
      type="button"
      class="primary"
      disabled={busy}
      onclick={() => onexport({ save: true, clipboard: false })}
      title={empty ? 'Guarda la captura tal cual, sin anotaciones' : 'Guardar la imagen anotada'}
    >
      {busy ? 'Guardando…' : 'Guardar'}
    </button>
  </div>
  {/if}
</div>

<style>
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
    padding: var(--space-2) var(--space-3);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
  }

  .group {
    display: flex;
    gap: var(--space-1);
    align-items: center;
  }

  /* Separador fino entre grupos: agrupa sin añadir ruido. */
  .group + .group {
    padding-left: var(--space-3);
    border-left: 1px solid var(--line);
  }

  .group.end {
    margin-left: auto;
    gap: var(--space-2);
  }

  button {
    background: none;
    border: 1px solid transparent;
    border-radius: var(--radius-sm, 4px);
    color: var(--text-secondary);
  }

  .tool {
    width: 30px;
    height: 30px;
    font-size: var(--text-sm);
    line-height: 1;
  }

  .tool:hover,
  .width:hover {
    background: var(--surface-1);
    color: var(--text-primary);
  }

  .tool.active {
    background: color-mix(in srgb, var(--snat-red) 18%, transparent);
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .swatch {
    width: 20px;
    height: 20px;
    background: var(--swatch);
    border: 1px solid var(--line-strong);
    border-radius: 50%;
  }

  .swatch.active {
    /* El anillo separa la muestra activa del fondo sin taparle el color. */
    outline: 2px solid var(--text-primary);
    outline-offset: 2px;
  }

  .width {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
  }

  .width .bar {
    width: 16px;
    background: currentcolor;
    border-radius: 2px;
  }

  .width.active {
    background: color-mix(in srgb, var(--snat-red) 18%, transparent);
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .prompt {
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .warning {
    flex-basis: 100%;
    margin: 0;
    padding: var(--space-2) var(--space-3);
    background: color-mix(in srgb, var(--snat-red) 10%, transparent);
    border-left: 3px solid var(--snat-red);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-xs);
  }

  .check,
  .fill {
    display: flex;
    gap: var(--space-1);
    align-items: center;
    margin-left: var(--space-2);
    color: var(--text-secondary);
    font-size: var(--text-xs);
    white-space: nowrap;
  }

  .ghost {
    padding: var(--space-1) var(--space-2);
    font-size: var(--text-sm);
  }

  .ghost:hover:not(:disabled) {
    color: var(--text-primary);
  }

  select {
    padding: var(--space-1) var(--space-2);
    background: var(--surface-1);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-xs);
  }

  select:hover {
    color: var(--text-primary);
    border-color: var(--line-strong);
  }

  .end button:not(.ghost) {
    padding: var(--space-2) var(--space-3);
    background: var(--surface-1);
    border-color: var(--line-strong);
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  .end .primary {
    background: var(--action);
    border-color: transparent;
    color: var(--snat-bone);
    font-weight: 600;
  }

  .end .primary:hover:not(:disabled) {
    background: var(--action-hover);
  }

  button:disabled {
    color: var(--text-muted);
    cursor: not-allowed;
  }
</style>
