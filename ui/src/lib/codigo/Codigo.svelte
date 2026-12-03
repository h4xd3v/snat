<script lang="ts">
  /**
   * Imágenes de código con resaltado de sintaxis (HU-39).
   *
   * # Por qué es una pantalla y no una herramienta del editor
   *
   * Lo demás en Snat parte de algo que ya existe: una pantalla, una ventana, una
   * imagen del disco. Esto **fabrica** una imagen desde cero a partir de texto,
   * así que no tiene nada que anotar todavía ni ninguna captura de la que
   * depender. Por eso vive en su propia pestaña y no como un lápiz más de la
   * barra del editor.
   *
   * Lo que produce entra en la biblioteca como una captura cualquiera —se
   * etiqueta, se busca, se anota, se comparte—, con una diferencia: guarda
   * además el fragmento del que salió, y eso es lo que permite cambiar una línea
   * meses después y volver a generar la imagen. Ver la v7 del esquema.
   *
   * # La vista previa es la imagen
   *
   * No hay dos caminos. El lienzo se compone al tamaño real y se enseña reducido
   * con CSS; guardar es mandar sus bytes. Ver [`./dibuja`].
   */
  import { copyCapture, saveCodeImage, saveSnippet } from '../ipc'
  import { toAppError, type AppError, type ImagenDeCodigo } from '../types'
  import Icono from '../icons/Icono.svelte'
  import Nerd from '../icons/Nerd.svelte'
  import { asegurarNerdMono } from '../icons/nerd-mono'
  import { aPng, componeEn } from './dibuja'
  import {
    vistaHttpNueva,
    componeHttpEn,
    type VistaHttp,
    type DistribucionHttp,
  } from './http'
  import {
    CODIGO_DE_MUESTRA,
    CUERPO,
    fragmentoNuevo,
    MARCOS,
    MARGEN,
    type Distribucion,
    type Fragmento,
  } from './fragmento'
  import { LISTA_DE_LENGUAJES, lenguajeDe, type IdDeLenguaje } from './lenguajes'
  import { LISTA_DE_TEMAS, type IdDeTema } from './temas'

  interface Props {
    /**
     * El fragmento con el que arranca, al venir de «Editar código» (HU-39).
     *
     * `null` es empezar de cero. Cambiarlo reinicia la pantalla: es lo que pasa
     * al elegir otra imagen en la galería mientras esta pestaña sigue montada.
     */
    inicial: Fragmento | null
    /** Imagen de la biblioteca que se está reescribiendo, o `null` si es nueva. */
    editando: number | null
    /** Avisa de que una imagen entró o cambió en la biblioteca. */
    onguardado: (imagen: ImagenDeCodigo) => void
    /** Suelta la imagen que se estaba editando y vuelve a empezar de cero. */
    onnueva: () => void
    onerror: (error: AppError) => void
  }

  let { inicial, editando, onguardado, onnueva, onerror }: Props = $props()

  // Arranca vacío y lo rellena el efecto de abajo, que es quien sabe de
  // `inicial`: leerlo también aquí sería capturar su valor de aquel momento y
  // tener dos sitios que deciden lo mismo.
  let fragmento = $state<Fragmento>(fragmentoNuevo())
  let lienzo = $state<HTMLCanvasElement | null>(null)
  let reparto = $state<Distribucion | null>(null)
  let guardando = $state(false)
  let copiando = $state(false)
  let aviso = $state<string | null>(null)
  /** Factor de escala para el lienzo: al menos 2× para que el texto no pixelee. */
  const escala = typeof window !== 'undefined' ? Math.max(2, window.devicePixelRatio || 2) : 2
  /** «codigo» o «http»: qué tipo de imagen se está creando. */
  let modo = $state<'codigo' | 'http'>('codigo')
  /** El lenguaje que había antes de entrar en HTTP, para restaurarlo al salir. */
  let lenguajeAnteDeHttp = $state<IdDeLenguaje>('ts')
  /** Estado de la vista HTTP (petición + respuesta). */
  let vista = $state<VistaHttp>(vistaHttpNueva())
  let repartoHttp = $state<DistribucionHttp | null>(null)
  /** La última imagen guardada, para poder copiarla sin volver a guardarla. */
  let ultima = $state<ImagenDeCodigo | null>(null)
  /**
   * `true` cuando el usuario eligió el lenguaje a mano.
   *
   * Mientras no lo haga, el título manda: quien escribe `main.rs` acaba de decir
   * en qué lenguaje está, y pedirle además que lo elija es pedirle dos veces lo
   * mismo. Pero si lo elige, se respeta: cambiar el título no se lo puede
   * deshacer por detrás.
   */
  let manual = $state(false)

  /** El fragmento con el que se arranca: el que venga, o uno con muestra. */
  function desde(guardado: Fragmento | null): Fragmento {
    if (guardado !== null) return { ...guardado }
    return { ...fragmentoNuevo(), codigo: CODIGO_DE_MUESTRA }
  }

  // Al llegar otro fragmento desde la galería, la pantalla se reinicia.
  $effect(() => {
    fragmento = desde(inicial)
    manual = inicial !== null
    if (inicial !== null) modo = 'codigo'
    ultima = null
    aviso = null
  })

  /**
   * `true` cuando la fuente de glifos del código está lista (ADR 0022).
   *
   * Se pide al entrar en la pantalla y solo entonces: son 2,5 MB que no hacen
   * falta en ninguna otra. El lienzo se compone sin esperar, y en cuanto la
   * fuente llega se vuelve a componer para que los glifos del texto pegado —y
   * el logotipo del lenguaje en la barra— aparezcan donde iban cuadrados.
   */
  let glifosListos = $state(false)
  $effect(() => {
    void asegurarNerdMono().then((lista) => (glifosListos = lista))
  })

  /** El logotipo del lenguaje elegido, junto al selector. */
  const iconoDelLenguaje = $derived(
    LISTA_DE_LENGUAJES.find((each) => each.id === fragmento.lenguaje)?.icono ?? 'lenguaje-texto',
  )

  // Y en cuanto algo cambia, se vuelve a componer. Es barato: unas decenas de
  // líneas de `fillText` por fotograma.
  $effect(() => {
    if (lienzo === null) return
    void glifosListos
    try {
      if (modo === 'http') {
        const r = componeHttpEn(lienzo, {
          peticion: vista.peticion,
          respuesta: vista.respuesta,
          lenguaje: fragmento.lenguaje,
          tema: fragmento.tema,
          marco: fragmento.marco,
          titulo: fragmento.titulo,
          numeros: fragmento.numeros,
          cuerpo: fragmento.cuerpo,
          margen: fragmento.margen,
          sombra: fragmento.sombra,
          ancho_maximo: vista.ancho_maximo,
        }, escala)
        repartoHttp = r
        lienzo.style.width = `${r.ancho}px`
        lienzo.style.height = ''
        reparto = null
      } else {
        const r = componeEn(lienzo, {
          codigo: fragmento.codigo,
          lenguaje: fragmento.lenguaje,
          tema: fragmento.tema,
          marco: fragmento.marco,
          titulo: fragmento.titulo,
          numeros: fragmento.numeros,
          cuerpo: fragmento.cuerpo,
          margen: fragmento.margen,
          sombra: fragmento.sombra,
          ancho_maximo: fragmento.ancho_maximo,
        }, escala)
        reparto = r
        lienzo.style.width = `${r.ancho}px`
        lienzo.style.height = ''
        repartoHttp = null
      }
    } catch (failure) {
      onerror(toAppError(failure))
    }
  })

  /** El título dice el lenguaje, mientras no se haya elegido a mano. */
  function tituloNuevo(valor: string) {
    fragmento.titulo = valor
    if (manual) return

    const delNombre = lenguajeDe(valor)
    if (delNombre !== null) fragmento.lenguaje = delNombre
  }

  /**
   * Guarda la imagen y su código.
   *
   * El orden importa y no es el mismo en los dos casos:
   *
   * - **al actualizar**, primero el texto. El texto es la verdad de la que sale
   *   la imagen, así que si algo falla entre medias, lo que queda guardado es
   *   lo que el usuario escribió y basta con volver a guardar para que la
   *   imagen lo alcance;
   * - **al crear**, primero la imagen, porque hasta que la ficha no existe no
   *   hay a qué atar el texto.
   */
  async function guarda() {
    if (lienzo === null) return

    guardando = true
    aviso = null
    try {
      const png = await aPng(lienzo)

      if (modo === 'http') {
        const imagen = await saveCodeImage(png, null)
        ultima = imagen
        aviso = 'Imagen HTTP guardada en la biblioteca'
        onguardado(imagen)
      } else if (editando !== null) {
        const json = JSON.stringify(fragmento)
        await saveSnippet(editando, json)
        const imagen = await saveCodeImage(png, editando)
        ultima = imagen
        aviso = 'Imagen actualizada en la biblioteca'
        onguardado(imagen)
      } else {
        const json = JSON.stringify(fragmento)
        const imagen = await saveCodeImage(png, null)
        await saveSnippet(imagen.id, json)
        ultima = imagen
        aviso = 'Imagen guardada en la biblioteca'
        onguardado(imagen)
      }
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      guardando = false
    }
  }

  /**
   * Copia al portapapeles la imagen ya guardada.
   *
   * Se copia desde el archivo y no desde el lienzo: así es exactamente la misma
   * imagen que hay en la biblioteca, y pasa por el mismo camino que «Copiar»
   * de la galería. Mientras no se haya guardado no hay archivo, y el botón lo
   * dice en vez de guardar por su cuenta.
   */
  async function copia() {
    if (ultima === null) return

    copiando = true
    try {
      await copyCapture(ultima.path, false)
      aviso = 'Imagen copiada al portapapeles'
    } catch (failure) {
      onerror(toAppError(failure))
    } finally {
      copiando = false
    }
  }

  const vacio = $derived(
    modo === 'http'
      ? vista.peticion.trim() === '' && vista.respuesta.trim() === ''
      : fragmento.codigo.trim() === '',
  )
</script>

<div class="codigo">
  <section class="mandos">
    <div class="modo-selector">
      <button
        type="button"
        class="btn btn-sutil modo-opcion"
        class:modo-activo={modo === 'codigo'}
        onclick={() => { modo = 'codigo'; fragmento.lenguaje = lenguajeAnteDeHttp }}
      >
        <Icono nombre="codigo" />
        Código
      </button>
      <button
        type="button"
        class="btn btn-sutil modo-opcion"
        class:modo-activo={modo === 'http'}
        onclick={() => { lenguajeAnteDeHttp = fragmento.lenguaje; modo = 'http'; fragmento.lenguaje = 'http' }}
      >
        <Icono nombre="capturar" />
        HTTP
      </button>
    </div>

    {#if modo === 'http'}
      <h2 class="eyebrow">Request</h2>
      <textarea
        class="campo fuente"
        rows="7"
        spellcheck="false"
        placeholder="Pega aquí la petición HTTP"
        aria-label="Petición HTTP"
        bind:value={vista.peticion}
      ></textarea>
      <div class="contador" class:contador-alerta={vista.peticion.length + vista.respuesta.length > 12000}>
        <span class="data">{vista.peticion.length.toLocaleString()}</span>
        <span class="contador-label"> caracteres en petición</span>
      </div>

      <h2 class="eyebrow">Response</h2>
      <textarea
        class="campo fuente"
        rows="7"
        spellcheck="false"
        placeholder="Pega aquí la respuesta HTTP"
        aria-label="Respuesta HTTP"
        bind:value={vista.respuesta}
      ></textarea>
      <div class="contador" class:contador-alerta={vista.peticion.length + vista.respuesta.length > 12000}>
        <span class="data">{vista.respuesta.length.toLocaleString()}</span>
        <span class="contador-label"> caracteres en respuesta ·
          total: <span class="data">{(vista.peticion.length + vista.respuesta.length).toLocaleString()}</span> / 12 000
        </span>
      </div>
    {:else}
      <h2 class="eyebrow">El código</h2>
      <textarea
        class="campo fuente"
        rows="14"
        spellcheck="false"
        placeholder="Pega aquí el código"
        aria-label="Código que se va a dibujar"
        bind:value={fragmento.codigo}
      ></textarea>
      <div class="contador" class:contador-alerta={fragmento.codigo.length > 12000}>
        <span class="data">{fragmento.codigo.length.toLocaleString()}</span>
        <span class="contador-label"> / 12 000 caracteres</span>
      </div>
    {/if}

    <h2 class="eyebrow con-icono"><Nerd nombre="codigo-estilo" /> Cómo se ve</h2>

    <label class="row">
      <span class="name">Lenguaje</span>
      <span class="control">
        <Nerd nombre={iconoDelLenguaje} tamanyo="20px" />
        <select
          class="campo"
          value={fragmento.lenguaje}
          onchange={(e) => {
            fragmento.lenguaje = e.currentTarget.value as IdDeLenguaje
            manual = true
          }}
        >
          {#each LISTA_DE_LENGUAJES as lenguaje (lenguaje.id)}
            <option value={lenguaje.id}>{lenguaje.nombre}</option>
          {/each}
        </select>
      </span>
    </label>

    <label class="row">
      <span class="name">Tema</span>
      <span class="control">
        <select
          class="campo"
          value={fragmento.tema}
          onchange={(e) => (fragmento.tema = e.currentTarget.value as IdDeTema)}
        >
          {#each LISTA_DE_TEMAS as tema (tema.id)}
            <option value={tema.id}>{tema.nombre}</option>
          {/each}
        </select>
      </span>
    </label>

    <label class="row">
      <span class="name">Marco</span>
      <span class="control">
        <select
          class="campo"
          value={fragmento.marco}
          onchange={(e) =>
            (fragmento.marco = e.currentTarget.value as Fragmento['marco'])}
        >
          {#each MARCOS as marco (marco.id)}
            <option value={marco.id}>{marco.nombre}</option>
          {/each}
        </select>
      </span>
    </label>

    <label class="row">
      <span class="name">Título</span>
      <span class="control">
        <input
          class="campo wide"
          type="text"
          placeholder="main.rs"
          value={fragmento.titulo}
          disabled={fragmento.marco === 'ninguno'}
          oninput={(e) => tituloNuevo(e.currentTarget.value)}
        />
      </span>
    </label>
    <p class="hint">
      Si escribes la extensión —<code>.rs</code>, <code>.py</code>— el lenguaje se
      elige solo.
    </p>

    <label class="row">
      <span class="name">Letra</span>
      <span class="control">
        <input
          type="range"
          min={CUERPO.min}
          max={CUERPO.max}
          value={fragmento.cuerpo}
          oninput={(e) => (fragmento.cuerpo = Number(e.currentTarget.value))}
        />
        <span class="value data">{fragmento.cuerpo} px</span>
      </span>
    </label>

    <label class="row">
      <span class="name">Margen</span>
      <span class="control">
        <input
          type="range"
          min={MARGEN.min}
          max={MARGEN.max}
          step="4"
          value={fragmento.margen}
          oninput={(e) => (fragmento.margen = Number(e.currentTarget.value))}
        />
        <span class="value data">{fragmento.margen} px</span>
      </span>
    </label>

    <label class="check">
      <input type="checkbox" bind:checked={fragmento.numeros} />
      <span>Números de línea</span>
    </label>

    <label class="check">
      <input type="checkbox" bind:checked={fragmento.sombra} />
      <span>Sombra bajo la ventana</span>
    </label>
    {#if fragmento.sombra && fragmento.margen < 8}
      <p class="hint">
        Con tan poco margen la sombra no cabe en la imagen, así que no se dibuja.
      </p>
    {/if}
  </section>

  <section class="salida">
    <div class="cabecera">
      <h2 class="eyebrow">Vista previa</h2>
      {#if modo === 'http' && repartoHttp !== null}
        <span class="medida data">{repartoHttp.ancho * escala} × {repartoHttp.alto * escala} px</span>
      {:else if reparto !== null}
        <span class="medida data">
          {reparto.ancho * escala} × {reparto.alto * escala} px · {reparto.lineas}
          {reparto.lineas === 1 ? 'línea' : 'líneas'}
        </span>
      {/if}
    </div>

    <div class="marco">
      <canvas bind:this={lienzo}></canvas>
    </div>

    {#if editando !== null && modo === 'codigo'}
      <p class="pista">
        Estás cambiando el código de una imagen que ya está en la biblioteca: al
        guardar se reescribe <strong>ese mismo archivo</strong> y la ficha
        conserva sus etiquetas.
      </p>
    {/if}

    <div class="acciones">
      <button
        type="button"
        class="btn btn-primario"
        disabled={guardando || vacio}
        onclick={() => void guarda()}
      >
        <Icono nombre="guardar" />
        {#if guardando}
          Guardando…
        {:else if modo === 'http'}
          Guardar imagen HTTP
        {:else if editando !== null}
          Actualizar la imagen
        {:else}
          Guardar en la biblioteca
        {/if}
      </button>

      <button
        type="button"
        class="btn"
        disabled={copiando || ultima === null}
        title={ultima === null
          ? 'Guarda la imagen primero: se copia el archivo de la biblioteca'
          : 'Copia al portapapeles la imagen guardada'}
        onclick={() => void copia()}
      >
        <Icono nombre="copiar" />
        Copiar imagen
      </button>

      {#if editando !== null}
        <button type="button" class="btn btn-sutil" onclick={onnueva}>
          <Icono nombre="agregar" />
          Empezar una nueva
        </button>
      {/if}

      {#if aviso !== null}
        <span class="aviso" role="status">{aviso}</span>
      {/if}
    </div>
  </section>
</div>

<style>
  .codigo {
    display: grid;
    grid-template-columns: minmax(280px, 380px) 1fr;
    gap: var(--space-6);
    align-items: start;
  }

  /* Con la ventana estrecha, los mandos y la vista previa se apilan: la vista
     previa pide todo el ancho que haya y no tiene sentido quitárselo. */
  @media (width < 70rem) {
    .codigo {
      grid-template-columns: 1fr;
    }
  }

  .mandos,
  .salida {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
  }

  .fuente {
    width: 100%;
    /* Con la fuente de glifos de respaldo: lo que se pega de una terminal se
       ve igual en el cuadro que en la imagen, y no como cuadrados (ADR 0022). */
    font-family: var(--font-data), 'Symbols Nerd Font Mono';
    font-size: var(--text-sm);
    line-height: 1.5;
    resize: vertical;
    /* El body lleva user-select: none para que la app no parezca una web; en
       WebView2 eso se hereda a los textarea creados con {#if} y les impide
       recibir el foco o la entrada de teclado. */
    -webkit-user-select: text;
    user-select: text;
    cursor: text;
  }

  .row {
    display: grid;
    grid-template-columns: 70px 1fr;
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

  .control select,
  .wide {
    flex: 1;
    min-width: 0;
  }

  .control input[type='range'] {
    flex: 1;
    min-width: 0;
    accent-color: var(--snat-red);
  }

  .value {
    min-width: 5ch;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    text-align: right;
  }

  .check {
    display: flex;
    gap: var(--space-3);
    align-items: center;
    font-size: var(--text-sm);
    cursor: pointer;
  }

  .hint {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .hint code {
    font-family: var(--font-data);
  }

  /* Contador de caracteres bajo cada textarea: discreto hasta que se pasa del
     límite del servidor MCP (12 000), y entonces se pone en rojo. */
  .contador {
    display: flex;
    align-items: center;
    gap: 0.15em;
    font-size: var(--text-xs);
    color: var(--text-tertiary, var(--text-muted));
    margin-top: calc(-1 * var(--space-2));
    padding-inline: var(--space-1);
  }

  .contador .data {
    font-family: var(--font-data);
  }

  .contador-alerta {
    color: var(--danger, #f87171);
  }

  .contador-label {
    white-space: nowrap;
  }

  .cabecera {
    display: flex;
    gap: var(--space-3);
    align-items: baseline;
    justify-content: space-between;
  }

  .medida {
    color: var(--text-secondary);
    font-size: var(--text-xs);
  }

  /* El lienzo se compone al tamaño real de la imagen y se enseña reducido: el
     PNG no puede depender de lo ancha que esté la ventana. */
  .marco {
    display: flex;
    overflow: auto;
    align-items: flex-start;
    justify-content: center;
    max-height: 60vh;
    padding: var(--space-3);
    background:
      repeating-conic-gradient(var(--surface-0) 0% 25%, var(--surface-1) 0% 50%) 50% / 16px
      16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
  }

  .marco canvas {
    max-width: 100%;
    height: auto;
    /* Se enseña reducido y el texto tiene que seguir leyéndose: suave, nunca
       `pixelated`. */
    image-rendering: auto;
    box-shadow: var(--sombra-1);
  }

  .acciones {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    align-items: center;
  }

  .aviso {
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .modo-selector {
    display: flex;
    gap: var(--space-1);
    padding: var(--space-1);
    background: var(--surface-1);
    border-radius: var(--radius);
  }

  .modo-opcion {
    flex: 1;
    justify-content: center;
    border-radius: var(--radius);
    font-size: var(--text-sm);
    transition: background 0.15s, color 0.15s;
  }

  .modo-activo {
    background: var(--surface-2);
    color: var(--text-primary);
    font-weight: 600;
  }
</style>
