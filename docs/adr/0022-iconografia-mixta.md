# ADR 0022 — Iconografía mixta: Fluent para las acciones, Nerd Fonts para lo que Fluent no tiene

- **Fecha:** 2026-11-23
- **Estado:** aceptado
- **Fase:** transversal

## Contexto

Pedido por el usuario: «me gustaría una implementación de NerdFontsSymbolsOnly
dentro de las diversas funcionalidades como mejora de UI/UX», y al preguntarle
el alcance: «en la interfaz general, emplear de forma mixta los diversos iconos;
escoge el más idóneo para cada interfaz».

Snat tenía una decisión en contra. El skill `rust-svg-font-icons` descarta la
fuente de iconos frente al sprite SVG por tres motivos: peor accesibilidad, no
permite bicolor, y si la fuente falla el usuario ve caracteres raros. Esa
decisión sigue siendo correcta para lo que era: **la iconografía de las
acciones**. Capturar, copiar, borrar, cerrar: Fluent los dibuja bien, en el
trazo de la interfaz, y el sprite los sirve sin un solo riesgo.

Lo que Fluent no tiene, ni va a tener, son **logotipos**: el de Rust, el de
Chrome, el de PowerShell. Y Snat los necesita en tres sitios donde el texto solo
no basta:

1. **Las imágenes de código** (HU-39): el lenguaje del fragmento, y —más
   importante— el texto que el usuario pega, que si viene de una terminal trae
   glifos de Nerd Fonts (prompt, Powerline, iconos de `ls`) que sin la fuente
   salen como cuadrados. La imagen deja de ser lo que había en pantalla.
2. **El origen de una captura de ventana**: «Google Chrome», «Visual Studio
   Code». Un logotipo delante del nombre se reconoce antes de leerlo.
3. **Marcas y símbolos sueltos** que Fluent no cubre: correo, enlace, maletín.

Nerd Fonts Symbols Only trae diez mil de estos glifos, con licencia MIT para el
conjunto y licencias libres para cada familia (Devicons, Material, Codicons,
Font Awesome, Octicons…).

## Decisión

### Dos familias, una regla

- **Fluent** para las acciones y el mobiliario de la interfaz: lo que se pulsa,
  lo que navega, los estados vacíos. Sigue siendo el sprite SVG y el componente
  `<Icono>`.
- **Nerd Fonts** para lo que es un logotipo o un símbolo que Fluent no tiene:
  lenguajes, aplicaciones, marcas, destinos externos, y los glifos de terminal
  dentro de las imágenes de código. Componente `<Nerd>`.

Donde el icono depende del dato y no del diseño —el origen de una captura, que
puede ser «Región» o «Firefox»— decide `iconoDeOrigen`, y el componente
`<Origen>` pinta con la familia que toque.

Dos iconos para la misma idea no conviven: si Fluent tiene un dibujo bueno, va
Fluent. Nerd no sustituye nada que ya estuviera bien; añade lo que faltaba. La
excepción deliberada son dos sitios donde el glifo de Nerd dice mejor la idea:
el filtro de fechas (un calendario, no un temporizador) y los espacios de
trabajo (un maletín, no una carpeta).

### Las tres objeciones del skill, y qué se hace con cada una

- **Accesibilidad.** El `<span class="nerd">` lleva siempre `aria-hidden` y va
  junto a texto, igual que `<Icono>`. Ningún glifo es la única forma de entender
  nada.
- **Si la fuente falla, caracteres raros.** La fuente va **dentro del bundle**,
  no se descarga de ningún sitio, y `font-display: block` hace que mientras
  carga no se pinte nada en vez de un carácter de relleno. Carga en milisegundos
  porque es un recorte de unos pocos KB.
- **Sin bicolor.** No hace falta: logotipos monocromos en el color del texto,
  como el resto de la interfaz.

### Un recorte para la interfaz, la fuente entera para el código

La interfaz usa `nerd-ui.woff`, generado por `tools/nerd-gen.py` a partir de
`assets/fonts/nerd/glifos.lista`: la misma idea que `iconos.lista` y
`tools/fluent-gen` para Fluent. Una lista declarada, un generador, una tabla
tipada (`nerd.generated.ts`) y un nombre que no existe en la fuente detiene el
generador en vez de pintar un cuadrado.

Las imágenes de código necesitan la fuente entera, porque el texto lo pega el
usuario. Son 2,5 MB y se cargan **solo al entrar en esa pantalla**, una vez, con
la API `FontFace` (`nerd-mono.ts`). La variante Mono, porque el lienzo coloca el
texto por columnas y un glifo de dos celdas descolocaría lo que va detrás.

## Consecuencias

- El bundle crece 2,5 MB por la fuente completa del código, que no se carga
  hasta que hace falta. El recorte de la interfaz pesa unos KB.
- `assets/fonts/nerd/` queda en el repositorio con los dos TTF, su licencia y
  la lista de glifos. Añadir un glifo es añadir una línea y ejecutar el
  generador, que necesita `fontTools` (`pip install fonttools`).
- El skill `rust-svg-font-icons` sigue valiendo para Fluent; su tabla lleva ahora
  una nota que remite aquí.
- El overlay de selección de ventana no monta el sprite de Fluent, así que ahí
  el logotipo de la aplicación es lo único que se pinta: `nerdDeAplicacion`
  siempre devuelve algo, con un glifo genérico para lo que no reconoce.
