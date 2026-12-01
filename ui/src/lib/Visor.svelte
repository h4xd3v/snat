<script lang="ts">
  /**
   * Visor de la biblioteca: ver una captura entera sin abrir el editor (HU-25).
   *
   * # Por qué existe
   *
   * Hasta ahora la única forma de ver una captura a tamaño real desde la
   * galería era «Anotar», que monta el editor con su lienzo y sus herramientas.
   * Para mirar si es la imagen que se buscaba, eso es demasiado: el visor
   * enseña la imagen, deja pasar a la anterior y a la siguiente, y nada más.
   *
   * # Original y editada
   *
   * Una captura con edición guardada tiene dos imágenes (HU-34): el archivo
   * original y la aplanada con las anotaciones. El visor enseña una u otra, y
   * arranca en la editada cuando la hay, porque es la versión en la que el
   * usuario trabajó.
   *
   * # La marca de agua
   *
   * Las dos imágenes están limpias en disco; la marca es una capa (HU-32). Se
   * pinta encima igual que en las miniaturas, salvo en las capturas que ya la
   * llevan quemada dentro.
   */
  import Icono from './icons/Icono.svelte'
  import Nerd from './icons/Nerd.svelte'
  import Marca from './Marca.svelte'
  import { assetUrl, stageCapture } from './ipc'
  import { toAppError, type AppError, type Capture, type WatermarkConfig } from './types'

  interface Props {
    /** Las capturas entre las que se navega, en el orden de la galería. */
    capturas: Capture[]
    /** Cuál se está viendo. */
    indice: number
    marca: WatermarkConfig | null
    logo: string | null
    onerror: (error: AppError) => void
    onclose: () => void
    /** Pasar a otra de la lista. */
    onnavegar: (indice: number) => void
    /** Abrir en el editor la que se está viendo. */
    onanotar: (id: number) => void
  }

  let { capturas, indice, marca, logo, onerror, onclose, onnavegar, onanotar }: Props = $props()

  const captura = $derived(capturas[indice] ?? null)
  const hayAnterior = $derived(indice > 0)
  const haySiguiente = $derived(indice < capturas.length - 1)

  /** Las copias temporales de la captura actual, cuando llegan. */
  let original = $state<string | null>(null)
  let editada = $state<string | null>(null)
  let cargando = $state(false)
  type Version = 'original' | 'editada'
  /** Qué versión eligió el usuario; sin elección, la editada si la hay. */
  let versionElegida = $state<Version | null>(null)
  const version = $derived<Version>(
    versionElegida === 'editada' && editada === null
      ? 'original'
      : (versionElegida ?? (editada !== null ? 'editada' : 'original')),
  )
  const src = $derived(version === 'editada' ? editada : original)
  /** A tamaño real, con desplazamiento, en vez de encajada en la ventana. */
  let tamanoReal = $state(false)

  /**
   * El identificador de la captura que se ve, que es de lo que depende pedir
   * sus copias.
   *
   * Es un número aparte y no `captura` entera a propósito: la galería vuelve a
   * leer su lista cada vez que algo cambia —una edición guardada, un contador,
   * un espacio— y entonces `captura` es **otro objeto con el mismo id**. Si
   * las copias dependieran del objeto, cada relectura volvería a copiar el
   * archivo y devolvería el visor a la versión editada aunque el usuario
   * acabara de pasar a la original.
   */
  const idActual = $derived(captura?.id ?? null)

  // Al cambiar de captura se piden sus copias. Lo que se veía se mantiene
  // hasta que llegue lo nuevo: un hueco negro entre una y otra se lee como un
  // error, y la copia tarda un instante.
  $effect(() => {
    const id = idActual
    if (id === null) return

    cargando = true
    void stageCapture(id)
      .then((copias) => {
        // Si mientras tanto se pasó a otra, esta respuesta ya no vale.
        if (idActual !== id) return
        original = copias.original
        editada = copias.edited
        versionElegida = null
      })
      .catch((failure) => onerror(toAppError(failure)))
      .finally(() => {
        if (idActual === id) cargando = false
      })
  })

  function alTeclear(event: KeyboardEvent) {
    if (event.key === 'Escape') onclose()
    else if (event.key === 'ArrowLeft' && hayAnterior) onnavegar(indice - 1)
    else if (event.key === 'ArrowRight' && haySiguiente) onnavegar(indice + 1)
    else return
    event.preventDefault()
  }

  function cuando(c: Capture): string {
    return new Date(c.capturedAt).toLocaleString('es-ES', {
      day: '2-digit',
      month: 'short',
      year: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    })
  }
</script>

<svelte:window onkeydown={alTeclear} />

{#if captura !== null}
  <!--
    `role="dialog"` con `aria-modal`: aquí sí es modal de verdad —tapa la
    ventana, el teclado es suyo y Escape lo cierra—, al revés que la
    confirmación de borrado de la galería.
  -->
  <div class="visor" role="dialog" aria-modal="true" aria-label="Visor de capturas">
    <header class="barra">
      <div class="quien">
        <strong>{captura.source}</strong>
        <span class="data">{cuando(captura)}</span>
        <span class="data">{captura.width} × {captura.height} px</span>
        <span class="data">{indice + 1} / {capturas.length}</span>
      </div>

      <div class="acciones">
        {#if editada !== null}
          <!-- Las dos versiones, como una sola pieza con dos posiciones. -->
          <div class="versiones" role="group" aria-label="Qué versión se enseña">
            <button
              type="button"
              class="chip"
              aria-pressed={version === 'original'}
              onclick={() => (versionElegida = 'original')}
            >
              Original
            </button>
            <button
              type="button"
              class="chip"
              aria-pressed={version === 'editada'}
              onclick={() => (versionElegida = 'editada')}
            >
              Editada
            </button>
          </div>
        {:else if captura.edits !== null}
          <!--
            Hay edición pero no imagen aplanada: la guardó una versión anterior
            de Snat (HU-34). Decirlo evita buscar un botón que no va a aparecer.
          -->
          <span class="aviso" title="Ábrela con «Anotar» y pulsa «Guardar edición» para tener la versión editada aquí">
            Edición sin imagen
          </span>
        {/if}

        <button
          type="button"
          class="chip"
          aria-pressed={tamanoReal}
          title={tamanoReal ? 'Encajar en la ventana' : 'Ver a tamaño real, píxel a píxel'}
          onclick={() => (tamanoReal = !tamanoReal)}
        >
          <Nerd nombre={tamanoReal ? 'visor-ajustar' : 'visor-real'} />
          {tamanoReal ? 'Encajar' : 'Tamaño real'}
        </button>

        <button type="button" class="btn btn-compacto" onclick={() => onanotar(captura.id)}>
          <Icono nombre="editar" />
          Anotar
        </button>

        <button type="button" class="btn btn-sutil btn-compacto" aria-label="Cerrar el visor" onclick={onclose}>
          <Icono nombre="cerrar" />
          Cerrar
        </button>
      </div>
    </header>

    <div class="escena" class:real={tamanoReal}>
      <button
        type="button"
        class="flecha anterior"
        disabled={!hayAnterior}
        aria-label="Anterior"
        onclick={() => onnavegar(indice - 1)}
      >
        ‹
      </button>

      <div class="lienzo" class:cargando>
        {#if src !== null}
          <!--
            La marca se ancla al marco de la imagen y no a la escena: tiene que
            caer en la esquina de la captura, no en la esquina de la pantalla.
          -->
          <div class="marco">
            <img src={assetUrl(src)} alt="Captura de {captura.source}" />
            <Marca marca={captura.watermark === null ? marca : null} {logo} />
          </div>
        {:else if cargando}
          <p class="nota">Cargando…</p>
        {/if}
      </div>

      <button
        type="button"
        class="flecha siguiente"
        disabled={!haySiguiente}
        aria-label="Siguiente"
        onclick={() => onnavegar(indice + 1)}
      >
        ›
      </button>
    </div>
  </div>
{/if}

<style>
  .visor {
    position: fixed;
    inset: 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    background: color-mix(in srgb, var(--surface-0, #000) 94%, transparent);
    color: var(--text-primary);
  }

  .barra {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
    justify-content: space-between;
    padding: var(--space-3) var(--space-4);
    background: var(--surface-1);
    border-bottom: 1px solid var(--line);
  }

  .quien {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: baseline;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .quien strong {
    color: var(--text-primary);
  }

  .acciones {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  .versiones {
    display: inline-flex;
    gap: 2px;
  }

  .aviso {
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .escena {
    display: grid;
    grid-template-columns: auto 1fr auto;
    flex: 1;
    min-height: 0;
    align-items: center;
  }

  .lienzo {
    display: flex;
    align-items: center;
    justify-content: center;
    height: 100%;
    min-width: 0;
    padding: var(--space-4);
    overflow: hidden;
    transition: opacity var(--salida);
  }

  /* Mientras llega la siguiente, la actual se atenúa: dice que algo pasa sin
     quitar la imagen de debajo. */
  .lienzo.cargando {
    opacity: 0.6;
  }

  .marco {
    position: relative;
    display: inline-flex;
    max-width: 100%;
    max-height: 100%;
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.5);
  }

  .marco img {
    display: block;
    max-width: 100%;
    max-height: calc(100vh - 120px);
    object-fit: contain;
    /* Reducida para caber, se interpola suave; `pixelated` es solo para el
       selector de región, que enseña el escritorio píxel a píxel. */
    image-rendering: auto;
  }

  /* A tamaño real el lienzo se desplaza y la imagen no se encoge. */
  .escena.real .lienzo {
    align-items: flex-start;
    justify-content: flex-start;
    overflow: auto;
  }

  .escena.real .marco,
  .escena.real .marco img {
    max-width: none;
    max-height: none;
  }

  .flecha {
    padding: var(--space-4) var(--space-3);
    background: none;
    border: none;
    color: var(--text-secondary);
    font-size: 2.5rem;
    line-height: 1;
    cursor: pointer;
  }

  .flecha:hover:not(:disabled) {
    color: var(--text-primary);
  }

  .flecha:disabled {
    color: var(--line);
    cursor: default;
  }

  .nota {
    color: var(--text-muted);
  }
</style>
