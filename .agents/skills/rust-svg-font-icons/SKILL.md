---
name: rust-svg-font-icons
description: >
  Cómo un montón de SVG sueltos se convierten en iconografía usable dentro de una app
  Tauri: generación de sprites SVG con una herramienta Rust, normalización a
  `currentColor`, tipado de los nombres, y por qué el sprite va embebido en el
  documento y no como archivo externo ni como fuente de iconos. Úsalo al tocar
  `tools/fluent-gen`, al regenerar el sprite, al añadir un icono, o cuando un icono
  salga negro, invisible, descuadrado, o no herede el color del botón.
license: MIT
metadata:
  origin: redactado para Snat
  version: "1.0.0"
  domain: build-tooling
  compatibility: Rust 2024, Tauri 2, Svelte 5
---

# Iconos SVG en Rust: del archivo al sprite

Este skill cubre la **tubería**. Para elegir el icono y su variante, ver el skill
`fluentui-system-icons`.

## La decisión: sprite embebido

Hay tres formas de meter iconos en una app web empaquetada. Snat usa la primera:

| Forma | A favor | En contra |
|---|---|---|
| **Sprite SVG embebido** | Un solo bloque de markup, cero peticiones, cero runtime, `currentColor` funciona, nombres tipados | Hay que ejecutar un generador al añadir un icono |
| Un componente por icono | Sin paso de generación | El mismo SVG se repite en el bundle cada vez que se usa; decenas de archivos |
| Fuente de iconos (WOFF2) | Markup mínimo | Peor accesibilidad, no permite bicolor, un FOUT antes de cargar, y el glifo se ve como caracteres raros si la fuente falla |

El nombre de este skill dice «font-icons» porque es el término con el que se busca el
problema. La conclusión, sin embargo, es que **en Snat no se usa una fuente**: es la
opción con peor accesibilidad de las tres y la única que puede fallar en pantalla de
forma visible para el usuario.

## Por qué embebido y no un archivo externo

Esto es lo que más tiempo hace perder, así que va primero.

```html
<!-- NO: el icono se pinta, pero sale negro -->
<svg><use href="/sprite.svg#i-camera" /></svg>

<!-- SÍ: el sprite está en el mismo documento -->
<svg><use href="#i-camera" /></svg>
```

`<use>` apuntando a un **archivo externo** sí renderiza en WebView2, pero el SVG
referenciado es *otro documento*: el CSS de la página no lo alcanza, así que
`currentColor` se resuelve contra el documento externo —negro— y no contra el `color`
del botón. El icono sale negro sobre navy, es decir, invisible. Encima, en Tauri el
`csp` del `tauri.conf.json` puede bloquear la petición y entonces no se pinta nada.

La solución es que los `<symbol>` estén en el DOM de la página. Por eso el generador
emite un **componente Svelte** con los símbolos dentro, que se monta una vez en la
raíz de cada ventana, y las referencias son del mismo documento (`#i-camera`).

## Por qué no usvg/resvg para esto

`tools/icon-gen` ya depende de `resvg`, así que la tentación es reusarlo. No sirve
aquí: `usvg` produce un árbol **listo para rasterizar**, y en ese paso resuelve los
colores a valores concretos. Un `currentColor` se convierte en negro. Es lo correcto
para rasterizar (que es lo que hace `icon-gen` con los PNG de la marca) y lo contrario
de lo que necesita un sprite, cuyo único propósito es dejar el color sin resolver.

`tools/fluent-gen` por eso **no tiene dependencias**. Puede permitírselo porque la
entrada es uniforme (ver más abajo), y el beneficio es real: compila al instante y no
añade nada a los `Cargo.lock`.

## Arquitectura

```
assets/icons/fluent/
├── iconos.lista              # fuente de verdad: nombre, fluent, tamaño, variantes
├── ic_fluent_*.svg           # vendorizados, nombre upstream intacto
└── LICENCIA-fluent.txt       # el aviso MIT. No se borra.
        │
        │  bash tools/traer-iconos.sh      (descarga lo que falte)
        │  python tools/revisa-iconos.py   (declarados vs. pintados vs. huérfanos)
        ▼
tools/fluent-gen/              # Rust, fuera del workspace, sin dependencias
        │
        │  cargo run --manifest-path tools/fluent-gen/Cargo.toml
        ▼
ui/src/lib/icons/
├── SpriteGenerado.svelte     # los <symbol>. Generado: no se edita.
├── nombres.generated.ts      # el tipo NombreDeIcono. Generado: no se edita.
└── Icono.svelte              # el componente. Escrito a mano.
```

Dos detalles del componente generado que cuestan una tarde si no se saben:

- **Lleva un `<script lang="ts">` vacío.** Un componente de solo marcado es válido
  para Svelte, pero `svelte-check` no lo reconoce como módulo y el `import` falla con
  «Could not find a declaration file for module …». El bloque vacío lo arregla.
- **Va en PascalCase**, como los demás componentes del proyecto.

Las dos herramientas están **fuera del workspace** y se ejecutan a mano, con la salida
versionada. Es la misma decisión que `tools/icon-gen` y por el mismo motivo: ni la
compilación normal ni la CI deben necesitarlas ni tocar la red.

## Lo que hace el generador

Por cada línea de `iconos.lista` y cada variante, lee el SVG y emite un `<symbol>`:

```svg
<symbol id="i-capturar" viewBox="0 0 20 20">
  <path d="M10.0002 6.00003C…" fill="currentColor"/>
</symbol>
```

Las reglas, todas necesarias:

1. **`fill="#212121"` → `fill="currentColor"`**, en todas sus apariciones. Ese
   `#212121` es el negro de Fluent e invisible sobre navy.
2. **Quitar `width` y `height`** del `<svg>`. Si se quedan, fijan el tamaño y CSS no
   puede cambiarlo.
3. **Conservar el `viewBox`.** Es lo que hace que el símbolo escale. Sin él no se ve
   nada.
4. **`id` = `i-<nombre de Snat>`**, no el nombre de Fluent. La interfaz habla el
   vocabulario de Snat, y así cambiar de icono no toca los sitios donde se usa.
5. **Variante `filled` → `i-<nombre>-filled`.**
6. **Orden alfabético** en la salida. Un generador cuyo orden depende del sistema de
   archivos produce diffs enormes por nada.

## Validar la entrada en vez de confiarse

Todos los SVG de Fluent que usa Snat son idénticos en estructura: un
`<svg fill="none">` con **un solo** `<path fill="#212121">`, sin grupos, máscaras,
`id` ni opacidades. Se comprobó uno a uno sobre los vendorizados, y es lo que permite
al generador no tener dependencias:

```bash
cat assets/icons/fluent/*.svg | grep -oE "<[a-zA-Z]+" | sort | uniq -c
#   -> solo <svg y <path, uno de cada por archivo
```

Pero es una propiedad de *estos* archivos, no de SVG en general, y Microsoft puede
redibujar un icono mañana con una máscara dentro. Por eso el generador **falla con un
mensaje claro** si un archivo no tiene exactamente la forma esperada, en vez de
emitir un símbolo a medias que se vería mal sin que nadie entienda por qué.

Si un icono nuevo trae máscaras o varios trazos, hay dos salidas honestas: elegir otro
icono, o ampliar el generador a propósito. Lo que no se hace es relajar la validación
para que pase.

## Ejecutarlo

```powershell
bash tools/traer-iconos.sh                              # descarga lo que falte
cargo run --manifest-path tools/fluent-gen/Cargo.toml    # genera
python tools/revisa-iconos.py                            # declarados vs. pintados
npm run check                                            # svelte-check sobre los tipos
```

`revisa-iconos.py` es el que impide que la lista se llene de iconos que nadie pinta:
compara `iconos.lista` con lo que la interfaz usa de verdad y señala los tres
desajustes posibles —declarado y sin pintar, usado y sin declarar, y SVG huérfano en
disco—. Con `--limpia` borra los huérfanos. Hizo falta: en la primera pasada se
habían declarado veinte iconos «porque harán falta» y ninguno se pintaba.

En Windows, `cargo` necesita el entorno de Visual Studio para enlazar. Si falla con
que no encuentra `link.exe`:

```powershell
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && cargo run --manifest-path tools\fluent-gen\Cargo.toml'
```

El generador es idempotente: ejecutarlo dos veces sin cambiar la lista no cambia
ningún archivo. Si `git status` sale sucio tras la segunda vez, hay un bug de
determinismo (orden, separadores de línea, o formato de números).

## Usarlo en la interfaz

```svelte
<script lang="ts">
  import Icono from '$lib/icons/Icono.svelte'
</script>

<!-- Con texto: el icono se oculta al lector de pantalla -->
<button type="button">
  <Icono nombre="pantalla" />
  Capturar pantalla completa
</button>

<!-- Solo: el botón necesita etiqueta y title -->
<button type="button" aria-label="Deshacer" title="Deshacer">
  <Icono nombre="deshacer" tamanyo={24} />
</button>
```

El tipo `NombreDeIcono` es una unión de literales generada desde la lista, así que un
nombre mal escrito lo caza `npm run check` y no se descubre con un hueco en la
pantalla.

## Trampas

- **`<use>` a archivo externo.** Pinta, pero `currentColor` no hereda: icono negro.
  Y el CSP de Tauri puede bloquearlo del todo. Embebido siempre.
- **Reusar `resvg`.** Resuelve `currentColor` a negro. Sirve para rasterizar, no para
  sprites.
- **`id` duplicados.** Dos símbolos con el mismo `id` en un documento: gana el
  primero y el segundo se pinta mal. El `id` sale del nombre de Snat, que es único
  por construcción en la lista; el generador lo comprueba.
- **Montar el sprite más de una vez.** Duplica los `id`. Va una sola vez por ventana,
  en la raíz (`App.svelte`, `draw.ts`, `overlay.ts` tienen cada uno su raíz).
- **Editar los archivos `*.generated.*`.** Se pierde en la siguiente ejecución. El
  cambio va en `iconos.lista` o en el generador.
- **Escalar un símbolo.** El `viewBox` deja que el SVG escale sin pixelarse, pero el
  dibujo de 24 pintado a 16 px sigue viéndose sucio. Usa el tamaño nativo.
- **Dejar en la lista iconos que nadie pinta.** El sprite entero va en cada ventana;
  lo que no se usa es peso muerto. Al quitar un icono de la interfaz, quítalo de la
  lista.
