<script lang="ts">
  /**
   * Un botón que abre una lista con buscador, en vez de una fila de chips.
   *
   * # Por qué existe
   *
   * Las etiquetas y los álbumes se pintaban como un chip cada uno, todos a la
   * vez, en la barra de filtros. Con tres funciona; con trescientos la barra se
   * llena y deja de ser usable —fue lo que se reportó—. Aquí el filtro ocupa
   * **siempre lo mismo**: un botón. La lista larga vive dentro, con su propio
   * scroll y un buscador para no recorrerla a mano.
   *
   * # Un componente, tres usos
   *
   * Filtrar por etiqueta, filtrar por álbum y «mover las marcadas a un álbum»
   * son la misma forma: elegir uno de una lista que puede ser larga. Tenerlos
   * en un solo componente evita que se arregle uno y los otros dos sigan
   * creciendo.
   *
   * En modo filtro, `selectedId` marca cuál está activo y volver a elegirlo lo
   * quita. En modo acción se pasa `selectedId={null}` y cada elección ejecuta
   * algo y cierra, sin dejar nada seleccionado.
   */
  interface Opcion {
    id: string
    label: string
    /** Número al lado, como cuántas capturas lleva. Opcional. */
    count?: number
  }

  interface Props {
    /** Texto del botón cuando no hay nada elegido: «Etiqueta», «Álbum»… */
    label: string
    opciones: Opcion[]
    /** El id elegido, o `null`. En modo acción va siempre `null`. */
    selectedId?: string | null
    /** Se llama con el id elegido, o con `null` al deseleccionar el activo. */
    onelegir: (id: string | null) => void
    /** Texto del buscador; por defecto «Buscar…». */
    placeholder?: string
    /** Qué poner cuando la lista está vacía del todo. */
    vacio?: string
  }

  let {
    label,
    opciones,
    selectedId = null,
    onelegir,
    placeholder = 'Buscar…',
    vacio = 'No hay nada todavía',
  }: Props = $props()

  let abierto = $state(false)
  let busca = $state('')
  let campo = $state<HTMLInputElement | null>(null)

  const elegido = $derived(opciones.find((o) => o.id === selectedId) ?? null)

  const filtradas = $derived.by(() => {
    const term = busca.trim().toLowerCase()
    if (term === '') return opciones
    return opciones.filter((o) => o.label.toLowerCase().includes(term))
  })

  /** Abre y limpia el buscador; el foco va al campo para poder teclear ya. */
  function abrir() {
    abierto = true
    busca = ''
  }

  function cerrar() {
    abierto = false
  }

  $effect(() => {
    // El foco se pone tras montarse el campo, no en `abrir`, porque cuando
    // `abrir` corre el input todavía no existe en el DOM.
    if (abierto) campo?.focus()
  })

  function elegir(id: string) {
    // En modo filtro, volver a tocar el activo lo quita; en modo acción
    // `selectedId` es null y esto nunca deselecciona.
    onelegir(id === selectedId ? null : id)
    cerrar()
  }
</script>

<!--
  El envoltorio se posiciona en relativo para que el panel cuelgue de él. Un
  clic fuera lo cierra: sin eso, abrir un filtro y pulsar en otro sitio dejaría
  el panel abierto tapando la galería.
-->
<div class="menu" class:abierto>
  <button
    type="button"
    class="disparador"
    class:activo={elegido !== null}
    aria-haspopup="listbox"
    aria-expanded={abierto}
    onclick={() => (abierto ? cerrar() : abrir())}
  >
    <span class="texto">{elegido ? elegido.label : label}</span>
    {#if elegido?.count !== undefined}<span class="count">{elegido.count}</span>{/if}
    <span class="flecha" aria-hidden="true">▾</span>
  </button>

  {#if abierto}
    <!-- Una capa invisible bajo el panel captura el clic fuera para cerrarlo. -->
    <button
      type="button"
      class="fondo"
      aria-label="Cerrar la lista"
      tabindex="-1"
      onclick={cerrar}
    ></button>

    <div class="panel" role="listbox">
      <input
        bind:this={campo}
        bind:value={busca}
        type="search"
        class="buscador"
        {placeholder}
        aria-label={placeholder}
        onkeydown={(e) => {
          if (e.key === 'Escape') cerrar()
          // Enter con un solo resultado lo elige: teclear y confirmar sin ratón.
          const unica = filtradas.length === 1 ? filtradas[0] : null
          if (e.key === 'Enter' && unica) elegir(unica.id)
        }}
      />

      <div class="lista">
        {#if opciones.length === 0}
          <p class="mensaje">{vacio}</p>
        {:else if filtradas.length === 0}
          <p class="mensaje">Nada coincide con «{busca.trim()}».</p>
        {:else}
          {#each filtradas as opcion (opcion.id)}
            <button
              type="button"
              class="opcion"
              class:elegida={opcion.id === selectedId}
              role="option"
              aria-selected={opcion.id === selectedId}
              onclick={() => elegir(opcion.id)}
            >
              <span class="texto">{opcion.label}</span>
              {#if opcion.count !== undefined}<span class="count">{opcion.count}</span>{/if}
            </button>
          {/each}
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .menu {
    position: relative;
    display: inline-flex;
  }

  .disparador {
    display: inline-flex;
    gap: var(--space-1);
    align-items: center;
    padding: var(--space-1) var(--space-3);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    max-width: 22ch;
  }

  .disparador:hover {
    color: var(--text-primary);
  }

  .disparador.activo {
    background: color-mix(in srgb, var(--snat-red) 18%, transparent);
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .disparador .texto {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .flecha {
    font-size: var(--text-xs);
    opacity: 0.7;
  }

  /* Ocupa la ventana entera pero es transparente: solo está para recibir el
     clic que cierra el panel. Va por debajo del panel en el mismo apilado. */
  .fondo {
    position: fixed;
    inset: 0;
    z-index: 10;
    background: none;
    border: none;
    cursor: default;
  }

  .panel {
    position: absolute;
    z-index: 11;
    top: calc(100% + var(--space-1));
    left: 0;
    width: max(100%, 24ch);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.35);
    padding: var(--space-2);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .buscador {
    padding: var(--space-1) var(--space-2);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  /* El scroll vive aquí: la lista crece hasta este alto y luego se desplaza,
     que es lo que hace que la barra de filtros no dependa de cuántas haya. */
  .lista {
    display: flex;
    flex-direction: column;
    max-height: 40vh;
    overflow-y: auto;
  }

  .opcion {
    display: flex;
    justify-content: space-between;
    gap: var(--space-2);
    align-items: center;
    padding: var(--space-1) var(--space-2);
    background: none;
    border: none;
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
    text-align: left;
  }

  .opcion:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .opcion.elegida {
    color: var(--text-primary);
    font-weight: 500;
  }

  .opcion .texto {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .count {
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .mensaje {
    color: var(--text-muted);
    font-size: var(--text-sm);
    padding: var(--space-2);
    margin: 0;
  }
</style>
