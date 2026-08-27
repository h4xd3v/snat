# ADR 0016 — La biblioteca acepta imágenes que Snat no capturó, por tres puertas

- **Fecha:** 2026-08-27
- **Estado:** aceptado
- **Fase:** 3 (HU-25)

## Contexto

Reportado por el usuario: *«estoy agregando a la ruta donde Snat reconoce la
biblioteca de imágenes pero al no tener la nomenclatura estas no son cargadas y
no puedo activar la sección de anotar»*.

El diagnóstico es distinto de lo que parecía. **El nombre del archivo no tenía
nada que ver.** La biblioteca era un índice en SQLite cuya única escritura venía
del flujo de captura:

```
crates/snat-library/src/lib.rs:11   «La biblioteca tampoco vigila el disco»
src-tauri/src/flow.rs:229           library::index(...)   ← el único sitio
```

No había ningún `read_dir` en el crate ni en el puente de Tauri. Un archivo
copiado en la carpeta de salida era invisible **aunque se llamara exactamente
como los que genera Snat**: nadie miraba la carpeta.

Y de ahí venía lo de no poder anotar. El editor de una imagen ya guardada se
abre con `edit_capture(id)`, que pide un identificador de biblioteca, y la
galería es el único sitio desde donde se llama. Sin fila en el índice no hay
`id`, y sin `id` no hay «Anotar».

## Decisión

### Tres puertas, un solo pasillo

Se añaden las tres formas, porque cubren intenciones distintas:

| Puerta | Para qué |
|---|---|
| Botón «Importar imágenes…» | Traer imágenes de **cualquier** carpeta, explícitamente |
| Escaneo de la carpeta de capturas | El flujo que el usuario ya estaba usando: soltar archivos ahí |
| Arrastrar y soltar sobre la ventana | El gesto más directo, sin abrir diálogos |

Las tres terminan en `import::ingest`: decodificar, miniatura, ficha. Lo único
que cambia es **quién decide qué entra**, y esa diferencia sí importa:

- **Explícita** (botón y arrastre): entra lo que el usuario señaló, aunque ya
  estuviera dentro o lo hubiera retirado antes. Si lo pide, manda.
- **Escaneo**: entra lo que la biblioteca no conoce y el usuario no ha retirado.

### Se recuerda lo que el usuario retira

La galería tiene «Quitar del índice», que promete —en su propio texto— que *el
archivo se queda donde está*. Con un escaneo automático eso se convierte en una
trampa: la imagen sale del índice, sigue en la carpeta, y el siguiente escaneo la
devuelve. El usuario la quita, reaparece, y no hay forma de que se quede fuera.

De ahí la tabla `dismissed` (migración v2), que guarda las rutas retiradas. El
escaneo las respeta; una importación explícita levanta el veto, porque si alguien
la trae otra vez a propósito esa decisión es más reciente y más informada.

### La fecha sale del archivo, no del reloj

La galería ordena por fecha. Si todo lo importado llevara `Local::now()`, veinte
imágenes de años distintos entrarían apelotonadas en la cabecera y en un orden
que no significa nada. Se usa la fecha de modificación del archivo, que es lo más
cercano a la verdad que hay a mano.

### Un origen propio: `Imported`

Una imagen traída de fuera no viene de un monitor, ni de una ventana, ni de una
región. Colarla como `Region` o `Edited` haría que la galería dijera de dónde
salió una imagen que no salió de ahí. Se añade `CaptureSource::Imported`, que la
galería enseña como «Importada».

### La miniatura de una importación lleva la huella de su ruta

La de una captura sale del nombre del archivo, que ya trae marca de tiempo y por
eso es único. Una imagen importada no: dos `diagrama.png` de dos carpetas
distintas son perfectamente posibles, y con el nombre a secas la segunda pisaría
la miniatura de la primera y la galería enseñaría la imagen equivocada. El
sufijo sale de un FNV-1a de la ruta completa.

### El escaneo no baja por subcarpetas

La carpeta de salida es donde caen las capturas, no un árbol que administrar.
Recorrerla en profundidad convertiría el escaneo en una sorpresa el día que
alguien guarde ahí un proyecto entero.

## Alternativas descartadas

**Hacer que la galería sea una vista de la carpeta.** Es lo que el usuario
suponía que era. Pero la biblioteca guarda cosas que el disco no tiene
—etiquetas, favoritos, texto reconocido— y atarla a un recorrido de carpeta las
haría frágiles ante cualquier movimiento de archivos.

**Aceptar cualquier archivo en el escaneo.** Intentar decodificar todo lo que
haya en la carpeta convertiría un `library.sqlite` de 40 MB en trabajo tirado.
El escaneo filtra por extensión; la importación explícita no, porque ahí el
usuario ya dijo qué quiere y merece un motivo si falla.

## Dos correcciones que salieron de ejecutarlo, no de pensarlo

La primera versión se probó contra la carpeta real del usuario —385 archivos— y
falló en dos cosas que no se ven leyendo el código.

**La lista de extensiones prometía lo que no podía cumplir.** Incluía `gif`,
`tif` y `avif`, pero `image` está compilado con `default-features = false` y solo
`png`, `jpeg`, `bmp` y `webp`. El escaneo dio `Unsupported(Gif)` en cuanto tocó
la carpeta:

```
WARN snat::import: no se pudo importar la imagen
     err=Unsupported(Gif) path=...\Snat_2026-08-24_09-08-29.gif
```

Y ese GIF **lo había generado Snat**, convirtiendo una grabación (HU-11).
Excluirlo no es solo alinearse con el decodificador: una animación no es una
captura fija, y Snat nunca las había indexado.

**El escaneo iba a repetir sus quejas para siempre.** Un archivo que no se puede
decodificar nunca llega a indexarse, así que no queda «conocido» y el siguiente
escaneo vuelve a intentarlo. Con el aviso saliendo en cada apertura de la
galería, un solo archivo corrupto se convierte en ruido permanente que el usuario
no puede quitar.

Ahora el escaneo solo dice **lo que entró**; sus fallos van al registro. La
importación explícita sí los cuenta, porque ahí los archivos los eligió el
usuario y callarse sería peor.

## Consecuencias

**A favor.** Se pueden anotar imágenes que Snat no capturó, que era lo que
bloqueaba al usuario. El flujo que ya estaba intentando —copiar en la carpeta—
ahora funciona.

**En contra.** Abrir la galería recorre la carpeta de salida. Con muchas imágenes
nuevas de golpe, la primera apertura tarda más; las siguientes no, porque
`Library::knows` descarta lo ya indexado antes de decodificar nada.

**Un cambio de esquema.** La migración v1→v2 se probó con una biblioteca poblada
—capturas y etiquetas— porque es la que tiene el usuario y perder su índice al
actualizar sería mucho peor que el defecto que se está arreglando.
