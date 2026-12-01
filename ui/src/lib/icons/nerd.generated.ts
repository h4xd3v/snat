/*
 * Generado por tools/nerd-gen.py. NO EDITAR: se sobrescribe en la siguiente
 * ejecución. Los cambios van en assets/fonts/nerd/glifos.lista.
 */

/** Los glifos de Nerd Fonts disponibles, en el vocabulario de Snat. */
export type NombreNerd =
  | 'lenguaje-texto'
  | 'lenguaje-ts'
  | 'lenguaje-js'
  | 'lenguaje-rust'
  | 'lenguaje-python'
  | 'lenguaje-sql'
  | 'lenguaje-json'
  | 'lenguaje-yaml'
  | 'lenguaje-bash'
  | 'lenguaje-powershell'
  | 'lenguaje-html'
  | 'lenguaje-css'
  | 'lenguaje-java'
  | 'lenguaje-csharp'
  | 'lenguaje-go'
  | 'app-chrome'
  | 'app-firefox'
  | 'app-edge'
  | 'app-opera'
  | 'app-vscode'
  | 'app-visualstudio'
  | 'app-intellij'
  | 'app-pycharm'
  | 'app-sublime'
  | 'app-neovim'
  | 'app-terminal'
  | 'app-powershell'
  | 'app-cmd'
  | 'app-explorador'
  | 'app-word'
  | 'app-excel'
  | 'app-powerpoint'
  | 'app-outlook'
  | 'app-onenote'
  | 'app-teams'
  | 'app-slack'
  | 'app-discord'
  | 'app-telegram'
  | 'app-whatsapp'
  | 'app-spotify'
  | 'app-steam'
  | 'app-obsidian'
  | 'app-notion'
  | 'app-figma'
  | 'app-photoshop'
  | 'app-gimp'
  | 'app-thunderbird'
  | 'app-vlc'
  | 'app-youtube'
  | 'app-gmail'
  | 'app-drive'
  | 'app-onedrive'
  | 'app-dropbox'
  | 'app-postman'
  | 'app-dbeaver'
  | 'app-calculadora'
  | 'app-windows'
  | 'app-generica'
  | 'origen-combinada'
  | 'origen-importada'
  | 'destino-correo'
  | 'destino-enlace'
  | 'destino-abrir'
  | 'espacio'
  | 'espacio-activo'
  | 'ajuste-captura'
  | 'ajuste-terminar'
  | 'ajuste-marca'
  | 'ajuste-grabar'
  | 'ajuste-enlace'
  | 'ajuste-guardar'
  | 'ajuste-atajos'
  | 'ajuste-arranque'
  | 'filtro-fecha'
  | 'visor-ajustar'
  | 'visor-real'
  | 'codigo-estilo'
  | 'sello-correcto'
  | 'sello-incorrecto'
  | 'sello-prohibido'
  | 'sello-info'
  | 'sello-duda'
  | 'sello-alerta'
  | 'sello-corazon'
  | 'sello-me-gusta'
  | 'sello-no-me-gusta'
  | 'sello-idea'
  | 'sello-bicho'
  | 'sello-cohete'
  | 'sello-fuego'
  | 'sello-bandera'
  | 'sello-candado'
  | 'sello-chincheta'
  | 'sello-flecha-arriba'
  | 'sello-flecha-abajo'
  | 'sello-flecha-izquierda'
  | 'sello-flecha-derecha'

/**
 * El carácter de cada glifo, listo para ponerlo en un `<span class="nerd">`.
 *
 * Son puntos de código de las áreas de uso privado: no significan nada fuera
 * de la fuente, y por eso el span va siempre con `aria-hidden`.
 */
export const GLIFO_NERD: Record<NombreNerd, string> = {
  'lenguaje-texto': '\u{f09ed}', // md-text_box_outline
  'lenguaje-ts': '\u{e628}', // seti-typescript
  'lenguaje-js': '\u{e60c}', // seti-javascript
  'lenguaje-rust': '\u{e7a8}', // dev-rust
  'lenguaje-python': '\u{e73c}', // dev-python
  'lenguaje-sql': '\u{e706}', // dev-database
  'lenguaje-json': '\u{eb0f}', // cod-json
  'lenguaje-yaml': '\u{e8eb}', // dev-yaml
  'lenguaje-bash': '\u{ebca}', // cod-terminal_bash
  'lenguaje-powershell': '\u{ebc7}', // cod-terminal_powershell
  'lenguaje-html': '\u{e736}', // dev-html5
  'lenguaje-css': '\u{e749}', // dev-css3
  'lenguaje-java': '\u{e738}', // dev-java
  'lenguaje-csharp': '\u{e7b2}', // dev-csharp
  'lenguaje-go': '\u{e724}', // dev-go
  'app-chrome': '\u{f02af}', // md-google_chrome
  'app-firefox': '\u{f0239}', // md-firefox
  'app-edge': '\u{f01e9}', // md-microsoft_edge
  'app-opera': '\u{f03ce}', // md-opera
  'app-vscode': '\u{f0a1e}', // md-microsoft_visual_studio_code
  'app-visualstudio': '\u{e70c}', // dev-visualstudio
  'app-intellij': '\u{e7b5}', // dev-intellij
  'app-pycharm': '\u{e877}', // dev-pycharm
  'app-sublime': '\u{e7aa}', // dev-sublime
  'app-neovim': '\u{e83a}', // dev-neovim
  'app-terminal': '\u{f018d}', // md-console
  'app-powershell': '\u{ebc7}', // cod-terminal_powershell
  'app-cmd': '\u{ebc4}', // cod-terminal_cmd
  'app-explorador': '\u{f0dcf}', // md-folder_open_outline
  'app-word': '\u{f1392}', // md-microsoft_word
  'app-excel': '\u{f138f}', // md-microsoft_excel
  'app-powerpoint': '\u{f1390}', // md-microsoft_powerpoint
  'app-outlook': '\u{f0d22}', // md-microsoft_outlook
  'app-onenote': '\u{f0747}', // md-microsoft_onenote
  'app-teams': '\u{f02bb}', // md-microsoft_teams
  'app-slack': '\u{f04b1}', // md-slack
  'app-discord': '\u{f066f}', // md-discord
  'app-telegram': '\u{f2c6}', // fa-telegram
  'app-whatsapp': '\u{f05a3}', // md-whatsapp
  'app-spotify': '\u{f04c7}', // md-spotify
  'app-steam': '\u{f04d3}', // md-steam
  'app-obsidian': '\u{e6bb}', // custom-obsidian
  'app-notion': '\u{e848}', // dev-notion
  'app-figma': '\u{e7da}', // dev-figma
  'app-photoshop': '\u{e7b8}', // dev-photoshop
  'app-gimp': '\u{f338}', // linux-gimp
  'app-thunderbird': '\u{f370}', // linux-thunderbird
  'app-vlc': '\u{f057c}', // md-vlc
  'app-youtube': '\u{f05c3}', // md-youtube
  'app-gmail': '\u{f02ab}', // md-gmail
  'app-drive': '\u{f02b6}', // md-google_drive
  'app-onedrive': '\u{f03ca}', // md-microsoft_onedrive
  'app-dropbox': '\u{f01e3}', // md-dropbox
  'app-postman': '\u{e86b}', // dev-postman
  'app-dbeaver': '\u{e7bf}', // dev-dbeaver
  'app-calculadora': '\u{f00ec}', // md-calculator
  'app-windows': '\u{f05b3}', // md-microsoft_windows
  'app-generica': '\u{f0614}', // md-application_outline
  'origen-combinada': '\u{f02ef}', // md-image_multiple_outline
  'origen-importada': '\u{f02fa}', // md-import
  'destino-correo': '\u{f01f0}', // md-email_outline
  'destino-enlace': '\u{f0339}', // md-link_variant
  'destino-abrir': '\u{f03cc}', // md-open_in_new
  'espacio': '\u{f0814}', // md-briefcase_outline
  'espacio-activo': '\u{f131e}', // md-briefcase_check_outline
  'ajuste-captura': '\u{f0d5d}', // md-camera_outline
  'ajuste-terminar': '\u{f0120}', // md-tray_arrow_down
  'ajuste-marca': '\u{f0612}', // md-watermark
  'ajuste-grabar': '\u{f0bdc}', // md-video_outline
  'ajuste-enlace': '\u{f0b7e}', // md-cloud_upload_outline
  'ajuste-guardar': '\u{f0256}', // md-folder_outline
  'ajuste-atajos': '\u{f097b}', // md-keyboard_outline
  'ajuste-arranque': '\u{f0425}', // md-power
  'filtro-fecha': '\u{f0b68}', // md-calendar_range_outline
  'visor-ajustar': '\u{f18f5}', // md-fit_to_screen_outline
  'visor-real': '\u{f06ed}', // md-magnify_plus_outline
  'codigo-estilo': '\u{f0e0c}', // md-palette_outline
  'sello-correcto': '\u{f05e0}', // md-check_circle
  'sello-incorrecto': '\u{f0159}', // md-close_circle
  'sello-prohibido': '\u{f073a}', // md-cancel
  'sello-info': '\u{f02fc}', // md-information
  'sello-duda': '\u{f02d7}', // md-help_circle
  'sello-alerta': '\u{f0028}', // md-alert_circle
  'sello-corazon': '\u{f02d1}', // md-heart
  'sello-me-gusta': '\u{f0513}', // md-thumb_up
  'sello-no-me-gusta': '\u{f0511}', // md-thumb_down
  'sello-idea': '\u{f06e8}', // md-lightbulb_on
  'sello-bicho': '\u{f00e4}', // md-bug
  'sello-cohete': '\u{f14de}', // md-rocket_launch
  'sello-fuego': '\u{f0238}', // md-fire
  'sello-bandera': '\u{f023b}', // md-flag
  'sello-candado': '\u{f033e}', // md-lock
  'sello-chincheta': '\u{f0403}', // md-pin
  'sello-flecha-arriba': '\u{f0737}', // md-arrow_up_bold
  'sello-flecha-abajo': '\u{f072e}', // md-arrow_down_bold
  'sello-flecha-izquierda': '\u{f0731}', // md-arrow_left_bold
  'sello-flecha-derecha': '\u{f0734}', // md-arrow_right_bold
}

/** Los nombres, para recorrerlos en pruebas y herramientas. */
export const NOMBRES_NERD: readonly NombreNerd[] = [
  'lenguaje-texto',
  'lenguaje-ts',
  'lenguaje-js',
  'lenguaje-rust',
  'lenguaje-python',
  'lenguaje-sql',
  'lenguaje-json',
  'lenguaje-yaml',
  'lenguaje-bash',
  'lenguaje-powershell',
  'lenguaje-html',
  'lenguaje-css',
  'lenguaje-java',
  'lenguaje-csharp',
  'lenguaje-go',
  'app-chrome',
  'app-firefox',
  'app-edge',
  'app-opera',
  'app-vscode',
  'app-visualstudio',
  'app-intellij',
  'app-pycharm',
  'app-sublime',
  'app-neovim',
  'app-terminal',
  'app-powershell',
  'app-cmd',
  'app-explorador',
  'app-word',
  'app-excel',
  'app-powerpoint',
  'app-outlook',
  'app-onenote',
  'app-teams',
  'app-slack',
  'app-discord',
  'app-telegram',
  'app-whatsapp',
  'app-spotify',
  'app-steam',
  'app-obsidian',
  'app-notion',
  'app-figma',
  'app-photoshop',
  'app-gimp',
  'app-thunderbird',
  'app-vlc',
  'app-youtube',
  'app-gmail',
  'app-drive',
  'app-onedrive',
  'app-dropbox',
  'app-postman',
  'app-dbeaver',
  'app-calculadora',
  'app-windows',
  'app-generica',
  'origen-combinada',
  'origen-importada',
  'destino-correo',
  'destino-enlace',
  'destino-abrir',
  'espacio',
  'espacio-activo',
  'ajuste-captura',
  'ajuste-terminar',
  'ajuste-marca',
  'ajuste-grabar',
  'ajuste-enlace',
  'ajuste-guardar',
  'ajuste-atajos',
  'ajuste-arranque',
  'filtro-fecha',
  'visor-ajustar',
  'visor-real',
  'codigo-estilo',
  'sello-correcto',
  'sello-incorrecto',
  'sello-prohibido',
  'sello-info',
  'sello-duda',
  'sello-alerta',
  'sello-corazon',
  'sello-me-gusta',
  'sello-no-me-gusta',
  'sello-idea',
  'sello-bicho',
  'sello-cohete',
  'sello-fuego',
  'sello-bandera',
  'sello-candado',
  'sello-chincheta',
  'sello-flecha-arriba',
  'sello-flecha-abajo',
  'sello-flecha-izquierda',
  'sello-flecha-derecha',
]
