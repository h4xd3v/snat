<script lang="ts">
  import Icono from './icons/Icono.svelte'

  /**
   * Campo para asignar un atajo global.
   *
   * No se escribe: se pulsa. Teclear «Ctrl+Shift+S» a mano invita a errores de
   * sintaxis que solo se descubren al reiniciar, así que el campo captura la
   * combinación real y la traduce al formato que espera el backend.
   */
  interface Props {
    label: string
    value: string
    onchange: (value: string) => void
  }

  let { label, value, onchange }: Props = $props()

  let listening = $state(false)

  /** Teclas que solo acompañan: por sí solas no forman un atajo. */
  const MODIFIERS = new Set(['Control', 'Shift', 'Alt', 'Meta'])

  /**
   * Traduce un `KeyboardEvent` a la sintaxis de aceleradores de Tauri.
   *
   * Devuelve `null` mientras solo haya modificadores pulsados: el usuario
   * todavía está formando la combinación.
   */
  function toAccelerator(event: KeyboardEvent): string | null {
    if (MODIFIERS.has(event.key)) return null

    const parts: string[] = []
    if (event.ctrlKey) parts.push('Ctrl')
    if (event.shiftKey) parts.push('Shift')
    if (event.altKey) parts.push('Alt')
    if (event.metaKey) parts.push('Super')

    // `event.code` da la tecla física, independiente de la distribución del
    // teclado: en un teclado español `KeyZ` sigue siendo Z.
    const code = event.code
    let key = code
    if (code.startsWith('Key')) key = code.slice(3)
    else if (code.startsWith('Digit')) key = code.slice(5)
    else if (code.startsWith('Numpad')) key = `Num${code.slice(6)}`

    parts.push(key)
    return parts.join('+')
  }

  function onKeyDown(event: KeyboardEvent) {
    if (!listening) return
    event.preventDefault()
    event.stopPropagation()

    if (event.key === 'Escape') {
      listening = false
      return
    }
    // Retroceso sin modificadores libera el atajo: es la forma habitual de
    // decir «ninguno» en este tipo de campo.
    if (event.key === 'Backspace' && !event.ctrlKey && !event.altKey && !event.shiftKey) {
      onchange('')
      listening = false
      return
    }

    const accelerator = toAccelerator(event)
    if (accelerator) {
      onchange(accelerator)
      listening = false
    }
  }
</script>

<div class="field">
  <span class="name">
    <Icono nombre="atajo" />
    {label}
  </span>
  <button
    type="button"
    class="binding"
    class:listening
    class:unset={!value}
    onclick={() => (listening = !listening)}
    onkeydown={onKeyDown}
    onblur={() => (listening = false)}
  >
    {#if listening}
      Pulsa la combinación…
    {:else if value}
      <span class="data">{value}</span>
    {:else}
      Sin atajo
    {/if}
  </button>
</div>

<style>
  .field {
    display: grid;
    grid-template-columns: 130px 1fr;
    gap: var(--space-3);
    align-items: center;
  }

  .name {
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .binding {
    padding: var(--space-2) var(--space-3);
    background: var(--surface-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius);
    color: var(--text-primary);
    font-size: var(--text-sm);
    text-align: left;
  }

  .binding:hover {
    border-color: var(--line-strong);
    background: var(--surface-2);
  }

  /* A la escucha el campo se marca en rojo: es el único momento en que las
     pulsaciones no hacen lo que harían normalmente. */
  .binding.listening {
    border-color: var(--snat-red);
    color: var(--snat-red-text);
  }

  .binding.unset {
    color: var(--text-muted);
  }
</style>
