<script lang="ts">
  /**
   * Un glifo de Nerd Fonts Symbols.
   *
   * Es el hermano de `Icono`: mismo papel, otra fuente de dibujos. Cuándo va
   * uno y cuándo el otro lo dice el ADR 0022: Fluent para las acciones y el
   * mobiliario de la interfaz; Nerd para lo que Fluent no tiene ni va a tener,
   * que son los logotipos —lenguajes, aplicaciones, marcas— y los símbolos de
   * terminal.
   *
   * El color se hereda del texto, como en `Icono`: el glifo es un carácter y
   * toma el `color` del botón que lo contiene, así que hover, `:disabled` y
   * foco funcionan solos.
   */
  import { GLIFO_NERD, type NombreNerd } from './nerd.generated'

  interface Props {
    nombre: NombreNerd
    /**
     * Tamaño de la caja, como valor CSS (`20px`, `1.5em`). Por omisión, el del
     * texto que lo rodea, que es lo que lo alinea con un `Icono` de 20 px.
     */
    tamanyo?: string
    /** Clase extra, para posicionarlo desde el componente que lo usa. */
    clase?: string
  }

  let { nombre, tamanyo, clase = '' }: Props = $props()
</script>

<!--
  Siempre `aria-hidden`, por lo mismo que `Icono`: un glifo junto a texto leído
  en voz alta duplicaría la etiqueta, y además estos caracteres son de uso
  privado y un lector de pantalla no sabría qué decir de ellos.

  El carácter va en `data-glifo` y lo pinta un `::before` (ver `nerd.css`), no
  el contenido del elemento. Así **no forma parte del texto**: seleccionar y
  copiar el nombre de una captura no arrastra un carácter de uso privado, y
  `textContent` de un botón sigue siendo su etiqueta y nada más.
-->
<span
  class="nerd {clase}"
  data-glifo={GLIFO_NERD[nombre]}
  style={tamanyo === undefined ? undefined : `font-size: ${tamanyo}`}
  aria-hidden="true"
></span>
