<script lang="ts">
  /** Barra del editor: herramienta, estilo, historial y salida. */
  import Icono from '../icons/Icono.svelte'
  import Nerd from '../icons/Nerd.svelte'
  import { pathDelSello } from './sellos'
  import type { NombreDeIcono } from '../icons/nombres.generated'
  import type { ExportTargets } from '../ipc'
  import type { SimplifyDetail } from '../types'
  import {
    MAX_VIEW_ZOOM,
    esSelloNerd,
    stepViewZoom,
    type Effects,
    type RegionMode,
    type StampGlyph,
    type Style,
    type Tool,
  } from './model'

  interface Props {
    tool: Tool
    style: Style
    busy: boolean
    canUndo: boolean
    canRedo: boolean
    hasSelection: boolean
    /** Qué tipo de anotación está seleccionada, para enseñar sus opciones. */
    selectedKind: Tool | null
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
    /** Ampliación de la vista sobre el ajuste a la ventana; 1 = cabe entera (HU-36). */
    vista: number
    onvista: (vista: number) => void
    /** Volver a la imagen entera en la ventana (HU-36). */
    onfitview: () => void
    onclose: () => void
    /**
     * Ruta del archivo en disco, o `null` si la captura todavía no se ha guardado.
     *
     * La barra solo la necesita para saber si enseña «Copiar ruta»: el texto de la
     * ruta se lee bajo la imagen, que es donde cabe entera.
     */
    rutaDelArchivo: string | null
    oncopypath: () => void
  }

  let {
    tool,
    style,
    busy,
    canUndo,
    canRedo,
    hasSelection,
    selectedKind,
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
    vista,
    onvista,
    onfitview,
    onclose,
    rutaDelArchivo,
    oncopypath,
  }: Props = $props()

  /** Los tres niveles de simplificación, del más fino al más grueso. */
  const DETAILS: { id: SimplifyDetail; label: string }[] = [
    { id: 'fine', label: 'Detalle fino' },
    { id: 'normal', label: 'Detalle medio' },
    { id: 'coarse', label: 'Solo bultos' },
  ]

  /**
   * Herramientas en el orden en que se usan: elegir, señalar, encuadrar,
   * explicar, enseñar de cerca.
   *
   * # El sello y el resaltador estaban en el grupo de al lado
   *
   * Vivían en [`MASKS`], el grupo «Ocultar», y ninguno de los dos oculta nada:
   * un sello pone un icono encima y un resaltador deja leer lo de debajo —es
   * justo lo que lo distingue de tapar—. Estaban ahí por cómo se fueron
   * añadiendo, no por lo que hacen, y el resultado era que la barra agrupaba
   * por casualidad: cinco iconos seguidos en los que dos marcan y tres esconden.
   */
  const TOOLS: { id: Tool; label: string; hint: string; icono: NombreDeIcono }[] = [
    // Elegir.
    { id: 'select', label: 'Seleccionar', hint: 'Mover y redimensionar (V)', icono: 'seleccionar' },

    // Señalar.
    { id: 'arrow', label: 'Flecha', hint: 'Señalar algo concreto (A)', icono: 'flecha' },
    { id: 'line', label: 'Línea', hint: 'Subrayar o tachar (L)', icono: 'linea' },

    // Encuadrar: las tres se dibujan arrastrando sobre una zona.
    { id: 'rect', label: 'Rectángulo', hint: 'Encuadrar una zona (R)', icono: 'rectangulo' },
    { id: 'ellipse', label: 'Elipse', hint: 'Rodear un detalle (E)', icono: 'elipse' },
    {
      id: 'highlight',
      label: 'Resaltador',
      hint: 'Resalta sin tapar (H): el texto de debajo se sigue leyendo',
      icono: 'resaltar',
    },

    // Explicar: las tres ponen algo encima que no estaba en la captura.
    { id: 'text', label: 'Texto', hint: 'Escribir una nota (T)', icono: 'texto' },
    {
      id: 'step',
      label: 'Paso',
      hint: 'Marca numerada; cada clic pone la siguiente (S)',
      icono: 'pasos',
    },
    {
      id: 'stamp',
      label: 'Sello',
      hint: 'Pone un icono de un clic (M): visto, aspa, aviso, flechas y más',
      icono: 'sello',
    },

    // Enseñar de cerca.
    {
      id: 'magnify',
      label: 'Lupa',
      hint: 'Encuadra una zona pequeña y aparece ampliada al lado (Z)',
      icono: 'lupa',
    },
  ]

  /**
   * Herramientas para tapar (HU-17), separadas de las de dibujar.
   *
   * La redacción va la última y es la que la interfaz recomienda: es la única
   * que garantiza que lo tapado no se puede recuperar. Ver `Mask` en el modelo.
   */
  /**
   * Lo que **esconde** información, de lo más débil a lo único seguro.
   *
   * Ese orden es el mensaje: difuminar y pixelar transforman los píxeles y se
   * han publicado ataques que recuperan textos cortos; tapar los sustituye. El
   * aviso que sale debajo de la barra al elegir uno de los dos primeros dice
   * exactamente eso, y tenerlos en este orden hace que «Tapar» sea el final del
   * camino y no una opción más perdida entre las otras.
   */
  const MASKS: { id: Tool; label: string; hint: string; icono: NombreDeIcono }[] = [
    {
      id: 'blur',
      label: 'Difuminar',
      hint: 'Emborrona la zona (B). No garantiza que no se pueda recuperar',
      icono: 'difuminar',
    },
    {
      id: 'pixelate',
      label: 'Pixelar',
      hint: 'Cuadricula la zona (P). No garantiza que no se pueda recuperar',
      icono: 'pixelar',
    },
    {
      id: 'redact',
      label: 'Tapar',
      hint: 'Sustituye la zona por un bloque (X). La única opción segura',
      icono: 'ocultar',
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

  /**
   * Los sellos disponibles.
   *
   * El dibujo no se escribe aquí: sale de `pathDelSello`, el mismo sitio del que
   * lo saca el lienzo. Antes esta tabla llevaba el carácter Unicode de cada uno
   * —`✔`, `✘`, `⚠`, `★`, `☠`— y no era la forma que se estampaba: el botón
   * enseñaba el dibujo de la fuente que hubiera instalada, con otro grosor y otra
   * caja, y lo que acababa en la imagen era este trazado. Ver `sellos.ts`.
   */
  const STAMPS: { id: StampGlyph; label: string }[] = [
    { id: 'tick', label: 'Visto' },
    { id: 'cross', label: 'Aspa' },
    { id: 'warning', label: 'Aviso' },
    { id: 'star', label: 'Estrella' },
    { id: 'skull', label: 'Peligro' },
    // De aquí en adelante son glifos de Nerd Fonts: el botón pinta el mismo
    // carácter de la misma fuente que el lienzo, así que también enseña lo que
    // se va a estampar.
    { id: 'sello-correcto', label: 'Correcto' },
    { id: 'sello-incorrecto', label: 'Incorrecto' },
    { id: 'sello-prohibido', label: 'Prohibido' },
    { id: 'sello-alerta', label: 'Alerta' },
    { id: 'sello-info', label: 'Información' },
    { id: 'sello-duda', label: 'Duda' },
    { id: 'sello-idea', label: 'Idea' },
    { id: 'sello-corazon', label: 'Corazón' },
    { id: 'sello-me-gusta', label: 'Me gusta' },
    { id: 'sello-no-me-gusta', label: 'No me gusta' },
    { id: 'sello-bicho', label: 'Fallo' },
    { id: 'sello-cohete', label: 'Lanzamiento' },
    { id: 'sello-fuego', label: 'Urgente' },
    { id: 'sello-bandera', label: 'Bandera' },
    { id: 'sello-candado', label: 'Candado' },
    { id: 'sello-chincheta', label: 'Chincheta' },
    { id: 'sello-flecha-arriba', label: 'Flecha arriba' },
    { id: 'sello-flecha-abajo', label: 'Flecha abajo' },
    { id: 'sello-flecha-izquierda', label: 'Flecha izquierda' },
    { id: 'sello-flecha-derecha', label: 'Flecha derecha' },
  ]

  const stamping = $derived(tool === 'stamp')
  /** La opción de marco se enseña con la lupa elegida o una lupa seleccionada. */
  const magnifying = $derived(tool === 'magnify' || selectedKind === 'magnify')

  /** Tamaños que se ofrecen, como porcentaje del original. */
  const ZOOMS = [0.25, 0.5, 1, 2]

  /** Márgenes del lienzo extendido, en píxeles. */
  const MARGINS = [0, 40, 120]

  /** Intensidades de ocultación, en píxeles. */
  const STRENGTHS = [6, 14, 28]

  const masking = $derived(tool === 'blur' || tool === 'pixelate' || tool === 'redact')
  const reversible = $derived(tool === 'blur' || tool === 'pixelate')

  /**
   * Dos filas de diez: arriba la paleta de la guía de estilo y los neutros,
   * abajo los colores vivos de anotar. El hueco que falta en la segunda fila
   * es el del color a medida.
   */
  const COLORS = [
    '#E63946', '#F1FAEE', '#0D1B2A', '#F4A261', '#2A9D8F', '#457B9D',
    '#FFFFFF', '#000000', '#8E9AAF', '#8D5A3B',
    '#FFD60A', '#FF8C00', '#FF4D8D', '#D6249F', '#8B5CF6', '#2563EB',
    '#00B4D8', '#22C55E', '#A3E635',
  ]

  /** El color elegido, si no es ninguno de la paleta: lo enseña la muestra a medida. */
  const aMedida = $derived(COLORS.includes(style.color) ? null : style.color)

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
      <button type="button" class="ghost" onclick={oncancelregion}>
        <Icono nombre="cerrar" />
        Cancelar (Esc)
      </button>
      <button
        type="button"
        class="btn btn-primario btn-compacto"
        disabled={!canApplyRegion}
        onclick={onapplyregion}
      >
        <Icono nombre="hecho" />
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
        <Icono nombre={item.icono} />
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
        <Icono nombre={item.icono} />
      </button>
    {/each}
  </div>

  <div class="group colores" role="group" aria-label="Color">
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
    <!--
      `onchange` y no `oninput`: con una anotación seleccionada cada cambio de
      estilo entra en el historial, y arrastrar por el selector dejaría un
      deshacer por cada tono por el que pasa el ratón.

      En mayúsculas porque el selector las da en minúsculas y la paleta está en
      mayúsculas: elegir a mano un color que ya es de la paleta tiene que
      marcar su muestra, no la de «a medida».
    -->
    <label
      class="swatch a-medida"
      class:active={aMedida !== null}
      class:vacia={aMedida === null}
      style={aMedida === null ? undefined : `--swatch: ${aMedida}`}
      title={aMedida === null ? 'Otro color…' : `Color ${aMedida}. Pulsa para cambiarlo`}
    >
      <input
        type="color"
        aria-label="Otro color"
        value={style.color}
        onchange={(e) => onstyle({ ...style, color: e.currentTarget.value.toUpperCase() })}
      />
      {#if aMedida === null}
        <span aria-hidden="true">+</span>
      {/if}
    </label>
  </div>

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

  <!--
    Grosor va pegado a Color, y los grupos que aparecen y desaparecen —sello,
    marco de la lupa, intensidad— detrás de los dos.

    Estaba al revés: los contextuales se metían **entre** Color y Grosor, así
    que elegir el sello empujaba el grosor a otro sitio de la barra y había que
    volver a buscarlo. Lo que cambia de sitio tiene que ser lo de la derecha,
    nunca lo que ya estaba.
  -->
  {#if stamping}
    <div class="group sellos" role="group" aria-label="Sello">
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
          <!--
            `viewBox="-1 -1 2 2"` es el cuadrado en el que piensa `trazaElSello`, y
            sin `fill-rule`: los huecos están calados por sentido de giro, que es
            lo que resuelve la regla `nonzero` de por defecto.
          -->
          {#if esSelloNerd(item.id)}
            <Nerd nombre={item.id} tamanyo="18px" />
          {:else}
            <svg class="sello" viewBox="-1 -1 2 2" aria-hidden="true" focusable="false">
              <path d={pathDelSello(item.id)} fill="currentColor" />
            </svg>
          {/if}
        </button>
      {/each}
    </div>
  {/if}

  {#if magnifying}
    <div class="group" role="group" aria-label="Lupa">
      <label class="check">
        <input
          type="checkbox"
          checked={style.magnifierFrame ?? true}
          onchange={(e) => onstyle({ ...style, magnifierFrame: e.currentTarget.checked })}
        />
        <span>Marco</span>
      </label>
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

  <div class="group" role="group" aria-label="Imagen">
    <button
      type="button"
      class="ghost"
      title="Quedarse solo con una parte de la captura (C)"
      onclick={() => onregion('crop')}
    >
      <Icono nombre="region" />
      Recortar…
    </button>
    <button
      type="button"
      class="ghost"
      disabled={busy}
      title="Quitar algo de la captura rellenando con lo que lo rodea (Q)"
      onclick={() => onregion('heal')}
    >
      <Icono nombre="quitar" />
      Quitar objeto…
    </button>
    <button
      type="button"
      class="ghost"
      disabled={busy}
      title="Sustituir el contenido por bloques de color, para ilustrar sin enseñar datos (HU-19)"
      onclick={onsimplify}
    >
      <Icono nombre="simplificar" />
      Simplificar
    </button>
    <!--
      El nivel va pegado a «Simplificar», que es lo único que lo usa. Estaba al
      final del grupo, con «Girar», el tamaño y el lienzo por medio: un
      desplegable suelto que no decía de qué era.
    -->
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
    <button
      type="button"
      class="ghost"
      title="Gira la imagen un cuarto de vuelta a la derecha; las anotaciones giran con ella"
      onclick={onrotate}
    >
      <Icono nombre="girar" />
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
  </div>

  <!--
    Acercarse para editar (HU-36). Es de la vista, no de la imagen: el «Tamaño»
    de arriba cambia lo que se exporta y esto solo cuánto se ve. Por eso va en
    su propio grupo y con otro nombre, para que no se confundan.
  -->
  <div class="group" role="group" aria-label="Vista">
    <button
      type="button"
      class="ghost"
      disabled={vista <= 1}
      title="Alejar la vista (Ctrl y menos, o Ctrl y rueda)"
      aria-label="Alejar"
      onclick={() => onvista(stepViewZoom(vista, 'out'))}
    >
      −
    </button>
    <button
      type="button"
      class="ghost vista"
      disabled={vista <= 1}
      title="Volver a ver la imagen entera (Ctrl y cero)"
      onclick={onfitview}
    >
      {Math.round(vista * 100)} %
    </button>
    <button
      type="button"
      class="ghost"
      disabled={vista >= MAX_VIEW_ZOOM}
      title="Acercar la vista para editar con detalle (Ctrl y más, o Ctrl y rueda)"
      aria-label="Acercar"
      onclick={() => onvista(stepViewZoom(vista, 'in'))}
    >
      +
    </button>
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
      <Icono nombre="deshacer" />
      Deshacer
    </button>
    <button type="button" class="ghost" disabled={!canRedo} onclick={onredo} title="Rehacer (Ctrl+Y)">
      <Icono nombre="rehacer" />
      Rehacer
    </button>
    <button
      type="button"
      class="ghost"
      disabled={!hasSelection}
      onclick={ondelete}
      title="Borrar la anotación seleccionada (Supr)"
    >
      <Icono nombre="borrar" />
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
      <Icono nombre="cerrar" />
      Cerrar
    </button>
    <!--
      «Copiar ruta» vive aquí y no bajo la imagen, donde estaba: es una acción, y
      las acciones de esta pantalla están todas en esta barra. Abajo se queda la
      ruta para leerla y seleccionarla, que es lo que necesita sitio.
    -->
    {#if rutaDelArchivo !== null}
      <button
        type="button"
        class="ghost"
        onclick={oncopypath}
        title="Copiar la ruta del archivo"
      >
        <Icono nombre="copiar-ruta" />
        Copiar ruta
      </button>
    {/if}
    <!--
      Dos «copiar», no uno (HU-34). Lo normal es querer la anotada, pero a
      veces hace falta pegar la captura limpia sin deshacer lo dibujado; antes
      la única forma era cerrar el editor e ir a buscarla.
    -->
    <button
      type="button"
      class="btn btn-compacto"
      disabled={busy}
      onclick={oncopyoriginal}
      title="Copiar la captura tal como se tomó, sin lo dibujado"
    >
      <Icono nombre="copiar" />
      Copiar original
    </button>
    <button
      type="button"
      class="btn btn-compacto"
      disabled={busy}
      onclick={() => onexport({ save: false, clipboard: true })}
      title="Copiar la imagen con las anotaciones al portapapeles"
    >
      <Icono nombre="copiar" />
      Copiar editado
    </button>
    <button
      type="button"
      class="btn btn-primario btn-compacto"
      disabled={busy}
      onclick={() => onexport({ save: true, clipboard: false })}
      title={empty ? 'Guarda la captura tal cual, sin anotaciones' : 'Guardar la imagen anotada'}
    >
      <Icono nombre="guardar" />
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

  /* 32 px para un icono de 24 con 4 px de aire por lado. Antes eran 30 y un
     glifo de texto; con el icono de Fluent dentro quedaba demasiado justo. */
  .tool {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    /* Para los botones de herramienta da igual, que dentro llevan un SVG. Es por
       los sellos: su glifo (✔ ✘ ⚠ ★ ☠) sí es texto, porque es el dibujo que se
       estampa en la imagen y no cromo de la interfaz. */
    font-size: var(--text-base);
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

  /* El sello se pinta a 18 px dentro del botón de 32: es un dibujo macizo, y a
     24 como los iconos de trazo pesaba demasiado al lado de ellos. */
  .sello {
    width: 18px;
    height: 18px;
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

  /* Veinte muestras en fila ocupaban media barra. En dos filas caben en el
     ancho que antes llevaban diez, y el hueco deja sitio al anillo de la activa. */
  .colores {
    display: grid;
    grid-template-columns: repeat(10, 20px);
    gap: 6px;
  }

  /* La muestra a medida es el propio selector: el `input` ocupa toda la
     muestra, invisible, para que pulsarla abra el diálogo del sistema sin
     enseñar el recuadro que el navegador le pone a un `type="color"`. */
  .a-medida {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    line-height: 1;
    cursor: pointer;
  }

  .a-medida.vacia {
    background: none;
    border-style: dashed;
  }

  .a-medida:hover {
    color: var(--text-primary);
    border-color: var(--text-primary);
  }

  .a-medida input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    opacity: 0;
    cursor: pointer;
  }

  .a-medida:focus-within {
    outline: 2px solid var(--snat-red);
    outline-offset: 2px;
  }

  /* Veinticinco sellos no caben en una línea junto al resto de la barra: el
     grupo se parte en filas en vez de empujar la salida fuera de la ventana. */
  .sellos {
    flex-wrap: wrap;
    max-width: 440px;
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

  /* El fantasma de la barra es más apretado que el `.btn-sutil` general: esta
     superficie tiene veinte controles en una fila y la densidad es a propósito. */
  .ghost {
    display: inline-flex;
    gap: var(--space-1);
    align-items: center;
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

  button:disabled {
    color: var(--text-muted);
    cursor: not-allowed;
  }
</style>
