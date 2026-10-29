# Vocabulario de iconos de Snat

**La lista de iconos no está aquí.** Está en
[`assets/icons/fluent/iconos.lista`](../../../../assets/icons/fluent/iconos.lista),
que es la que leen el descargador y el generador. Este archivo explica cómo se
eligieron y por qué, que es lo que un archivo generado no puede contar.

Duplicar la tabla aquí fue el primer intento y se descartó: dos sitios con los
mismos datos se desincronizan a la primera, y entonces la referencia miente.

```bash
python tools/revisa-iconos.py   # declarados, en uso, huérfanos
```

Eso responde «qué iconos hay» mejor que cualquier tabla escrita a mano: compara la
lista con lo que la interfaz pinta de verdad.

## Cómo se nombran

El nombre es el **vocabulario de Snat**, no el de Fluent. `capturar`, no `camera`.
Dos motivos: la interfaz habla de lo que hace, y cambiar de dibujo no obliga a
tocar los sitios donde se usa.

Cuando el papel y el nombre de Fluent no coinciden, manda el papel. Los iconos de
«Página completa…» y «Panorámica…» se llaman `pagina-completa` y `panoramica` por la
etiqueta del botón, aunque los componentes que los pintan —`ScrollingCapture.svelte`
y `Panorama.svelte`— tengan los nombres cruzados respecto a eso.

### Sufijos de tamaño

Sin sufijo es el tamaño propio del papel del icono: **20** junto a texto, **24** en
los botones de solo icono de la barra del editor. `-chico` es 16, para notas y filas
densas; `-grande` es 28, para los estados vacíos.

Cada tamaño es una **entrada propia**, no el mismo icono escalado, por lo que explica
«Tamaños» en SKILL.md. Cuando el mismo dibujo hace dos papeles a dos tamaños, cada
uno lleva el nombre de su papel: `pixelar` (grid 24, herramienta de la barra) y
`simplificar` (grid 20, botón con texto).

28 y no 32 en los estados vacíos porque `camera` no existe en 32, y todos los vacíos
tienen que llevar el mismo tamaño o se nota al cambiar de pestaña.

## Decisiones que conviene no repetir

**`regular` y `filled` son el par que da el estado.** La pestaña abierta, la
herramienta elegida, la grabación en curso y la estrella de favorita se marcan
rellenando el icono. Es necesario: la guía de marca reserva el rojo para lo
accionable, así que «esto está seleccionado» no puede decirse solo con color. Y en
una herramienta de captura un rojo fijo se confunde con el testigo de grabación del
sistema.

**Los glifos Unicode se fueron de la barra del editor.** Eran `⬉ ↗ ╱ ▭ ◯ ① ⌕ ✔ ▬ ◍ ▩ █`
y dependían de la fuente instalada: ninguno tenía el mismo grosor que los demás ni
la misma caja. Era lo que más «sin terminar» hacía ver la aplicación.

**Los sellos sí conservan su glifo** (`✔ ✘ ⚠ ★ ☠`). No son cromo: son el dibujo que
se estampa en la imagen, así que el botón tiene que enseñar exactamente lo que se va
a pintar.

## Descartados y por qué

| Candidato | Por qué no |
|---|---|
| `document_pdf` buscado en `Document Pdf` | No existe. El acrónimo va en MAYÚSCULAS: `Document PDF`. |
| `stamp` | No existe en el repo. Para el sello se usa `checkmark_starburst`. |
| `scroll_lock` | No existe. |
| `text_number_list_ltr` | Existe (carpeta `Text Number List LTR`), pero `number_symbol` lee mejor a 24 px para «numerar pasos». |
| `water`, `drop` | Para marca de agua leen como «líquido», no como «sello». |
| `cut` | Tijeras: sugiere recortar y pegar, no seleccionar una región. `crop` es lo correcto. |
| Variantes `color` | Traen su propia paleta y pelean con la marca. |
| Variantes `light` | Trazo demasiado fino sobre navy. |

También se quitaron veinte iconos que se habían declarado «porque harán falta» y que
ningún componente pintaba: el sprite va embebido en las tres ventanas, así que lo que
no se usa es peso muerto en todas. Si hace falta uno de esos, se vuelve a añadir en
una línea; `tools/revisa-iconos.py` es lo que impide que se acumulen otra vez.
