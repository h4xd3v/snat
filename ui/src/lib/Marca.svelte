<script lang="ts">
  /**
   * La marca de agua dibujada **encima** de una imagen, sin tocarla (HU-32).
   *
   * # Por qué se pinta aquí y no viene en la imagen
   *
   * La marca es una opción que se enciende y se apaga. Si viniera estampada en
   * el archivo, apagarla no la quitaría de lo ya guardado y volver a encenderla
   * pondría dos. Pintándola como capa, la biblioteca enseña siempre **la marca
   * que hay configurada ahora mismo**: se cambia el estilo y las setecientas
   * miniaturas cambian a la vez, sin reescribir nada.
   *
   * # Por qué CSS y no un lienzo
   *
   * La galería puede tener cientos de miniaturas a la vez. Componer cada una en
   * un `<canvas>` significaría decodificar, dibujar y volver a codificar cientos
   * de imágenes cada vez que se mueve un control de los ajustes. Con CSS lo hace
   * el compositor del navegador, y el cambio se ve al instante.
   *
   * Lo que se pinta aquí es **una representación**, no el resultado exacto: al
   * copiar o exportar compone el backend con la misma configuración. Coinciden
   * en sitio, tamaño, color y transparencia, que es lo que hay que poder juzgar
   * antes de compartir; puede haber un píxel de diferencia en el redondeo.
   */
  import { assetUrl } from './ipc'
  import type { WatermarkConfig } from './types'

  interface Props {
    /** Los ajustes de la marca. Si está apagada o sin logo, no se pinta nada. */
    marca: WatermarkConfig | null
    /** Ruta en disco del logo elegido, tal como la da `listLogos`. */
    logo: string | null
  }

  let { marca, logo }: Props = $props()

  const visible = $derived(marca !== null && marca.enabled && logo !== null)
  const url = $derived(logo === null ? '' : assetUrl(logo))
  /** Los estilos que van sin color; el de esquina con color es el único que lo conserva. */
  const gris = $derived(marca !== null && marca.style !== 'logo')

  /**
   * Dónde se pega la marca en los estilos de esquina.
   *
   * El margen es porcentaje del ancho en las dos direcciones, igual que en el
   * backend: en una imagen apaisada un mismo porcentaje del alto se vería como
   * un margen distinto, y las dos versiones dejarían de parecerse.
   */
  const posicion = $derived.by(() => {
    if (marca === null) return {}
    const m = `${marca.margin}%`
    switch (marca.corner) {
      case 'topLeft':
        return { top: m, left: m }
      case 'topRight':
        return { top: m, right: m }
      case 'bottomLeft':
        return { bottom: m, left: m }
      default:
        return { bottom: m, right: m }
    }
  })

  const estiloEsquina = $derived(
    Object.entries(posicion)
      .map(([lado, valor]) => `${lado}: ${valor}`)
      .join('; '),
  )
</script>

{#if visible && marca !== null}
  <!--
    `aria-hidden` y sin texto alternativo a propósito: la marca no aporta
    información sobre la captura, y un lector de pantalla que la anunciara en
    cada una de las setecientas miniaturas sería insufrible.
  -->
  <span class="marca" class:gris aria-hidden="true">
    {#if marca.style === 'tiled'}
      <!--
        El mosaico va en un elemento sobredimensionado y girado: al rotar, las
        esquinas del contenedor quedarían sin cubrir, y un mosaico que se corta
        antes del borde se ve como un error de dibujo.
      -->
      <span
        class="mosaico"
        style="background-image: url({url}); background-size: {marca.scale}% auto; opacity: {marca
          .opacity / 100}"
      ></span>
    {:else if marca.style === 'centered'}
      <img class="centrada" src={url} alt="" style="width: {marca.scale}%; opacity: {marca.opacity / 100}" />
    {:else}
      <img
        class="esquina"
        src={url}
        alt=""
        style="{estiloEsquina}; width: {marca.scale}%; opacity: {marca.opacity / 100}"
      />
    {/if}
  </span>
{/if}

<style>
  /*
    La capa no debe robar clics: la miniatura de debajo abre el detalle, y una
    marca que se comiera el clic haría que la galería pareciera colgada.
  */
  .marca {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }

  .marca.gris img,
  .marca.gris .mosaico {
    filter: grayscale(1);
  }

  .esquina {
    position: absolute;
    height: auto;
  }

  .centrada {
    position: absolute;
    top: 50%;
    left: 50%;
    height: auto;
    transform: translate(-50%, -50%);
  }

  .mosaico {
    position: absolute;
    /* Sobra por los cuatro lados para que el giro no descubra las esquinas. */
    inset: -50%;
    background-repeat: repeat;
    transform: rotate(-30deg);
  }
</style>
