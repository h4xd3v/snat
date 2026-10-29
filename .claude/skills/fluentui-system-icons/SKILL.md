---
name: fluentui-system-icons
description: >
  Fluent UI System Icons (Microsoft, MIT) como fuente de iconografía de Snat: cómo
  encontrar el nombre real de un icono, cuándo usar `regular` y cuándo `filled`, qué
  tamaño nativo toca, cómo prepararlo para tematizar con `currentColor`, qué dice la
  licencia y cómo vendorizarlo. Úsalo al añadir, cambiar o elegir cualquier icono de
  la interfaz, al traer SVG nuevos a `assets/icons/fluent/`, o cuando un icono se vea
  borroso, del color equivocado o descuadrado respecto al texto.
license: MIT
metadata:
  upstream: https://github.com/microsoft/fluentui-system-icons
  upstream-license: MIT, (c) 2020 Microsoft Corporation
  origin: redactado para Snat
  version: "1.0.0"
  domain: ui
---

# Fluent UI System Icons

La familia de iconos de Microsoft para Windows. Es la elección correcta para Snat
porque Snat es una herramienta de Windows: sus iconos son los que el usuario ya ve
en el Explorador, en Recortes y en Ajustes, así que no hay que enseñarle un
vocabulario nuevo.

Para el lado de la generación —cómo estos SVG acaban en un sprite— ver el skill
`rust-svg-font-icons`. Este skill trata de **elegir y preparar** el icono.

## Dónde están los archivos

Upstream, un icono es una carpeta:

```
assets/<Nombre Humano>/
├── SVG/
│   ├── ic_fluent_<snake>_<tamaño>_<variante>.svg
│   └── …
├── PDF/
└── metadata.json
```

Ejemplo real y completo:

```
assets/Camera/SVG/ic_fluent_camera_20_regular.svg
https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/assets/Camera/SVG/ic_fluent_camera_20_regular.svg
```

En Snat **no se clona el repo**: pesa cientos de megas y la mayoría de sus iconos no
sirven aquí. Se copian solo los que se usan, a `assets/icons/fluent/`, con el nombre
upstream intacto. Que el nombre no se toque es lo que permite volver a descargarlo y
comparar cuando Microsoft lo redibuja.

## Encontrar el nombre real

El nombre de archivo es `snake_case`; la carpeta es el mismo nombre en «Title Case»
con espacios. `image_multiple` → `Image Multiple`.

**La excepción que rompe scripts:** los acrónimos van en MAYÚSCULAS en la carpeta,
pero en minúsculas en el archivo.

| Archivo | Carpeta |
|---|---|
| `ic_fluent_document_pdf_24_regular.svg` | `Document PDF` — no `Document Pdf` |
| `ic_fluent_text_number_list_ltr_20_regular.svg` | `Text Number List LTR` |

Si una descarga da 404, sospecha de esto antes de concluir que el icono no existe.
Comprobar un nombre cuesta una petición:

```bash
curl -sS -o /dev/null -w "%{http_code}\n" \
  "https://raw.githubusercontent.com/microsoft/fluentui-system-icons/main/assets/Camera/SVG/ic_fluent_camera_20_regular.svg"
```

Los catálogos navegables son `icons_regular.md` e `icons_filled.md` en la raíz del
repo. Los que ya usa Snat están en `assets/icons/fluent/iconos.lista`, y el por qué
de cada elección en [`references/catalogo.md`](references/catalogo.md).

```bash
python tools/revisa-iconos.py   # qué hay declarado, qué se pinta, qué sobra
```

## Variantes

| Variante | Cuándo |
|---|---|
| `regular` | Por defecto. Todo lo que no esté activo. |
| `filled` | Estado activo, seleccionado o en curso: la pestaña en la que estás, la herramienta elegida, la grabación corriendo. |
| `light` | No se usa en Snat: trazo demasiado fino para fondo navy. |
| `color` | No se usa en Snat: trae su propia paleta y pelea con la marca. |

La pareja `regular`/`filled` es la que da el estado sin recurrir al color. Importa en
Snat: el rojo está reservado para lo accionable (ver `assets/brand/guia-de-estilo.md`),
así que «esto está seleccionado» no puede decirse solo en rojo. Se dice rellenando el
icono.

No todos los iconos tienen las dos variantes en todos los tamaños. Compruébalo antes
de diseñar un estado sobre una variante que no existe.

## Tamaños

Los tamaños habituales son 12, 16, 20, 24, 28, 32 y 48, **y varían por icono**: no hay
garantía de que el tuyo exista en los siete. Mira su directorio `SVG/`.

Cada tamaño está redibujado, no escalado: el de 16 tiene menos detalle y trazo
proporcionalmente más grueso para aguantar la rejilla de píxeles. De ahí la única
regla de tamaño que importa:

> Usa el tamaño nativo que coincida con el tamaño de pintado. Nunca escales un 24 a
> 16 px.

Un 24 pintado a 16 da trazos de 1,33 px que el renderizador reparte entre dos
píxeles: el icono sale gris y sucio al lado de un texto nítido. Es la causa más
frecuente de que una interfaz con iconos buenos parezca barata.

En Snat: **20** para iconos junto a texto (navegación, botones, filas) y **24** para
iconos solos pulsables (barra del editor). 16 solo en elementos densos, como las
etiquetas de la galería.

## La trampa del `fill="#212121"`

Los SVG upstream traen el color incrustado:

```svg
<svg width="20" height="20" viewBox="0 0 20 20" fill="none" xmlns="…">
<path d="M10.0002 6.00003C…" fill="#212121"/>
</svg>
```

Ese `#212121` es el negro de Fluent: invisible sobre el navy de Snat. Y los
`width`/`height` fijan el tamaño e impiden dimensionar desde CSS.

Al vendorizar hay que sustituir **todas** las apariciones de `fill="#212121"` por
`fill="currentColor"`, quitar `width` y `height`, y conservar el `viewBox`. Con
`currentColor` el icono hereda el `color` del botón que lo contiene, así que hover,
disabled y foco funcionan solos, sin una regla por estado. Lo hace la herramienta de
generación; no edites los SVG a mano.

Ojo: algunos iconos traen más de un `fill`, u opacidades para el segundo plano. Un
`sed` que cambie solo la primera ocurrencia deja media figura en negro.

## Direccionalidad

`metadata.json` trae `directionType`: `mirror` (se puede espejar para RTL) o `unique`
(hay versiones RTL y LTR distintas), y `singleton` indica la dirección por defecto.
Snat es solo español, así que hoy da igual. Queda anotado para el día que se traduzca
al árabe o al hebreo: los iconos con flecha y los `*_ltr` son los que habría que
revisar.

## Accesibilidad

Un icono no es una etiqueta. En Snat los botones dicen lo que va a pasar («Capturar
pantalla completa», no «Aceptar»), y el icono acompaña a ese texto.

- Icono con texto al lado → el icono va `aria-hidden="true"`. Leerlo duplicaría.
- Icono solo (barra del editor) → el botón necesita `aria-label` **y** `title`. El
  `aria-label` es para el lector de pantalla; el `title` es para quien ve el icono y
  no lo reconoce.
- Nunca un icono como única diferencia entre dos acciones de la misma fila.

## Licencia

MIT, © 2020 Microsoft Corporation. Permite usarlos y redistribuirlos, incluso en un
binario comercial, con una condición: conservar el aviso de copyright.

En Snat eso se cumple con `assets/icons/fluent/LICENCIA-fluent.txt`, copia literal del
LICENSE upstream. No lo borres ni lo resumas, y menciona la procedencia en los
créditos de Ajustes. No hay obligación de publicar nada ni de cambiar la licencia de
Snat.

## Añadir un icono

1. Mira si ya está: `python tools/revisa-iconos.py`. Si no, búscalo en
   `icons_regular.md` upstream y verifica con `curl` (cuidado con los acrónimos).
2. Decide el tamaño por el sitio donde va: 20 con texto, 24 solo, 16 en denso.
3. Añade su línea a `assets/icons/fluent/iconos.lista`.
4. `bash tools/traer-iconos.sh` y luego el generador (ver `rust-svg-font-icons`).
5. Úsalo por su nombre corto en `<Icono>`. El tipo generado avisa si te equivocas.
6. Si la elección tiene algún porqué que no se deduzca, apúntalo en
   `references/catalogo.md`. La lista ya dice *qué* hay; ese archivo dice *por qué*.

## Trampas

- **404 por el acrónimo.** `Document Pdf` no existe; es `Document PDF`.
- **Escalar.** Un 24 a 16 px se ve mal. Baja el tamaño nativo.
- **`#212121` a medias.** Sustituye todas las ocurrencias, no la primera.
- **Pedir una variante que no existe.** No todo icono tiene `filled` en todo tamaño.
- **Mezclar familias.** Un icono de otra librería al lado de Fluent canta: distinto
  grosor de trazo y distinto radio. Si falta uno, se dibuja al estilo Fluent (trazo
  de 1,5 px en rejilla de 20, terminaciones redondeadas) o se elige otro concepto.
- **Clonar el repo entero.** Son cientos de megas. Solo los que se usan.
