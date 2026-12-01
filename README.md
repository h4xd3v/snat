# Snat

Herramienta de captura y grabación de pantalla para Windows, escrita en Rust.

> **Estado: Fase 1 completada; Fase 2 en marcha.** Snat vive en la bandeja del
> sistema y ya reemplaza a la tecla Impr Pant: captura pantalla completa, monitor
> concreto, región y ventana, con temporizador, presets, atajos globales, puntero
> opcional, copia al portapapeles y guardado automático (HU-01, 02, 03, 06, 07 y
> 30). El editor de anotaciones ya dibuja flechas, líneas, rectángulos, elipses y
> texto, con deshacer y rehacer (HU-15). Y la biblioteca indexa cada captura que
> se guarda, con galería, búsqueda, etiquetas, favoritos y reconocimiento de
> texto (HU-23, HU-25, HU-26). Y ya graba la pantalla a MP4, con pausa y
> reanudación (HU-08), y captura páginas enteras recorriéndolas sola (HU-04) o
> mientras desplazas tú (HU-05). Exporta
> a PNG, JPEG, BMP, WebP y PDF de varias páginas (HU-29), y sabe tapar lo que no
> debe salir (HU-17), recortar la captura (HU-18) y numerar pasos (HU-16). Todo
> lo demás está en [`plan_snat.md`](plan_snat.md), y el avance historia a
> historia en [`docs/seguimiento-hu.xlsx`](docs/seguimiento-hu.xlsx).

## Requisitos

- Windows 10 (1803 o posterior) o Windows 11, x64
- [Rust](https://rustup.rs) estable (el `rust-toolchain.toml` fija los componentes)
- Node.js 22 o posterior
- WebView2 Runtime — ya viene con Windows 11; el instalador lo descarga si falta

## Empezar

```powershell
npm install
npm run tauri dev
```

El primer arranque compila unas 300 dependencias y tarda varios minutos; los
siguientes son incrementales.

## Estructura

```
Snat/
├── crates/
│   ├── snat-core/      # Tipos, configuración, presets. Sin dependencias de Windows.
│   ├── snat-capture/   # Motor de captura sobre Windows Graphics Capture.
│   ├── snat-library/   # Índice SQLite: galería, búsqueda, etiquetas, favoritos.
│   ├── snat-ocr/       # Reconocimiento de texto sobre Windows.Media.Ocr.
│   ├── snat-record/    # Grabación de pantalla: fotogramas en vivo y FFmpeg.
│   └── snat-mcp/       # Servidor MCP: capturar y consultar desde un agente.
├── src-tauri/          # Aplicación Tauri 2: comandos, bandeja, estado.
├── ui/                 # Frontend Svelte 5 + TypeScript.
│   ├── src/tokens.css  # Valores de marca. Los importan las tres ventanas.
│   ├── src/controles.css # Botones, campos, pastillas y estados vacíos. Una sola vez.
│   ├── src/lib/icons/  # Sprite de iconos Fluent y el componente <Icono>.
│   ├── src/lib/editor/ # Editor de anotaciones: modelo puro + lienzo Konva.
│   └── src/lib/codigo/ # Imágenes de código: resaltado propio, temas y dibujo.
├── assets/brand/       # SVG de marca y guía de estilo. Fuente de la verdad del branding.
├── assets/icons/fluent/ # Iconos de Fluent vendorizados + iconos.lista, que los declara.
├── assets/fonts/nerd/   # Nerd Fonts Symbols + glifos.lista: logotipos de lenguajes y aplicaciones.
├── tools/icon-gen/     # Rasteriza los SVG de marca a PNG/ICO. Fuera del workspace.
├── tools/fluent-gen/   # Convierte los iconos de Fluent en el sprite de la interfaz.
├── tools/nerd-gen.py   # Recorta la fuente de Nerd a los glifos de la lista y escribe su tabla.
└── docs/adr/           # Decisiones de arquitectura y su porqué.
```

Todos los crates que describe el plan existen ya.

## Desarrollo

| Comando | Qué hace |
|---|---|
| `npm run tauri dev` | Arranca la app con recarga en caliente de la interfaz. |
| `npm run check` | Comprueba tipos de TypeScript y Svelte. |
| `npm test` | Pruebas del modelo del editor (Vitest). |
| `cargo test --workspace` | Tests de Rust. |
| `cargo test --workspace -- --ignored` | Además, los que necesitan un monitor real, OCR o grabar. |
| `cargo clippy --workspace --all-targets -- -D warnings` | Lo mismo que exige la CI. |
| `cargo fmt --all` | Formatea. |
| `npm run tauri build` | Genera el instalador NSIS en `target/release/bundle/`. |
| `node tools/pruebas-de-uso.mjs` | Conduce la aplicación como una persona. Pide Snat abierto con el puerto de depuración. |

La batería de uso **captura la pantalla** del equipo donde corre, del orden de
quince veces por pasada, y esas imágenes entran en la carpeta de capturas y en
la biblioteca del usuario. Al terminar se las lleva, con su archivo: todo lo que
entró en la biblioteca mientras corría se retira. Lo de antes no se toca.

Dicho de otro modo: mientras corre, no uses Snat para nada tuyo — lo que
captures en ese rato se irá con la limpieza.

Los iconos de la aplicación —los PNG e ICO del instalador y la bandeja— se
regeneran solo cuando cambia la marca:

```powershell
cargo run --release --manifest-path tools/icon-gen/Cargo.toml
```

Los iconos de la **interfaz** son otra cosa: vienen de
[Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons) (MIT),
se declaran en `assets/icons/fluent/iconos.lista` y se compilan a un sprite que la
interfaz usa como `<Icono nombre="…" />`. Al añadir uno:

```powershell
bash tools/traer-iconos.sh                               # descarga lo que falte
cargo run --manifest-path tools/fluent-gen/Cargo.toml    # genera el sprite y los tipos
python tools/revisa-iconos.py                            # avisa de lo que sobra o falta
```

Lo generado se versiona, así que ni la compilación normal ni la CI tocan la red. El
porqué de cada decisión está en los skills `fluentui-system-icons` y
`rust-svg-font-icons`.

## Convenciones

- **Sin `unwrap()` ni `expect()` fuera de tests.** Clippy lo comprueba; en tests
  está permitido vía `clippy.toml`.
- **Los errores llevan contexto.** `thiserror` en los crates de biblioteca, con
  la ruta o el identificador implicado dentro de la variante.
- **La lógica no vive en el frontend.** El WebView no toca la pantalla ni el
  disco: todo pasa por un `#[tauri::command]`.
- **Un control se define una vez.** Botones, campos, pastillas de filtro, opciones
  segmentadas y estados vacíos viven en `ui/src/controles.css`, y los componentes
  los usan por su clase (`btn`, `btn-primario`, `campo`, `chip`, `opcion`, `vacio`).
  Un componente que necesite algo distinto añade una clase propia encima; lo que no
  hace es declarar otro `button {}`. Antes seis lo hacían y cinco traían su propia
  copia del botón primario, con el resultado de que el mismo botón medía distinto
  según la pantalla. Las barras del editor y del lápiz son la excepción declarada:
  son más apretadas a propósito y lo dicen en un comentario.
- **Los valores de marca se importan, no se copian.** `ui/src/tokens.css` es el
  único sitio donde viven, y lo importan las tres ventanas. `draw.css` llegó a
  tener su propia copia derivada con `--action: #e63946`, que con texto hueso
  encima da 3.9:1 y no llega al 4.5:1 de AA.
- **Las imágenes no viajan por IPC.** Se escriben en `%TEMP%\snat` y al frontend
  le llega la ruta, que carga con el protocolo `asset:`. La única excepción es la
  exportación del editor, y el porqué está en
  [`docs/adr/0003`](docs/adr/0003-editor-de-anotaciones.md).
- **El modelo del editor no sabe de Konva.** Las anotaciones, el historial y la
  geometría son funciones puras en `ui/src/lib/editor/model.ts`, con sus pruebas;
  el componente solo las pinta.
- **Nada de colores fuera de la guía.** Los tokens están en `ui/src/app.css` y
  las razones en [`assets/brand/guia-de-estilo.md`](assets/brand/guia-de-estilo.md).

## Configuración

Se guarda en `%APPDATA%\snat\config.json` y se escribe de forma atómica. Un
archivo ausente significa primer arranque; uno corrupto se registra en el log y
se ignora sin sobrescribirlo, para que puedas recuperarlo.

## Biblioteca

Cada captura que llega a disco se indexa en `%APPDATA%\snat\library.sqlite`, con
su miniatura en `%APPDATA%\snat\miniaturas`. Las capturas que solo van al
portapapeles no se indexan: no dejan archivo al que apuntar.

El índice no vigila el disco. Si mueves o borras una captura desde el Explorador,
su ficha sigue ahí; «Quitar del índice» la retira sin tocar el archivo. Las
miniaturas son caché: borrarlas no rompe nada, solo deja huecos en la galería.

«Extraer texto» pasa la captura por el OCR de Windows y guarda el resultado en
su ficha, con lo que esa captura pasa a encontrarse buscando por lo que *ponía*
dentro. Depende de que el sistema tenga instalado algún idioma de
reconocimiento (Configuración › Hora e idioma › Idioma); si no lo tiene, el
botón no aparece.

## Acercarse para editar

En el editor, **Ctrl y la rueda** amplía la vista alrededor del puntero; la rueda
sola desplaza. Hay botones de acercar, alejar y volver a la imagen entera en la
barra, y los atajos Ctrl+más, Ctrl+menos y Ctrl+0. Es de la vista, no de la
imagen: el «Tamaño» de la barra cambia lo que se exporta, y esto solo cuánto se
ve. Lo exportado sale siempre a la resolución real.

## Lupa

La herramienta **Lupa** (tecla `Z`) es para los apartados que no se ven: un menú
de doce píxeles, un icono, un número en una tabla. Se encuadra la zona y aparece
al lado su copia al doble, con un marco que las une. La copia nace en el primer
lado donde quepa —derecha, izquierda, debajo o encima—, así que una zona al filo
de la imagen no la deja fuera.

Por dónde se coja decide qué se mueve: **arrastrar la copia mueve solo la
copia**, para llevársela a donde no estorbe; **arrastrar la zona de origen mueve
la lupa entera**. Pulsar sobre la zona de origen le da sus propios tiradores,
los ocho: se estira por donde sea y la copia la sigue con el mismo aumento. De
modo que la zona decide **qué** se amplía y la copia **cuánto** —estirar la copia
es ampliar más—, y lo ampliado nunca sale deformado. La casilla **Marco** de la
barra quita el borde, el recuadro de la zona y la línea, y deja solo la copia
ampliada flotando. Sale en la imagen exportada, que es la diferencia con acercar
la vista: esto es para quien vaya a mirar la captura, no para quien la está
anotando.

## Cajas de texto

Una nota de texto seleccionada tiene tiradores en las esquinas y en los lados.
Las esquinas cambian el cuerpo de la letra. **Los lados fijan el ancho de la
caja**, y desde entonces el texto se parte en líneas para caber. Una nota a la
que nunca se le tocó el ancho mide lo que dice, como siempre.

## Copiar original y copiar editado

Donde hay un «Copiar» hay dos. **Copiar original** copia la captura tal como se
tomó, sin nada de lo dibujado; **Copiar editado** copia la imagen con la edición
guardada. Están en el editor, en el detalle de la galería y bajo la última
captura, y las tres pantallas copian exactamente lo mismo porque lo resuelve la
biblioteca, no cada pantalla.

Las dos llevan la marca de agua compuesta igual que cualquier cosa que sale de
Snat, salvo en las capturas que ya la traen quemada dentro.

La versión editada solo se ofrece cuando existe. Se crea al pulsar **Guardar
edición** en el editor, que además del documento guarda la imagen ya aplanada en
`%APPDATA%\snat\editadas`; **Volver al original** la borra. Una edición guardada
con una versión anterior de Snat tiene documento pero no imagen: el botón sale
deshabilitado y dice cómo obtenerla —abrir y volver a guardar—. El porqué está en
[`docs/adr/0018`](docs/adr/0018-copiar-original-y-editado.md).

Y cerrar el editor —o guardar desde él— devuelve a la sección desde la que se
abrió: la galería con la misma captura abierta y la misma búsqueda, no la
pestaña de capturar.

## Imágenes de código

La pestaña **Código** fabrica una imagen a partir de texto: se pega el código, se
elige el lenguaje, el tema y el marco, y lo que se ve es exactamente el PNG que
se va a guardar. Es lo que hace falta para pegar un fragmento en una incidencia,
en una guía o en una presentación sin capturar la pantalla del editor y sin que
se vea el resto de la ventana.

Hay catorce lenguajes más «Texto sin resaltar»: TypeScript, JavaScript, Rust,
Python, SQL, JSON, YAML, Bash, PowerShell, HTML, CSS, Java, C# y Go. El marco
puede ser una **ventana de macOS** —con sus tres botones—, una **barra con
título** o ninguno; los temas son Noche, Día, Tinta y Papel, y los cuatro
cumplen 4,5:1 en todos sus colores de sintaxis, que es lo que hace que el código
se lea también proyectado o impreso. Si escribes la extensión en el título
(`main.rs`, `consulta.sql`) el lenguaje se elige solo, hasta que lo elijas a
mano.

### Imagen y texto, no solo imagen

Al guardar, la imagen entra en la biblioteca como una captura más —se etiqueta,
se busca, se anota, se comparte— y **además se guarda el código del que salió**.
Eso es lo que permite volver semanas después, pulsar **Editar código** en su
ficha, cambiar una línea y regenerar la imagen. De un PNG no se saca el texto de
vuelta: por eso el fragmento se guarda aparte, en el índice, igual que el
documento del editor (HU-15).

Regenerar **reescribe el mismo archivo**, y la ficha conserva sus etiquetas, su
espacio de trabajo y su favorito. Si cada regenerado escribiera un archivo nuevo, arreglar una
línea dejaría un PNG huérfano en la carpeta y una ficha más en la galería.

Las imágenes de código siempre son PNG, aunque la salida esté en JPEG: un bloque
de código es texto fino sobre fondo plano, el caso exacto en el que el JPEG
ensucia los bordes de las letras.

### El resaltado es propio

No hay dependencia de resaltado. Un solo analizador recorre el texto y todo lo
que cambia de un lenguaje a otro son datos: palabras reservadas, tipos,
comentarios, cadenas y unas pocas reglas propias —el atributo de Rust, el cmdlet
de PowerShell, la clave de un JSON—. Añadir un lenguaje es añadir una entrada en
`ui/src/lib/codigo/lenguajes.ts`.

No es una gramática y hay casos que saldrán aproximados; para una imagen de doce
líneas, reconocer comentarios, cadenas, números, palabras clave y llamadas es lo
que se nota. Las tres decisiones de esta pantalla —pestaña propia, analizador
propio y el texto en el índice y no dentro del PNG— están en
[`docs/adr/0019`](docs/adr/0019-imagenes-de-codigo.md).

## Usar Snat desde un agente (MCP)

`snat-mcp` es un servidor [MCP](https://modelcontextprotocol.io) sin ventana:
habla por la entrada y la salida estándar y le da a un agente seis
herramientas. Funciona con Snat cerrado —enlaza los mismos crates que la
aplicación, que no dependen de Tauri— y también con Snat abierto.

```powershell
cargo build --release -p snat-mcp
# queda en target\release\snat-mcp.exe
```

En la configuración del cliente MCP, como servidor de tipo stdio:

```json
{
  "mcpServers": {
    "snat": { "command": "C:\\Users\\dev\\Documents\\Snat\\Snat\\target\\release\\snat-mcp.exe" }
  }
}
```

| Herramienta | Qué hace |
|---|---|
| `listar_monitores` | Los monitores, con su identificador y su tamaño. |
| `listar_ventanas` | Las ventanas visibles, de delante hacia atrás, con aplicación y título. |
| `capturar` | Pantalla, escritorio entero, un monitor, una ventana o una región por coordenadas. Devuelve la ruta; con `devolver_imagen` también la imagen, reducida, dentro de la respuesta. |
| `listar_espacios` | Los espacios de trabajo, con cuántas capturas tiene cada uno y cuál está activo. |
| `buscar_capturas` | Busca en la biblioteca por texto —incluido lo reconocido por OCR—, etiqueta, espacio de trabajo, rango de fechas o favoritas. |
| `extraer_texto` | Lee el texto de una captura de la biblioteca o de cualquier imagen del disco. |

**Ninguna escribe en la biblioteca**, y no es una promesa: el índice se abre en
una conexión que SQLite rechaza para cualquier escritura. Capturar sí deja el
archivo en tu carpeta de capturas, con tu plantilla de nombre y tu formato, pero
no lo anota en el índice; lo recogerá el escaneo de carpeta.

Lo que **no** puede hacer un agente por aquí: elegir una región o una ventana
arrastrando —eso es el overlay, y aquí no hay ventana— ni dibujar anotaciones o
imágenes de código, que las dibuja el lienzo del WebView. El porqué de cada
decisión está en [`docs/adr/0020`](docs/adr/0020-servidor-mcp.md).

### Lo que conviene saber antes de enchufarlo

Esto le da a un agente la capacidad de **ver tu pantalla**: lo que tengas
delante en ese momento acaba en el modelo que lo pidió, y la herramienta no
distingue lo sensible de lo que no. Por eso cada captura queda anotada en el
registro —que sale por `stderr` y tu cliente enseña— y la imagen solo viaja
dentro de la respuesta si se pide; por defecto solo va la ruta. Con `SNAT_LOG`
se sube el detalle del registro.

## Versiones

La versión se enseña en la cabecera de la ventana y va en el nombre del
instalador. Vive en `Cargo.toml` y tiene que coincidir en tres archivos más;
`node tools/version.mjs X.Y.Z` los cambia todos. Cada versión publicada tiene su
entrada en [`CHANGELOG.md`](CHANGELOG.md), que también explica cómo se numera.

## Seguimiento del avance

`docs/seguimiento-hu.xlsx` lleva el estado de las 38 historias: descripción,
criterios de aceptación, estado, si tiene pruebas, fechas y commit.

**Se genera, no se edita a mano.** El origen es `tools/seguimiento.py`; para
añadir o cambiar una historia se toca su fila allí y se ejecuta:

```powershell
python tools/seguimiento.py
```

Un `.xlsx` es binario y en el repositorio no se puede leer un diff ni resolver
un conflicto. Con los datos en el script, el historial de git cuenta qué cambió
en cada historia.

## Grabación

«Grabar pantalla» escribe un MP4 con H.264 en la misma carpeta que las capturas.
Pausar **no congela la imagen: recorta**. El tramo pausado no llega al archivo,
así que reanudar continúa justo donde se dejó y el contador descuenta ese tiempo.

La codificación la hace FFmpeg como proceso acompañante. No se versiona en el
repositorio: si el sistema ya tiene uno en el `PATH` se usa ese, y si no, la
primera grabación descarga una copia (unos 80 MB) junto al ejecutable. Sin
conexión y sin FFmpeg no hay grabación, y la interfaz lo avisa antes de empezar.

**Hacer GIF** convierte la grabación en un GIF que se puede pegar en un chat. La
paleta se calcula del propio vídeo: el formato solo admite 256 colores, y con
una paleta genérica una captura de pantalla sale con bandas y el texto sucio.
Por defecto baja la cadencia y la anchura, porque un GIF pesa más que el MP4 del
que sale.

El porqué de todo esto está en
[`docs/adr/0004`](docs/adr/0004-grabacion-de-pantalla.md).

## Página completa

«Página completa…» recorre una ventana mandándole la rueda del ratón y une los
fotogramas en una sola imagen. Detecta sola qué parte de la ventana se desplaza,
así que el resultado es el contenido y no cincuenta copias de la barra de
herramientas.

Funciona con el Explorador y con las aplicaciones de desplazamiento clásico.
**No funciona con los navegadores basados en Chromium**, que componen todo en
una sola ventana y no atienden la rueda sintética; ahí se obtiene solo lo
visible. Para esos casos está «Panorámica…».

Los detalles y los tres afinados que hicieron falta están en
[`docs/adr/0005`](docs/adr/0005-captura-con-desplazamiento.md).

## Panorámica

«Panorámica…» es la misma idea al revés: **desplazas tú** y Snat va tomando
fotogramas y uniéndolos con el mismo motor. Al no depender de que la aplicación
atienda ningún mensaje, funciona en cualquier sitio donde puedas desplazar,
Chromium incluido.

Se elige la ventana, se pulsa «Empezar» y se desplaza al ritmo de siempre. Snat
pide un fotograma cada medio segundo y descarta solo los que no aportan nada, así
que no hay que acertar con el momento. Si un tirón se pasa de largo, «Quitar el
último» deshace ese fotograma sin perder el resto. «Terminar» cose y devuelve la
página entera.

Si nunca llega a detectarse desplazamiento, devuelve la ventana tal cual: es más
honesto que inventarse un recorte.

## Guías paso a paso

La herramienta **Paso** (tecla `S`) pone una marca numerada de un clic. Cada
nueva toma el número siguiente.

El número **no se guarda**: se deduce de la posición de la marca entre las
demás. Por eso borrar el paso 2 de cinco renumera los siguientes sin que nadie
tenga que acordarse, y deshacer devuelve la numeración anterior. Guardarlo
habría bastado un olvido para acabar con dos pasos «3».

## Sellos

La herramienta **Sello** (tecla `M`) pone un icono de un clic: **visto**, **aspa**,
**aviso**, **estrella** o **peligro** (una calavera). Es lo que en una captura se
dibujaría a mano cada vez y nunca sale igual dos veces.

Se dibujan con trazos y no con imágenes, así que valen a cualquier tamaño sin
pixelarse y toman el color que tengas elegido en la barra. A diferencia de una
marca de paso, **no llevan número**: no forman parte de una secuencia, así que ni
se autoincrementan ni renumeran nada al borrarlos.

## Recortar

**Recortar…** en el editor, o la tecla `C`. Arrastras la zona que quieres
conservar —el velo cubre lo que se va, no lo que se queda— y confirmas.

El recorte forma parte del documento, no es una operación aparte, así que
**`Ctrl+Z` lo deshace** como cualquier trazo y las anotaciones se desplazan con
la imagen: una flecha que señalaba algo lo sigue señalando. Nada se descarta por
quedar fuera del recorte; si lo deshaces, encuentras tu trabajo donde lo dejaste.

Redimensionar, rotar y el lienzo extendido que también describe HU-18 siguen
pendientes.

## Tapar lo que no debe salir

El editor trae tres herramientas para ocultar: **difuminar**, **pixelar** y
**tapar**. No son la misma cosa con distinto aspecto, y la diferencia importa:

- **Tapar** sustituye la zona por un bloque de color. Es la **única que
  garantiza** que lo de debajo no se puede recuperar, porque esos píxeles dejan
  de existir en la imagen exportada.
- **Difuminar** y **pixelar** transforman los píxeles en vez de sustituirlos.
  Con intensidad baja, y sobre todo con pixelado sobre texto corto —un PIN, un
  nombre—, hay ataques publicados que recuperan el original probando candidatos
  hasta dar con el que produce el mismo resultado.

Por eso son tipos distintos y no una opción, y por eso la barra lo advierte
mientras están activas en vez de dejarlo a la intuición.

Ninguna de las tres toca el archivo original: protegen la copia que exportas.

## Girar, redimensionar y ampliar el lienzo

Junto a **Recortar…** hay tres mandos más que cambian la imagen misma:

- **Girar** la da un cuarto de vuelta a la derecha. Solo cuartos: girar un ángulo
  cualquiera obliga a remuestrear y ensucia el texto de una captura.
- **Tamaño** la reduce o la amplía, para bajar el peso de una captura enorme sin
  salir a otro programa.
- **Lienzo** hace sitio alrededor para poner una flecha o una nota sin taparla.

Las anotaciones van con la imagen en los tres casos: una flecha que señalaba algo
sigue señalándolo después de girar. Y los tres se combinan y se deshacen como
todo lo demás.

## Simplificar

**Simplificar** sustituye el contenido de la captura por bloques de color: la
maqueta se reconoce de un vistazo, pero no queda un dato legible. Sirve para
ilustrar un flujo con una captura real sin publicar lo que ponía, y para que la
ilustración no envejezca cada vez que cambia un icono.

Los bloques entran como rectángulos normales, así que se pueden mover,
recolorear o borrar uno a uno; y como llegan en **un solo paso del historial**,
un deshacer devuelve la captura entera. Van al fondo de la pila: el esquema
sustituye a la imagen, no a las flechas y notas que ya hubiera encima.

El desplegable de al lado elige cuánto se conserva: **detalle fino** deja una
pieza por palabra, **detalle medio** una por renglón o control, y **solo bultos**
se queda con los paneles y las barras. Cambiar el nivel y volver a pulsar
rehace el esquema en vez de apilar otro encima.

Está pensado para interfaces, que son superficie lisa con cosas encima. Sobre
una fotografía no hay fondo que valga y el resultado es pobre. El algoritmo y
por qué el fondo se busca **dentro de cada ventana** y no una sola vez para toda
la pantalla están en
[`docs/adr/0006`](docs/adr/0006-simplificar.md).

## Quitar algo de la captura

**Quitar objeto…** (tecla `Q`) borra lo que estorba —un aviso que saltó, un
nombre, un icono— rellenando la zona con lo que la rodea. Se arrastra un
rectángulo sobre lo que sobra y se pulsa «Quitar»; el velo va **por dentro**,
porque aquí lo que hay que ver es lo que se va.

Sobre fondos lisos no queda costura, y sobre los degradados de las superficies
de Windows continúa el degradado en vez de estampar un tono plano. Sobre una
fotografía o un patrón queda un manchón suave: no inventa textura.

No toca el archivo original. Cada retoque deja una copia nueva, así que deshacer
devuelve la imagen anterior igual que deshace una flecha. El porqué está en
[`docs/adr/0007`](docs/adr/0007-quitar-objetos.md).

## Formatos de salida

Las capturas se guardan en PNG, JPEG, BMP o **WebP**. El WebP de Snat es
**sin pérdida**: mismas garantías que PNG —el texto no se ensucia— y menos
bytes. La variante con pérdida exigiría arrastrar libwebp en C y no compensa
para capturas de pantalla.

Desde la galería, el botón **PDF** junta en un solo documento todo lo que haya
en pantalla, una captura por página. Filtras por etiqueta y te llevas el
resultado como informe. El PDF se genera sin bibliotecas externas: son unas
pocas decenas de líneas, porque un PDF de imágenes es un subconjunto diminuto
del formato. Cada página mide lo que la captura a 96 ppp, y lo transparente se
compone sobre blanco, que es el color del papel.

Una grabación terminada se puede convertir en **GIF** —para pegar en un chat— o
en **WebM** con VP9 —para incrustar en una página, sin licencias de patente y sin
plugin en ningún navegador—. El WebM usa la calidad que ya elegiste para grabar:
si te importa que el texto se lea, ya lo dijiste una vez.

El WebM no es «el MP4 pero más pequeño»: medido sobre veinte segundos de
escritorio pesó 643 KB frente a 304 KB del MP4. Se ofrece por dónde se puede
reproducir, no por tamaño.

## Combinar capturas

En la galería, cada captura tiene una casilla. Marca dos o más y aparece
**Combinar (N)**: las junta en una sola imagen, en el orden en que las marcaste
—el número de al lado te lo recuerda—.

Las capturas casi nunca miden lo mismo, así que las más pequeñas se centran en su
sitio en vez de quedar pegadas a un borde: es lo que hace que un antes y un
después se lea como una comparación y no como dos capturas que cayeron ahí.

El resultado **es una captura más**: se entrega según tus ajustes, entra en la
biblioteca y se puede anotar. No es un archivo aparte que haya que ir a buscar.

## Plantillas

Con capturas marcadas en la galería, **Aplicar plantilla** las monta en un diseño
prehecho:

- **Guía de pasos** — de dos a doce, una debajo de otra y **numeradas**.
- **Comparación** — exactamente dos, lado a lado, para un antes y un después.
- **Ficha con título** — una sola, con una banda de título encima.

Cada plantilla dice cuántas capturas acepta y el botón se apaga si no le cuadran:
una comparación con tres no es una comparación. El resultado entra como una
captura más, así que se puede anotar y exportar.

Los números y el título se dibujan con la tipografía **del sistema**, no con una
empaquetada: Snat es una aplicación de Windows y Windows trae tipografías, así
que no hay que meter medio megabyte en el instalador ni preguntarse de quién es
la licencia.

## Vídeo desde varias capturas

Con capturas marcadas en la galería, **Vídeo (N)** las monta en un MP4 pasándolas
una a una, en el orden en que las marcaste. Al lado eliges **cuántos segundos
dura cada imagen**.

Las capturas casi nunca miden lo mismo, así que el vídeo toma el tamaño de la
más grande y cada imagen se encaja dentro **sin deformarse**: lo que sobra se
rellena de negro. Escalar sin respetar la proporción convertiría una captura en
una caricatura.

Cada imagen dura exactamente lo pedido: tres imágenes a dos segundos dan un vídeo
de 6,000 s. No graba narración —eso necesita micrófono, que es HU-10 y está sin
hacer—.

## Acabado y resaltador

La barra del editor tiene un grupo **Acabado** que se aplica a la imagen entera:
**borde**, **sombra**, **esquinas redondeadas** y **rasgado**, que recorta el
contorno como papel roto. Sirve para que una captura no aparezca pegada al fondo
de la página donde acabe.

No son anotaciones: no se colocan ni se seleccionan, y por eso viven en el
documento. A cambio se deshacen como cualquier otra cosa. El escenario crece solo
para dejarles sitio, así que el borde no sale cortado ni la sombra recortada.

El **resaltador** (tecla `H`) es lo contrario: una anotación más, que se arrastra
y se mueve como un rectángulo. Pinta multiplicando en vez de tapando, así que el
texto de debajo se sigue leyendo.

El porqué de las dos cosas —y un fallo que solo apareció midiendo el píxel
exportado— está en
[`docs/adr/0009`](docs/adr/0009-acabado-de-la-imagen.md).

## Dibujar sobre la pantalla

**Dibujar en pantalla** abre un lápiz para señalar cosas mientras grabas. Salen
dos ventanas: una transparente donde se dibuja y una barra pequeña con los
mandos.

La barra tiene un interruptor. **Apagado —que es como se abre— los clics
atraviesan la ventana del trazo** y el escritorio se usa con normalidad; lo
dibujado se sigue viendo. Encendido, el lápiz coge el ratón y dibujas. Se sale
con «Salir» o con Esc.

Los trazos **se desvanecen solos**: se quedan un segundo y medio y se van en dos.
Dibujar sobre la pantalla sirve para señalar algo *ahora*, y si el trazo se
quedara, a los diez segundos la pantalla sería una maraña tapando lo que se
explica.

En el vídeo sale todo tal cual: la grabación captura el monitor, y estas ventanas
están en el monitor. El porqué de que sean dos está en
[`docs/adr/0011`](docs/adr/0011-lapiz-de-pantalla.md).

## Recortar una grabación

Al terminar de grabar aparece una **línea de tiempo** con dos extremos. Mueves
«desde» y «hasta» y eliges qué hacer con el tramo: **quedarte con él** o
**quitarlo**, pegando lo que queda a los lados.

Ninguna de las dos recodifica: copian los flujos tal cual, así que el recorte
tarda lo que tarde el disco y **no pierde calidad**. El precio es que solo se
puede cortar en un fotograma clave, y por eso Snat graba con uno cada dos
segundos: con el valor de fábrica de x264 —uno cada ocho— un recorte dejaba de
parecer un recorte.

El archivo original no se toca: el resultado sale al lado con el sufijo
`_recorte` o `_cortado`.

Ojo a un detalle que sorprende: la duración que ves es la **del archivo**, y
puede ser menor que el tiempo que estuviste grabando. Si el codificador no sigue
el ritmo de la pantalla, los fotogramas que no llegan no se escriben. Es
incómodo de leer y es lo cierto. El porqué de todo esto está en
[`docs/adr/0010`](docs/adr/0010-recorte-de-video.md).

## Enviar a

Bajo la última captura hay una fila de destinos: **portapapeles**, **una carpeta
que elijas**, **abrir con** la aplicación asociada, **el Explorador** y
**correo**. Todos funcionan sin cuenta ni credenciales.

El correo abre un mensaje nuevo y deja la imagen en el portapapeles para que la
pegues, porque `mailto:` no puede adjuntar archivos; Snat lo dice en vez de
aparentar que la adjuntó. Y copiar a una carpeta nunca pisa un archivo que ya
estuviera: si el nombre está ocupado, añade ` (2)`.

Los destinos son una tabla en el backend y la interfaz se dibuja a partir de
ella, así que añadir uno no obliga a tocar nada más. El porqué está en
[`docs/adr/0008`](docs/adr/0008-destinos-de-envio.md).
