/**
 * Qué icono le toca al origen de una captura.
 *
 * El origen es un texto —«Región», «Escritorio», el nombre de un monitor, el de
 * la aplicación de una ventana— y la galería lo enseñaba como texto a secas.
 * Con un icono delante se distingue de un vistazo qué es cada captura, y en
 * las de ventana **de qué aplicación**: eso es lo que Nerd Fonts aporta aquí,
 * logotipos que Fluent no tiene.
 *
 * La elección sigue la regla del ADR 0022: los tipos de captura que Fluent ya
 * dibuja van con Fluent, que es el trazo de la interfaz; las aplicaciones y lo
 * que Fluent no tiene van con Nerd.
 */
import type { NombreDeIcono } from './nombres.generated'
import type { NombreNerd } from './nerd.generated'

/** Un icono de una de las dos familias. */
export type IconoDeOrigen = { fluent: NombreDeIcono } | { nerd: NombreNerd }

/**
 * Aplicaciones reconocidas por su nombre, en minúsculas y sin acentos.
 *
 * Se compara por **contención**: el nombre que da Windows es el del proceso o
 * el de la ventana, y trae apellidos —«Google Chrome», «Visual Studio Code»,
 * «Windows PowerShell»—. El orden importa donde un nombre contiene a otro:
 * «visual studio code» antes que «visual studio», «powershell» antes que
 * «windows».
 */
const APLICACIONES: [patron: string, icono: NombreNerd][] = [
  ['visual studio code', 'app-vscode'],
  ['code', 'app-vscode'],
  ['visual studio', 'app-visualstudio'],
  ['devenv', 'app-visualstudio'],
  ['intellij', 'app-intellij'],
  ['pycharm', 'app-pycharm'],
  ['sublime', 'app-sublime'],
  ['neovim', 'app-neovim'],
  ['nvim', 'app-neovim'],
  ['chrome', 'app-chrome'],
  ['firefox', 'app-firefox'],
  ['edge', 'app-edge'],
  ['msedge', 'app-edge'],
  ['opera', 'app-opera'],
  ['powershell', 'app-powershell'],
  ['pwsh', 'app-powershell'],
  ['cmd', 'app-cmd'],
  ['simbolo del sistema', 'app-cmd'],
  ['terminal', 'app-terminal'],
  ['windowsterminal', 'app-terminal'],
  ['alacritty', 'app-terminal'],
  ['wezterm', 'app-terminal'],
  ['conhost', 'app-terminal'],
  ['explorador', 'app-explorador'],
  ['explorer', 'app-explorador'],
  ['winword', 'app-word'],
  ['word', 'app-word'],
  ['excel', 'app-excel'],
  ['powerpnt', 'app-powerpoint'],
  ['powerpoint', 'app-powerpoint'],
  ['outlook', 'app-outlook'],
  ['onenote', 'app-onenote'],
  ['teams', 'app-teams'],
  ['slack', 'app-slack'],
  ['discord', 'app-discord'],
  ['telegram', 'app-telegram'],
  ['whatsapp', 'app-whatsapp'],
  ['spotify', 'app-spotify'],
  ['steam', 'app-steam'],
  ['obsidian', 'app-obsidian'],
  ['notion', 'app-notion'],
  ['figma', 'app-figma'],
  ['photoshop', 'app-photoshop'],
  ['gimp', 'app-gimp'],
  ['thunderbird', 'app-thunderbird'],
  ['vlc', 'app-vlc'],
  ['youtube', 'app-youtube'],
  ['gmail', 'app-gmail'],
  ['google drive', 'app-drive'],
  ['onedrive', 'app-onedrive'],
  ['dropbox', 'app-dropbox'],
  ['postman', 'app-postman'],
  ['dbeaver', 'app-dbeaver'],
  ['calculadora', 'app-calculadora'],
  ['calculator', 'app-calculadora'],
]

/** Sin acentos ni mayúsculas, para comparar nombres que vienen de Windows. */
function normaliza(texto: string): string {
  return texto
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .trim()
}

/**
 * El glifo de una aplicación por su nombre; el genérico si no se reconoce.
 *
 * Siempre devuelve algo: una ventana es de una aplicación aunque no sepamos
 * cuál, y el glifo genérico lo dice. Lo usa el overlay de selección de
 * ventana, que no monta el sprite de Fluent y solo puede pintar glifos.
 */
export function nerdDeAplicacion(app: string): NombreNerd {
  const nombre = normaliza(app)
  if (nombre === '') return 'app-generica'
  const pareja = APLICACIONES.find(([patron]) => nombre.includes(patron))
  return pareja === undefined ? 'app-generica' : pareja[1]
}

/**
 * Los orígenes que no son una aplicación, con el icono que les toca.
 *
 * Son las etiquetas que escribe `CaptureSource::label` en el backend. Si allí
 * aparece una nueva y aquí no, cae a «aplicación genérica», que se ve raro
 * pero no rompe nada.
 */
const ORIGENES: Record<string, IconoDeOrigen> = {
  'Región': { fluent: 'region' },
  'Escritorio': { fluent: 'monitores' },
  'Página': { fluent: 'pagina-completa' },
  'Combinada': { nerd: 'origen-combinada' },
  'Importada': { nerd: 'origen-importada' },
  'Código': { fluent: 'codigo' },
  'Edición': { fluent: 'editar' },
}

/** `true` si el texto parece el nombre de un monitor y no de una aplicación. */
function pareceMonitor(origen: string): boolean {
  const nombre = normaliza(origen)
  return (
    nombre.startsWith('pantalla') ||
    nombre.startsWith('monitor') ||
    nombre.startsWith('display') ||
    nombre.startsWith('\\\\.\\')
  )
}

/** El icono del origen de una captura. */
export function iconoDeOrigen(origen: string): IconoDeOrigen {
  const fijo = ORIGENES[origen.trim()]
  if (fijo !== undefined) return fijo
  if (pareceMonitor(origen)) return { fluent: 'pantalla' }
  return { nerd: nerdDeAplicacion(origen) }
}
