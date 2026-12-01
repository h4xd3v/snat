<script lang="ts">
  /**
   * Filtro por rango de fechas de la biblioteca (HU-25).
   *
   * # Por qué atajos y no solo dos campos
   *
   * Lo que se busca casi siempre es «las de hoy», «las de esta semana», «las de
   * la última hora»: una ventana relativa a ahora. Dos campos de fecha lo
   * resuelven, pero obligan a saber qué día es y a teclearlo dos veces. Los
   * atajos están para eso; los campos quedan para el caso raro.
   *
   * # Qué se manda
   *
   * Dos instantes en RFC 3339 con la zona local: el **desde** incluido y el
   * **hasta** excluido. Así «hasta el 21» es «antes del 22 a las 0:00», que es
   * lo que el usuario quiere decir cuando elige el 21 como fin. La biblioteca
   * los pasa a UTC antes de comparar.
   */
  import Nerd from './icons/Nerd.svelte'

  /** Lo que el filtro deja puesto: los dos límites, o `null` si no hay rango. */
  export interface RangoFechas {
    /** Desde, incluido, en RFC 3339. */
    from: string | null
    /** Hasta, excluido, en RFC 3339. */
    to: string | null
    /** Cómo se lee en el botón: «Hoy», «7 días», «12 nov – 21 nov»… */
    etiqueta: string
  }

  interface Props {
    rango: RangoFechas | null
    onelegir: (rango: RangoFechas | null) => void
  }

  let { rango, onelegir }: Props = $props()

  let abierto = $state(false)
  /** Los campos del rango a medida, como `YYYY-MM-DD`. */
  let desde = $state('')
  let hasta = $state('')

  /** El comienzo del día local de una fecha `YYYY-MM-DD`. */
  function inicioDelDia(fecha: string): Date | null {
    const [a, m, d] = fecha.split('-').map(Number)
    if (!a || !m || !d) return null
    return new Date(a, m - 1, d)
  }

  /** La misma fecha, un número de días después. */
  function masDias(fecha: Date, dias: number): Date {
    const copia = new Date(fecha)
    copia.setDate(copia.getDate() + dias)
    return copia
  }

  /** Hoy a las 0:00, hora local. */
  function hoy(): Date {
    const ahora = new Date()
    return new Date(ahora.getFullYear(), ahora.getMonth(), ahora.getDate())
  }

  function corta(fecha: Date): string {
    return fecha.toLocaleDateString('es-ES', { day: '2-digit', month: 'short' })
  }

  /**
   * Los atajos, relativos a ahora.
   *
   * Se calculan al elegir y no al abrir el panel: un panel abierto a las 23:59
   * y pulsado a las 0:01 tiene que decir «hoy» del día nuevo.
   */
  const ATAJOS: { id: string; etiqueta: string; rango: () => RangoFechas }[] = [
    {
      id: 'hora',
      etiqueta: 'Última hora',
      rango: () => ({
        from: new Date(Date.now() - 60 * 60 * 1000).toISOString(),
        to: null,
        etiqueta: 'Última hora',
      }),
    },
    {
      id: 'hoy',
      etiqueta: 'Hoy',
      rango: () => ({ from: hoy().toISOString(), to: null, etiqueta: 'Hoy' }),
    },
    {
      id: 'ayer',
      etiqueta: 'Ayer',
      rango: () => ({
        from: masDias(hoy(), -1).toISOString(),
        to: hoy().toISOString(),
        etiqueta: 'Ayer',
      }),
    },
    {
      id: '7',
      etiqueta: 'Últimos 7 días',
      rango: () => ({ from: masDias(hoy(), -6).toISOString(), to: null, etiqueta: '7 días' }),
    },
    {
      id: '30',
      etiqueta: 'Últimos 30 días',
      rango: () => ({ from: masDias(hoy(), -29).toISOString(), to: null, etiqueta: '30 días' }),
    },
  ]

  function elige(nuevo: RangoFechas | null) {
    onelegir(nuevo)
    abierto = false
  }

  /** Aplica los dos campos, los que estén rellenos. */
  function aplicaAMedida() {
    const inicio = desde === '' ? null : inicioDelDia(desde)
    const fin = hasta === '' ? null : inicioDelDia(hasta)
    if (inicio === null && fin === null) {
      elige(null)
      return
    }

    // El «hasta» del campo es un día entero: se manda el comienzo del siguiente.
    const finExcluido = fin === null ? null : masDias(fin, 1)
    const etiqueta =
      inicio !== null && fin !== null
        ? `${corta(inicio)} – ${corta(fin)}`
        : inicio !== null
          ? `Desde ${corta(inicio)}`
          : `Hasta ${corta(fin as Date)}`

    elige({
      from: inicio?.toISOString() ?? null,
      to: finExcluido?.toISOString() ?? null,
      etiqueta,
    })
  }
</script>

<!--
  Misma forma que `MenuBuscable`: un botón que ocupa siempre lo mismo y un panel
  que cuelga de él, con una capa invisible detrás para cerrarlo al pulsar fuera.
-->
<div class="menu" class:abierto>
  <button
    type="button"
    class="chip"
    aria-pressed={rango !== null}
    aria-haspopup="dialog"
    aria-expanded={abierto}
    title="Solo las capturas de un periodo"
    onclick={() => (abierto = !abierto)}
  >
    <Nerd nombre="filtro-fecha" />
    {rango === null ? 'Fecha' : rango.etiqueta}
  </button>

  {#if abierto}
    <button type="button" class="fondo" aria-label="Cerrar" tabindex="-1" onclick={() => (abierto = false)}></button>

    <div class="panel" role="dialog" aria-label="Filtrar por fecha">
      <div class="atajos">
        {#each ATAJOS as atajo (atajo.id)}
          <button
            type="button"
            class="chip"
            aria-pressed={rango?.etiqueta === atajo.rango().etiqueta}
            onclick={() => elige(atajo.rango())}
          >
            {atajo.etiqueta}
          </button>
        {/each}
      </div>

      <p class="eyebrow">A medida</p>
      <div class="campos">
        <label>
          <span>Desde</span>
          <input type="date" bind:value={desde} max={hasta || undefined} />
        </label>
        <label>
          <span>Hasta</span>
          <input type="date" bind:value={hasta} min={desde || undefined} />
        </label>
        <button type="button" class="btn btn-compacto" onclick={aplicaAMedida}>Aplicar</button>
      </div>

      {#if rango !== null}
        <button type="button" class="btn btn-sutil btn-compacto" onclick={() => elige(null)}>
          Quitar el filtro de fecha
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .menu {
    position: relative;
    display: inline-flex;
  }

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
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    width: max-content;
    max-width: min(90vw, 40ch);
    padding: var(--space-3);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.35);
  }

  .atajos {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .panel .eyebrow {
    margin: 0;
  }

  .campos {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: end;
  }

  .campos label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .campos input {
    padding: var(--space-1) var(--space-2);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-family: inherit;
    font-size: var(--text-sm);
    color-scheme: dark;
  }
</style>
