<script lang="ts">
  /** Vista previa de la última captura, con sus datos y el acceso al archivo. */
  import { confirm, open } from '@tauri-apps/plugin-dialog'

  import Icono from './icons/Icono.svelte'
  import Nerd from './icons/Nerd.svelte'
  import Origen from './icons/Origen.svelte'
  import type { NombreDeIcono } from './icons/nombres.generated'
  import type { NombreNerd } from './icons/nerd.generated'

  import {
    assetUrl,
    copyCapture,
    copyEdited,
    copyOriginal,
    revealInExplorer,
    sendTo,
    shareDestinations,
    uploadTarget,
  } from './ipc'
  import {
    toAppError,
    type AppError,
    type CaptureOutcome,
    type ShareDestination,
  } from './types'

  interface Props {
    outcome: CaptureOutcome
    onerror: (error: AppError) => void
  }

  let { outcome, onerror }: Props = $props()

  const src = $derived(assetUrl(outcome.previewPath))
  const takenAt = $derived(
    new Date(outcome.capturedAt).toLocaleTimeString('es-ES', {
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    }),
  )

  /** Tamaño en unidades legibles; los archivos de captura van de KB a decenas de MB. */
  function formatBytes(bytes: number): string {
    const mb = bytes / 1024 / 1024
    return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(bytes / 1024)} KB`
  }

  async function reveal(path: string) {
    try {
      await revealInExplorer(path)
    } catch (error) {
      onerror(toAppError(error))
    }
  }

  /** Aviso breve tras copiar, o `null`. Se borra solo. */
  let copiado = $state<string | null>(null)
  let copiando = $state(false)

  $effect(() => {
    if (copiado === null) return
    const id = setTimeout(() => (copiado = null), 2500)
    return () => clearTimeout(id)
  })

  /**
   * Copia esta captura al portapapeles.
   *
   * Se copia la **vista previa**, que ya lleva la marca compuesta —por eso
   * `applyWatermark: false`, para no ponerla dos veces—. Faltaba poder copiar a
   * demanda: hasta ahora solo llegaba al portapapeles si el ajuste automático
   * estaba puesto.
   */
  async function copiar() {
    copiando = true
    try {
      await copyCapture(outcome.previewPath, false)
      copiado = 'Original copiado al portapapeles'
    } catch (error) {
      onerror(toAppError(error))
    } finally {
      copiando = false
    }
  }

  /**
   * Copia la **versión editada** guardada de esta captura (HU-34).
   *
   * Solo se ofrece cuando la captura tiene una imagen editada, que es lo que
   * `App` mantiene al día cuando el editor guarda o vuelve al original. Se
   * resuelve en la biblioteca, igual que desde la galería, para que las dos
   * pantallas copien la misma imagen.
   */
  async function copiarEditado() {
    if (outcome.captureId === null) return

    copiando = true
    try {
      await copyEdited(outcome.captureId)
      copiado = 'Versión editada copiada al portapapeles'
    } catch (error) {
      onerror(toAppError(error))
    } finally {
      copiando = false
    }
  }

  /**
   * Copia la captura tal como se tomó (HU-34).
   *
   * Si está en la biblioteca, se resuelve allí, para que sea la misma imagen
   * que da «Copiar original» en la galería y en el editor; si no, la vista
   * previa es lo único que hay.
   */
  async function copiarOriginal() {
    if (outcome.captureId === null) return copiar()

    copiando = true
    try {
      await copyOriginal(outcome.captureId)
      copiado = 'Original copiado al portapapeles'
    } catch (error) {
      onerror(toAppError(error))
    } finally {
      copiando = false
    }
  }

  // --- Enviar a (HU-27) ---

  /**
   * Los destinos los manda el backend en vez de estar escritos aquí.
   *
   * Es lo que hace que añadir uno al catálogo no obligue a tocar la interfaz:
   * aparece su botón solo.
   */
  let destinations = $state<ShareDestination[]>([])

  /**
   * El icono de cada destino de «enviar a» (HU-27, ADR 0022).
   *
   * Fluent donde lo tiene —copiar, carpeta—; Nerd para el correo, el enlace y
   * «abrir con», que Fluent no dibuja. Un destino nuevo del catálogo sin icono
   * aquí sale solo con su texto, que es lo que hacía antes todo.
   */
  function iconoDeDestino(id: string): { fluent: NombreDeIcono } | { nerd: NombreNerd } | null {
    switch (id) {
      case 'clipboard':
        return { fluent: 'copiar' }
      case 'folder':
      case 'explorer':
        return { fluent: 'carpeta' }
      case 'open':
        return { nerd: 'destino-abrir' }
      case 'mail':
        return { nerd: 'destino-correo' }
      case 'link':
        return { nerd: 'destino-enlace' }
      default:
        return null
    }
  }
  let sending = $state<string | null>(null)
  /** Lo que contó el último destino al terminar. */
  let sent = $state<string | null>(null)

  $effect(() => {
    void shareDestinations()
      .then((list) => (destinations = list))
      .catch(() => (destinations = []))
  })

  /**
   * Confirma antes de mandar la captura fuera del equipo (HU-28).
   *
   * El enlace es el único destino que no se queda en casa, así que se dice a
   * qué servidor va y se espera un sí. Los demás copian, guardan o abren algo
   * aquí mismo y no necesitan preguntar nada.
   *
   * Devuelve `false` si el usuario se echa atrás, o si entre que se dibujó el
   * botón y se pulsó alguien quito el servicio de los ajustes.
   */
  async function allowedToLeave(destination: ShareDestination) {
    if (destination.id !== 'link') return true

    const host = await uploadTarget()
    if (host === null) {
      onerror(
        toAppError('No hay ningún servicio de subida configurado. Se pone en Ajustes.'),
      )
      return false
    }

    return confirm(
      `La captura se va a subir a ${host} y saldrá de este equipo. Al terminar, el enlace queda copiado.`,
      { title: 'Subir la captura', kind: 'warning', okLabel: 'Subir' },
    )
  }

  async function share(destination: ShareDestination) {
    if (!(await allowedToLeave(destination))) return

    sending = destination.id
    sent = null
    try {
      let folder: string | null = null
      if (destination.needsFolder) {
        const chosen = await open({ directory: true, title: 'Guardar una copia en…' })
        // Cancelar el diálogo no es un error: el usuario cambió de idea.
        if (typeof chosen !== 'string') return
        folder = chosen
      }

      sent = await sendTo(destination.id, outcome.previewPath, folder)
    } catch (error) {
      onerror(toAppError(error))
    } finally {
      sending = null
    }
  }

</script>

<figure class="preview">
  <div class="frame">
    <img {src} alt="Captura de {outcome.source} a las {takenAt}" />
  </div>

  <figcaption>
    <dl>
      <div>
        <dt>Origen</dt>
        <dd class="con-icono"><Origen origen={outcome.source} tamanyo={16} /> {outcome.source}</dd>
      </div>
      <div>
        <dt>Tamaño</dt>
        <dd class="data">{outcome.width} × {outcome.height} px</dd>
      </div>
      <div>
        <dt>Hora</dt>
        <dd class="data">{takenAt}</dd>
      </div>
      {#if outcome.savedBytes !== null}
        <div>
          <dt>Archivo</dt>
          <dd class="data">{formatBytes(outcome.savedBytes)}</dd>
        </div>
      {/if}
      {#if outcome.copiedToClipboard}
        <div>
          <dt>Portapapeles</dt>
          <dd>Copiada</dd>
        </div>
      {/if}
    </dl>

    <div class="acciones">
      <button
        type="button"
        class="btn btn-compacto"
        disabled={copiando}
        title="Copiar la captura tal como se tomó, sin lo dibujado"
        onclick={() => void copiarOriginal()}
      >
        <Icono nombre="copiar" />
        {copiando ? 'Copiando…' : 'Copiar original'}
      </button>
      {#if outcome.edited !== null}
        <button
          type="button"
          class="btn btn-compacto"
          disabled={copiando}
          title="Copiar la imagen con la edición guardada"
          onclick={() => void copiarEditado()}
        >
          <Icono nombre="copiar" />
          Copiar editado
        </button>
      {/if}
      {#if outcome.savedPath}
        <button
          type="button"
          class="btn btn-compacto"
          onclick={() => reveal(outcome.savedPath!)}
        >
          <Icono nombre="carpeta" />
          Ver en la carpeta
        </button>
      {/if}
    </div>
    {#if copiado !== null}
      <p class="sent" role="status">{copiado}</p>
    {/if}
    {#if outcome.savedPath}
      <p class="ruta data selectable" title={outcome.savedPath}>{outcome.savedPath}</p>
    {:else}
      <p class="unsaved">Sin guardar: el guardado automático está desactivado.</p>
    {/if}

    <div class="share">
      <span class="share-label">Enviar a</span>
      {#each destinations as destination (destination.id)}
        {@const icono = iconoDeDestino(destination.id)}
        <button
          type="button"
          class="btn btn-compacto"
          disabled={sending !== null}
          title={destination.hint}
          onclick={() => share(destination)}
        >
          {#if icono !== null && 'fluent' in icono}
            <Icono nombre={icono.fluent} />
          {:else if icono !== null}
            <Nerd nombre={icono.nerd} />
          {/if}
          {sending === destination.id ? 'Enviando…' : destination.label}
        </button>
      {/each}
    </div>

    {#if sent}
      <p class="sent" role="status">{sent}</p>
    {/if}

    {#if outcome.warning}
      <!-- La captura salió bien; solo falló parte de la entrega. Se avisa sin la
           gravedad de un error, porque la imagen no se ha perdido. -->
      <p class="warning" role="status">{outcome.warning}</p>
    {/if}
  </figcaption>

</figure>

<style>
  .preview {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-height: 0;
    margin: 0;
  }

  .frame {
    position: relative;
    display: flex;
    /* El marco se ajusta a la imagen, no al hueco que sobre.
       Llevaba `flex: 1`, y eso solo funciona si algún antepasado tiene altura
       definida; ninguno la tiene. El resultado era un marco de 26 px de alto con
       la imagen de 374 px saliéndose por arriba y por abajo: un rectángulo fijo
       que no tenía nada que ver con lo que enmarcaba.
       Ajustándose al contenido, el marco mide siempre lo que la imagen más su
       margen, sea cual sea el tamaño de la captura. */
    flex: none;
    align-items: center;
    justify-content: center;
    align-self: center;
    max-width: 100%;
    padding: var(--space-3);
    background:
      /* Damero tenue: deja ver la transparencia de las zonas del escritorio
         virtual que ningún monitor cubre. */
      repeating-conic-gradient(var(--surface-1) 0% 25%, var(--surface-2) 0% 50%) 0 0 / 16px 16px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
  }

  .frame::before,
  .frame::after {
    content: '';
    position: absolute;
    width: 18px;
    height: 18px;
    border: 2px solid var(--snat-red);
    pointer-events: none;
  }

  .frame::before {
    top: 8px;
    left: 8px;
    border-right: none;
    border-bottom: none;
  }

  .frame::after {
    right: 8px;
    bottom: 8px;
    border-left: none;
    border-top: none;
  }

  img {
    display: block;
    max-width: 100%;
    /* En unidades de la ventana y no en porcentaje.
       Con `max-height: 100%` la altura se resuelve contra el marco, que a su vez
       la saca del contenido: una referencia circular que el navegador resuelve
       con cero. La imagen cargaba —2554 px de ancho, medido— y se dibujaba a
       cero de alto, o sea que la sección de la última captura salía vacía. */
    max-height: 52vh;
    object-fit: contain;
    /* Los píxeles de una captura son datos, no fotografía: escalar suave es
       correcto al reducir, que es lo único que hace la vista previa. Se dice
       en vez de darlo por supuesto porque `image-rendering` se hereda, y el
       `pixelated` que sí quiere el selector de región no debe llegar aquí. */
    image-rendering: auto;
    border-radius: 2px;
    box-shadow: 0 8px 24px rgb(0 0 0 / 45%);
  }

  figcaption {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: var(--space-3) var(--space-4);
    align-items: end;
  }

  /* El aviso ocupa toda la anchura bajo los datos y el botón. */
  .warning {
    grid-column: 1 / -1;
  }

  dl {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-6);
    margin: 0;
  }

  dt {
    color: var(--text-muted);
    font-size: var(--text-xs);
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }

  dd {
    margin: 0;
    color: var(--text-primary);
    font-size: var(--text-sm);
  }

  .acciones {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  /*
    Aquí vivía `.reveal`, que era `.btn` otra vez: mismo fondo transparente,
    mismo borde, mismo hover en rojo. Un control se define una vez
    —`controles.css`—, y mantenerlo a mano aquí es cómo estos botones acabaron
    siendo los únicos de la aplicación sin icono.
  */

  .share {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  .share-label {
    color: var(--text-muted);
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.08em;
  }

  .sent {
    margin: 0;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .ruta {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unsaved {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .warning {
    margin: 0;
    padding: var(--space-2) var(--space-3);
    background: var(--surface-1);
    border-left: 2px solid var(--snat-red);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

</style>
