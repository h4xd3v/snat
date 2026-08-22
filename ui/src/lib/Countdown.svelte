<script lang="ts">
  /**
   * Cuenta regresiva del temporizador (HU-06).
   *
   * Ocupa la ventana entera porque durante la espera no hay nada más que hacer,
   * y porque el usuario necesita ver de un vistazo cuánto le queda para colocar
   * lo que va a capturar.
   */
  import { cancelCountdown } from './ipc'

  interface Props {
    secondsLeft: number
  }

  let { secondsLeft }: Props = $props()

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === 'Escape') {
      event.preventDefault()
      void cancelCountdown()
    }
  }
</script>

<svelte:window on:keydown={onKeyDown} />

<div class="countdown" role="status" aria-live="assertive">
  <!-- La cifra se reemplaza cada segundo; `key` fuerza el remontaje para que la
       animación se reinicie en cada tic. -->
  {#key secondsLeft}
    <span class="digit data">{secondsLeft}</span>
  {/key}
  <p class="label">Capturando en…</p>
  <button type="button" onclick={() => cancelCountdown()}>
    Cancelar <span class="key">Esc</span>
  </button>
</div>

<style>
  .countdown {
    position: fixed;
    inset: 0;
    z-index: 10;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    align-items: center;
    justify-content: center;
    background: color-mix(in srgb, var(--surface-0) 92%, transparent);
  }

  .digit {
    font-size: 7rem;
    font-weight: 300;
    line-height: 1;
    animation: tick 900ms ease-out;
  }

  /* Cada cifra entra grande y tenue y se asienta: da la sensación de conteo sin
     necesidad de una barra de progreso. */
  @keyframes tick {
    from {
      opacity: 0.35;
      transform: scale(1.18);
    }
    to {
      opacity: 1;
      transform: scale(1);
    }
  }

  .label {
    margin: 0;
    color: var(--text-secondary);
  }

  button {
    margin-top: var(--space-4);
    padding: var(--space-2) var(--space-4);
    background: transparent;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  button:hover {
    border-color: var(--snat-red);
    color: var(--text-primary);
  }

  .key {
    margin-left: var(--space-1);
    padding: 1px 5px;
    border: 1px solid var(--line-strong);
    border-radius: 3px;
    font-family: var(--font-data);
    font-size: var(--text-xs);
  }
</style>
