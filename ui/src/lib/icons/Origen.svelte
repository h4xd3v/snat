<script lang="ts">
  /**
   * El icono del origen de una captura: Fluent o Nerd, según le toque.
   *
   * Es el único sitio donde las dos familias se eligen por dato y no por
   * diseño: el origen lo decide la captura, y `iconoDeOrigen` dice con qué
   * familia se dibuja. Quien lo usa no tiene que saberlo.
   */
  import Icono from './Icono.svelte'
  import Nerd from './Nerd.svelte'
  import { iconoDeOrigen } from './origen'

  interface Props {
    /** La etiqueta del origen, tal como la guarda la biblioteca. */
    origen: string
    /** Lado en píxeles; 20 por omisión, como un `Icono` junto a texto. */
    tamanyo?: number
    clase?: string
  }

  let { origen, tamanyo = 20, clase = '' }: Props = $props()

  const icono = $derived(iconoDeOrigen(origen))
</script>

{#if 'fluent' in icono}
  <Icono nombre={icono.fluent} tamanyo={tamanyo === 20 ? undefined : tamanyo} {clase} />
{:else}
  <Nerd nombre={icono.nerd} tamanyo={`${Math.round(tamanyo * 0.8)}px`} {clase} />
{/if}
