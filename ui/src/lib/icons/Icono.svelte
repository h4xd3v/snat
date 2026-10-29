<script lang="ts">
  /**
   * Un icono del sprite de Fluent.
   *
   * No pinta el SVG: apunta con `<use>` a un `<symbol>` del sprite, que se monta una
   * sola vez por ventana (`sprite.generated.svelte`). Así el mismo icono usado en
   * veinte sitios ocupa una vez en el documento.
   *
   * El color no se pasa como propiedad: el símbolo lleva `fill="currentColor"`, así
   * que el icono hereda el `color` del botón que lo contiene. Eso es lo que hace que
   * hover, `:disabled` y foco funcionen solos, sin una regla de color por estado.
   *
   * Ver los skills `fluentui-system-icons` (elegir el icono) y `rust-svg-font-icons`
   * (cómo se genera el sprite).
   */
  import { TAMANYO_NATIVO, TIENE_RELLENO, type NombreDeIcono } from './nombres.generated'

  interface Props {
    nombre: NombreDeIcono
    /**
     * `true` para la variante rellena, que es como Snat marca el estado activo.
     *
     * Si el icono no tiene variante rellena se usa la normal: un icono normal donde
     * se esperaba uno relleno se nota poco, y un hueco en la pantalla se nota mucho.
     * Qué iconos la tienen está en `TIENE_RELLENO`, y se declara en `iconos.lista`.
     */
    relleno?: boolean
    /**
     * Lado en píxeles. Por omisión, el tamaño con el que está dibujado.
     *
     * Casi nunca hay que pasarlo. Cada tamaño de Fluent es un dibujo propio, hecho
     * para su rejilla de píxeles, así que pintar el de 24 a 16 px da trazos de
     * 1,33 px que salen grises y sucios al lado del texto. Si hace falta otro
     * tamaño, lo correcto es añadir el dibujo nativo a `iconos.lista`.
     */
    tamanyo?: number
    /** Clase extra, para posicionarlo desde el componente que lo usa. */
    clase?: string
  }

  let { nombre, relleno = false, tamanyo, clase = '' }: Props = $props()

  const lado = $derived(tamanyo ?? TAMANYO_NATIVO[nombre])
  const simbolo = $derived(
    relleno && TIENE_RELLENO.has(nombre) ? `i-${nombre}-filled` : `i-${nombre}`,
  )
</script>

<!--
  Siempre `aria-hidden`. Un icono junto a texto leído en voz alta duplicaría la
  etiqueta; y un icono solo va dentro de un botón que lleva su propio `aria-label`.
  Ningún icono es la única forma de entender una acción.
-->
<svg
  class="icono {clase}"
  width={lado}
  height={lado}
  aria-hidden="true"
  focusable="false"
>
  <use href="#{simbolo}" />
</svg>

<style>
  .icono {
    display: block;
    /* Que no se encoja dentro de un flex: un icono a medias es peor que ninguno. */
    flex: none;
    fill: currentColor;
  }
</style>
