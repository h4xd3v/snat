# Cambios de Snat

Una entrada por versión publicada, la más reciente arriba. La versión vive en
`Cargo.toml` (`[workspace.package]`), y tiene que coincidir en `package.json`,
`package-lock.json` y `src-tauri/tauri.conf.json`; `node tools/version.mjs X.Y.Z`
las cambia todas de una vez. La aplicación enseña la suya en la cabecera.

Cómo se numera: la versión es `MAYOR.MENOR.PARCHE`. Una historia de usuario nueva
sube la menor; una corrección sola sube el parche; la mayor queda para cuando
Snat deje de ser una vista previa. El instalador lleva la versión en el nombre,
así que dos instaladores distintos no pueden llamarse igual.

## 0.4.2 — 2026-10-26

**La aplicación no cambia respecto a la 0.4.1.** Se publica para que el número
distinga el build posterior a la revisión de abajo, y porque el instalador se
prueba en otro equipo.

**Revisado: «mostrar más» no carga más imágenes y se han perdido las
ediciones».** Ninguna de las dos cosas estaba rota. Medido con la aplicación
instalada y la biblioteca real: la galería carga 60 → 120 → 153 y el botón
desaparece al llegar al final porque no queda nada detrás; las ediciones estaban
en el índice, sus imágenes aplanadas en disco, y el editor dibujó las veinte
anotaciones de la captura que se usó para comprobarlo.

Lo que sí había era una biblioteca llena de ruido: **138 de las 153 capturas las
había hecho la batería de pruebas**, que toma la pantalla del equipo donde corre
y hasta ahora dejaba todo puesto. Eran fotos del propio escritorio del usuario,
mezcladas por fecha con las suyas, así que sus quince imágenes quedaban
enterradas y lo que abría para ver sus anotaciones era, casi siempre, una de las
de prueba —que no tiene ninguna—. Se retiraron las 138 con su archivo, su
miniatura y su edición de prueba, por el mismo camino que el botón «Quitar del
índice».

**Corregido en la batería (`tools/pruebas-de-uso.mjs`): ahora se lleva lo
suyo.** Anota qué había antes de empezar y al terminar —pasen o fallen los
casos— retira todo lo que entró en la biblioteca durante la tanda, con su
archivo. Lo anterior no lo toca nunca. Comprobado: una pasada completa de 23
casos deja la biblioteca exactamente como estaba.

Una herramienta de pruebas que ensucia los datos de quien la usa deja de ser
gratis, por muy verde que salga. El porqué está escrito donde se arregló.

## 0.4.1 — 2026-10-23

**Corregido: la imagen de código salía cuadrada y pegada al borde (HU-39).**
Reportado así: «quiero que en la sección código aparezca la imagen con bordes,
actualmente sale cuadrado y sin márgenes por defecto».

El margen **estaba** —32 px de fábrica— y las esquinas **eran** redondeadas. Lo
que pasaba es que no se veían: el papel que rodea la ventana (`#060B14`) y el
fondo del código (`#0D1B2A`) eran casi el mismo negro, y una esquina redondeada
solo se nota si algo dibuja su curva. El resultado era un bloque cuadrado, que
es exactamente lo que se vio.

Dos arreglos. **La ventana tiene borde**: un trazo de un color propio del tema,
que es lo que dibuja el canto y hace visibles las esquinas. Y **el papel se
distingue del panel** en los cuatro temas; en «Noche» y «Tinta» estaba además al
revés de como se lee una ventana sobre un escritorio —el fondo más oscuro que la
ventana—, y ahora es al contrario.

La prueba que recorre los temas pasa a exigir las dos cosas: que el papel se
note sobre el panel y que el borde se distinga de los dos. Un tema nuevo que no
las cumpla falla con el nombre del color que se queda corto.

## 0.4.0 — 2026-10-22

**Nuevo: Snat se puede usar desde un agente, por MCP (HU-40).** Un binario
aparte, `snat-mcp`, que habla el protocolo por la entrada y la salida estándar y
ofrece cinco herramientas: `listar_monitores`, `listar_ventanas`, `capturar`,
`buscar_capturas` y `extraer_texto`. Lo arranca el cliente que lo use; no hay
servicio que dejar puesto ni puerto que abrir.

Funciona **con Snat cerrado**. Es lo que permitió que esto fuera un binario
pequeño y no un agujero en la aplicación: los cinco crates —captura, índice,
OCR, núcleo— no dependen de Tauri, así que se enlazan sin que exista ninguna
ventana. Y funciona con Snat abierto, porque la biblioteca se abre en solo
lectura y SQLite deja leer mientras la ventana escribe.

**Ninguna herramienta escribe en la biblioteca**, y no es una promesa de buenas
intenciones: la conexión la rechaza. El esquema además se comprueba en vez de
migrarse, y eso evita un daño concreto: migrar desde un binario más nuevo
dejaría el archivo en una versión que el Snat instalado **rechaza abrir**, y el
usuario se encontraría la galería vacía por haber dejado que un agente leyera su
biblioteca.

Capturar sí escribe un archivo —eso es capturar—: va a la carpeta de capturas
con la plantilla de nombre y el formato del usuario, y no se anota en el índice.
Lo recogerá el escaneo de carpeta (HU-25).

**Lo que un agente no puede hacer por aquí**, y no por falta de ganas: elegir
una región o una ventana arrastrando, porque eso es el overlay y aquí no hay
ventana —por coordenadas y por identificador sí—; y dibujar anotaciones o
imágenes de código, porque las dibuja el lienzo del WebView y hay un solo motor
de dibujo a propósito.

**Y lo que conviene saber antes de enchufarlo:** esto le da a un agente la
capacidad de ver la pantalla, con lo que haya delante en ese momento. Cada
captura queda anotada en el registro, y la imagen solo viaja dentro de la
respuesta si se pide; por defecto solo va la ruta, y cuando va se reduce a
1280 px de lado, porque una captura 4K en base64 son varios megas de texto
metidos en la conversación del agente.

El protocolo está escrito a mano, sin dependencias: un servidor de solo
herramientas habla cinco mensajes, y eso cabe en un archivo que se prueba sin
levantar nada. El precio —actualizarlo si el protocolo crece— está asumido y
aislado en un solo sitio. Las decisiones están en
[`docs/adr/0020`](docs/adr/0020-servidor-mcp.md).

**De paso, dos piezas que faltaban en los crates.** `snat-library` gana abrir en
solo lectura, y `snat-capture` gana declarar el escalado del proceso: la ventana
de Snat lo hereda de Tauri, pero un binario suelto no, y sin declararlo Windows
le enseña una pantalla virtual reducida y sus capturas saldrían más pequeñas que
las de la aplicación sobre el mismo monitor.

## 0.3.1 — 2026-10-20

**Corregido: los iconos estaban agrupados por cuándo se añadieron, no por lo que
hacen.** Reportado así: «veo que está desordenado, no hay un orden». Eran cuatro
sitios distintos y el mismo error en los cuatro.

**La barra del editor.** El sello y el resaltador vivían en el grupo
**«Ocultar»**, al lado de difuminar, pixelar y tapar, y ninguno de los dos
oculta nada: un sello pone un icono encima y un resaltador deja leer lo de
debajo —que es justo lo que lo distingue de tapar—. Pasan al grupo de
herramientas, que queda ordenado por lo que se hace con ellas: elegir
(seleccionar), señalar (flecha, línea), encuadrar (rectángulo, elipse,
resaltador), explicar (texto, paso, sello) y enseñar de cerca (lupa). «Ocultar»
se queda con lo que de verdad esconde información, de lo más débil a lo único
seguro.

**El grosor saltaba de sitio.** Estaba separado del color por los grupos que
aparecen y desaparecen —sello, marco de la lupa, intensidad—, así que elegir el
sello empujaba el grosor a otro punto de la barra y había que volver a buscarlo.
Ahora color y grosor van pegados y lo que cambia según la herramienta va detrás
de los dos: lo que se mueve es siempre lo de la derecha, nunca lo que ya estaba.

**Y el nivel de simplificación** estaba al final del grupo de imagen, con
«Girar», el tamaño y el lienzo entre medias: un desplegable suelto que no decía
de qué era. Va pegado a «Simplificar», que es lo único que lo usa.

**La galería.** «Editar código» (0.3.0) había quedado entre los botones de
copiar y «Abrir»; va junto a «Anotar», que es la otra forma de editar. El aviso
«Copiada» pasa al final de la fila: aparece y desaparece, y en medio empujaba de
sitio a «Quitar del índice», que es el botón que menos debe moverse.

**Las pestañas.** Capturar y Código son las dos formas de producir una imagen y
estaban separadas por Biblioteca, que es donde acaban las dos. Quedan en el
orden del trabajo: **Capturar · Código · Biblioteca · Presets · Ajustes**.

**«Última captura».** Sus tres botones eran los únicos de la aplicación sin
icono, y por un motivo concreto: la pantalla se había hecho su propio control,
`.reveal`, que era `.btn` otra vez con otro nombre. Ahora usan el control
compartido y llevan el mismo icono que las mismas acciones en el editor y en la
galería. De paso, «Mostrar en el Explorador» pasa a llamarse **«Ver en la
carpeta»**, que es como se llama en las otras dos pantallas: era la misma acción
con dos nombres.

## 0.3.0 — 2026-10-19

**Nuevo: imágenes de código con resaltado de sintaxis (HU-39).** Una pestaña
**Código** que fabrica una imagen a partir de texto pegado: lenguaje, tema,
marco de ventana —con los tres botones de macOS— y título. Lo que se ve en la
vista previa es el PNG que se guarda, al píxel, porque es el mismo lienzo.

Catorce lenguajes más «Texto sin resaltar»: TypeScript, JavaScript, Rust,
Python, SQL, JSON, YAML, Bash, PowerShell, HTML, CSS, Java, C# y Go. Si el
título lleva extensión (`main.rs`) el lenguaje se elige solo, hasta que se elija
a mano. Cuatro temas —Noche, Día, Tinta y Papel— y **todos** sus colores de
sintaxis cumplen 4,5:1 contra su panel, lo vigila una prueba que recorre los
cuatro: un tema con los comentarios a 2,8:1 se ve bien en la pantalla donde se
eligió y en ningún proyector.

**Y la imagen guarda su texto, no solo sus píxeles.** Al guardar, entra en la
biblioteca como una captura más —se etiqueta, se busca, se anota, se comparte— y
además queda el fragmento del que salió. Eso es lo que permite volver, pulsar
**Editar código** en su ficha, cambiar una línea y regenerar la imagen; de un
PNG no se saca el texto de vuelta. Es la misma decisión que la HU-15 tomó con el
documento del editor: se guarda **de dónde sale** la imagen.

Tres decisiones se consultaron antes de escribir nada:

- **Pestaña propia** y no una herramienta del editor. Todo lo demás en Snat
  parte de algo que ya existe —una pantalla, una ventana, un archivo—; esto
  fabrica la imagen desde cero, así que no tiene nada que anotar todavía.
- **Analizador propio, sin dependencias.** Uno solo, y todo lo que cambia de un
  lenguaje a otro son datos: palabras, tipos, comentarios, cadenas y unas pocas
  reglas propias (el atributo de Rust, el cmdlet de PowerShell, la clave de un
  JSON). No es una gramática y hay casos que saldrán aproximados; para una
  imagen de doce líneas, lo que se nota es distinguir comentarios, cadenas,
  números, palabras clave y llamadas. Añadir un lenguaje es añadir una fila.
- **El texto en la biblioteca y no dentro del PNG.** Dentro, la imagen sería
  autosuficiente —se podría llevar a otro equipo y seguir editándola—, pero
  cualquiera con el archivo leería el código aunque la imagen lo tuviera tapado,
  y la galería tendría que abrir y decodificar cada PNG para saber cuáles llevan
  código. En el índice, esa pregunta es una columna. Es la v7 del esquema.

Dos detalles que se notan al usarlo. **Regenerar reescribe el mismo archivo**: la
ficha conserva etiquetas, álbum y favorito, y la carpeta no se llena de PNG
huérfanos cada vez que se arregla una línea. Y una imagen de código **siempre es
PNG**, aunque la salida esté configurada en JPEG: es texto fino sobre fondo
plano, el caso exacto en el que el JPEG ensucia los bordes de las letras.

## 0.2.10 — 2026-10-19

**Corregido: una captura solo recortada no se podía guardar (HU-18, HU-15).**
Reportado así: «al recortar imagen luego no me aparece guardar editado». El botón
**Guardar edición** se quedaba inactivo, y con él desaparecía **Volver al
original**: el recorte no se podía ni guardar ni descartar.

No era cosa del recorte. El botón medía si había algo que guardar **contando
anotaciones**, y en el documento del editor hay bastante más que anotaciones: el
recorte, los giros, el cambio de tamaño, el margen del lienzo extendido, la
imagen que deja quitar un objeto (HU-20) y el acabado (HU-22). Ninguna de esas
cosas es una anotación, así que cualquiera de ellas **a solas** dejaba la edición
sin poder guardarse; el defecto era más ancho que lo que se vio.

Ahora la medida es el documento comparado campo por campo con uno recién
abierto. Lleva una prueba que **recorre las claves del documento** y exige que
cada una cuente como edición: si algún día el documento crece y nadie actualiza
la comparación, salta ahí y no en la pantalla del usuario.

La batería de uso gana un caso que recorta de verdad y guarda —comprobado que
falla con la medida vieja y pasa con la nueva—, y la espera de las dos ventanas
del lápiz deja de ser una pausa fija de 1,5 s: mira hasta que las dos están. Esa
pausa hizo fallar el caso del lápiz una vez al final de una tanda completa
mientras pasaba al ejecutarlo solo, que es la firma de una espera a ciegas.

## 0.2.9 — 2026-10-19

Dos defectos más de la lupa, los dos reportados sobre el 0.2.8 recién hecho.

**Corregido: la zona que amplía la lupa solo se escalaba entera (HU-38).** No se
podía cambiar solo el ancho o solo el alto: los tiradores eran las cuatro
esquinas y la proporción iba atada. Reportado así: «solo aumenta todo el cuadro
sin poder aumentar solo el ancho o el alto».

La proporción estaba atada por un motivo real: lo ampliado se pinta estirando la
zona hasta llenar la copia, así que una zona con una forma y una copia con otra
dan una imagen deformada. Ahora la zona se estira por donde sea —los ocho
tiradores— y **la copia la sigue** con el mismo aumento, anclada por su esquina
superior izquierda, de modo que las dos formas nunca se separan.

Esto cambia una decisión del 0.2.8, donde redimensionar la zona no tocaba la
copia porque «el aumento es la relación entre los dos tamaños» y estrechar la
zona era ampliar más. El razonamiento era correcto y el reparto del trabajo,
malo: con la copia fija, el único gesto que no deformaba nada era escalar la zona
entera. Queda al revés y sin ambigüedad: **la zona decide qué se amplía y la
copia cuánto**. El aumento se cambia estirando la copia, que es donde se ve el
resultado.

**Corregido: el recuadro no se redibujaba hasta soltar el ratón (HU-38).** Al
arrastrar un tirador de la zona, el marco se quedaba quieto todo el gesto y solo
saltaba a su sitio al levantar el dedo: «cuando se reajusta el tamaño el borde no
se actualiza [...] solo cuando dejo de presionar clic recién se actualiza el
cuadro que estoy editando».

La causa es que el documento no se toca hasta que se suelta —si cada píxel del
gesto entrara en el historial, deshacer dejaría de ser un paso por gesto—, y el
nodo que dibuja la lupa leía siempre el documento. Ahora el editor le pasa al
nodo la zona en curso mientras el botón sigue pulsado, y el nodo pinta esa: el
marco, lo ampliado y el tamaño de la copia van con el ratón. Al soltar, el
documento recibe un solo cambio, como antes.

El caso de `tools/pruebas-de-uso.mjs` que vigila la lupa cubre ahora las tres
cosas: tira del tirador del lado derecho —no de una esquina—, mide a mitad del
arrastre con el botón aún pulsado, y comprueba que el alto no cambió y que la
copia conserva la forma de la zona.

## 0.2.8 — 2026-10-19

Dos defectos de los tiradores del editor, los dos medidos antes de tocar nada.

**Corregido: el recuadro de una marca numerada era un punto (HU-16).** Los
tiradores salían amontonados en el centro del número en vez de rodearlo, y
redimensionar apenas respondía. Konva saca el recuadro de selección de
`getSelfRect()`, y para una figura sin `width` ni `height` devuelve cero: la
marca se dibuja con `arc(0, 0, radio)`, centrada en su origen, así que su caja
medía **1×1 px**. Encima el editor descarta las cajas de menos de 5 px, de modo
que el gesto se quedaba casi siempre sin efecto.

Ahora declaran la caja que de verdad ocupan. No se arregló poniéndoles
`width`/`height`: eso movería el origen del dibujo y `at` dejaría de ser el
centro de la marca. Al **sello** le pasaba lo mismo, por la misma construcción, y
queda arreglado igual.

**Corregido: de la lupa solo se podía redimensionar la copia (HU-38).** La zona
de origen se elegía al crear la lupa y no había vuelta atrás. Una lupa son dos
recuadros pero un solo nodo de Konva —el nodo **es la copia**, y la zona se pinta
dentro de su `sceneFunc`—, así que no existía nada a lo que poner tiradores.

Se resuelve con el mismo criterio que ya decidía qué se mueve al arrastrar: por
dónde se pulsa. Sobre la zona, los tiradores van a la zona; sobre la copia, a la
copia. Redimensionar la zona **no toca la copia**, y eso es lo que hace útil al
gesto: el aumento es la relación entre los dos tamaños, no un número guardado
aparte, así que estrechar la zona es ampliar más. Medido: la zona pasa de 171×139
a 306×249 con la copia intacta en 341×278, o sea de 2× a 1,1×.

Los dos quedan vigilados por casos nuevos en `tools/pruebas-de-uso.mjs`, que
arrastran un tirador de verdad y comprueban el resultado.

## 0.2.7 — 2026-10-18

**Corregido: del lápiz de pantalla no se podía salir (HU-13).** Una vez puesto a
dibujar, ni «Salir» ni Esc respondían, y como el lápiz no tiene atajo global ni
entrada en la bandeja, la única forma de recuperar el escritorio era matar el
proceso.

El lápiz son dos ventanas, las dos siempre encima: una transparente que ocupa el
escritorio y recoge el trazo, y la barra de mandos. Al pulsar sobre el escritorio
para dibujar, Windows **activaba** la ventana del trazo y, al activarla, la subía
al frente de la banda de ventanas superiores: por encima de la barra. Desde ahí la
barra quedaba debajo de algo que ocupa la pantalla entera y se queda con los
clics, así que pulsar «Salir» solo dibujaba una raya sobre el botón; y el foco se
iba con ella, de modo que el Esc de los mandos tampoco llegaba.

La ventana del trazo pasa a no ser activable (`WS_EX_NOACTIVATE`). Sigue
recibiendo el ratón —es lo único que necesita, no escucha ni una tecla— pero ya no
se activa ni se sube, así que la barra se queda encima y con el foco.

Comprobado sobre la aplicación compilada, no solo leyendo el código: la ventana
del trazo lleva el estilo, la barra no, en el z-order del sistema la barra está
por encima, y un arrastre físico con `SendInput` sigue pintando (2278 píxeles
donde antes había 0), que era el riesgo de la corrección.

Queda vigilado por un caso nuevo en `tools/pruebas-de-uso.mjs` que comprueba las
seis cosas, y que se verificó en los dos sentidos: quitándole el estilo a la
ventana en caliente y estrechando la barra a la fuerza, para no dejar una prueba
que pase pase lo que pase. Tres casos de esa batería estaban fallando por
selectores que la interfaz había dejado atrás —un botón «Copiar» que la HU-34
partió en dos, y los recuentos de la galería, que contaban como una captura el
pie de «Mostrar más»— y se han puesto al día.

También de la barra de mandos:

- Era de 460 px de ancho y recortaba lo que no cabía. Medido ahora, su contenido
  ocupa 476: «Salir» salía cortado por la derecha —pulsable todavía, pero
  cortado—. Pasa a 560.
- Y lo que se comprima cuando falte sitio son los colores y los grosores, nunca
  los botones de «Borrar» y «Salir». Así no vuelve a pasar al añadir un icono, y
  cubre además el escalado de Windows: la ventana se medía en píxeles físicos y el
  CSS cuenta en lógicos, de modo que al 150 % la barra tenía un tercio menos de
  ancho del que aparentaba. Su tamaño pasa a declararse en lógicos.

## 0.2.6 — 2026-10-18

**Corregido: «Ventana» elegía la ventana equivocada (HU-03).** Al señalar un
programa, Snat resaltaba y capturaba otro —y con una ventana grande detrás, casi
siempre esa—.

La lista de ventanas se entregaba al revés. `window_at` devuelve la primera de la
lista que contiene el punto, y da por hecho que la lista va de la más al frente a
la más al fondo; con el orden invertido devolvía justo la contraria: la más al
fondo de las que se solapan bajo el cursor.

El `reverse()` venía de leer la documentación de `xcap` —«sorted by z
coordinate»— como «del fondo al frente». No ordena nada: entrega tal cual el
orden de `EnumWindows`, que empieza por la ventana de más al frente. Medido en
esta máquina, la ventana activa salía en la posición 5 de 6; ahora sale primera.

Lo vigila una prueba nueva, `crates/snat-capture/tests/orden_de_ventanas.rs`, que
compara la lista con lo que el sistema considera la ventana activa. Va entre las
ignoradas porque necesita un escritorio con ventanas abiertas, así que la recoge
`tools/valida-todo.sh` con `--include-ignored`.

## 0.2.5 — 2026-10-17

La ruta del archivo, en el editor, colocada donde toca.

- **«Copiar ruta» sube a la barra**, pegado a «Cerrar». Es una acción, y las
  acciones de esta pantalla estaban todas arriba menos esa. Lleva su icono —un
  portapapeles con enlace— y no el de copiar a secas: en ese mismo grupo están
  «Copiar original» y «Copiar editado», y lo que se lleva al portapapeles aquí es
  texto, no la imagen.
- **La ruta baja al pie de la imagen.** Antes iba entre la barra y el lienzo, y
  separaba los controles de aquello sobre lo que actúan; ahora se lee como el pie
  de la captura, pegada al cuadro. Sigue siendo seleccionable con el ratón, que
  es para lo que se pidió.
- El botón de copiar la ruta no tenía ni una línea de estilo, así que Windows lo
  pintaba con su aspecto de sistema. Era el último que quedaba así.

## 0.2.4 — 2026-10-17

Lo que se quedó a medias en 0.2.3, visto ya con la aplicación instalada.

- **Los botones de sello enseñan el sello.** Antes llevaban el carácter Unicode
  que más se le parecía —`✔`, `✘`, `⚠`, `★`, `☠`—, que no es lo que se estampa:
  el botón prometía el dibujo de la fuente instalada y en la imagen acababa el
  trazado que dibuja el editor, con otro grosor y otra caja. Ahora los dos salen
  del mismo sitio, `ui/src/lib/editor/sellos.ts`, así que el botón enseña
  exactamente la forma que se va a pintar. La geometría se dejó intacta: lo que
  cambia es quién puede pedirla.
- **La barra «Esta captura» estaba sin vestir.** «Guardar edición», «Volver a la
  última edición» y «Volver al original» eran botones sin un solo estilo, así que
  Windows los pintaba con su aspecto de sistema: grises, redondeados y ajenos al
  resto de la ventana. Ahora usan los controles de la aplicación, con su icono, y
  la barra se separa de la de herramientas con una línea —son dos cosas distintas:
  arriba formas de dibujar, aquí cosas que le pasan a la captura—.
- «Volver al original» y «Girar» tenían pensado el mismo icono. Rotar y revertir
  no pueden compartir dibujo, así que revertir tiene el suyo.

**Corregido:** «Volver al original» escribía su texto en el rojo de marca, que
sobre navy da 4.17:1 y no llega al 4.5:1 que exige AA para texto. Pasa al rojo
legible, 6.1:1. Es el mismo fallo que se corrigió en el lápiz de pantalla en
0.2.3, en el último sitio donde quedaba.

## 0.2.3 — 2026-10-17

La interfaz tiene iconos. Hasta ahora era todo texto —había un solo `<svg>` en
toda la aplicación, el logotipo— y la barra del editor usaba glifos del juego de
caracteres (`⬉ ↗ ╱ ▭ ◯ ① ⌕ ▩ █`), que cambian de grosor y de caja según la fuente
que haya instalada.

- Iconos de [Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons)
  (MIT) en la navegación, los botones de captura, la grabación, la galería, los
  filtros, la barra del editor y el lápiz de pantalla. Se declaran en
  `assets/icons/fluent/iconos.lista` y `tools/fluent-gen` los compila a un sprite
  embebido: ni una petición en marcha, ni una dependencia nueva.
- La pestaña abierta, la herramienta elegida, la grabación en curso y las capturas
  favoritas se marcan **rellenando** el icono. Hacía falta algo que no fuera el
  color: la guía de marca reserva el rojo para lo accionable, y en una herramienta
  de captura un rojo fijo se confunde con el testigo de grabación del sistema.
- Los estados vacíos llevan un icono y dicen qué hacer, en vez de ser un recuadro
  de líneas discontinuas con una frase dentro.

Y por debajo, un control se define una vez:

- Botones, campos, pastillas de filtro, opciones segmentadas y estados vacíos
  viven en `ui/src/controles.css`. Antes seis componentes declaraban su propio
  `button {}` y cinco traían su copia del botón primario, con tres rellenos
  distintos para el mismo botón: el de «Región…» y el de «Capturar página» no
  medían lo mismo. Las barras del editor y del lápiz siguen siendo más apretadas,
  pero ahora lo dicen en un comentario en vez de por descuido.
- `.chip` significaba tres cosas: una píldora en la biblioteca y un rectángulo —de
  dos superficies distintas— en Ajustes y en Presets. Eran dos controles con un
  nombre, y ahora son dos: `.chip` filtra y `.opcion` elige dentro de un grupo. El
  estado lo lleva `aria-pressed`, que además lo anuncia el lector de pantalla.

**Corregido:** el botón primario del lápiz de pantalla no cumplía el contraste que
exige la propia guía de marca. `draw.css` llevaba su copia de los valores de marca
y había derivado a `--action: #e63946`, que con el texto hueso encima da 3.9:1,
por debajo del 4.5:1 de AA. Los valores pasan a `ui/src/tokens.css`, que importan
las tres ventanas, y el botón queda en 5.4:1. De paso, `prefers-reduced-motion`
ahora lo respetan las tres y no solo la principal.

## 0.2.2 — 2026-10-16

Más correcciones a la lupa (HU-38), tras probar al filo de la imagen:

- La copia nace en el primer lado donde quepa —derecha, izquierda, debajo o
  encima— en vez de siempre a la derecha, donde se perdía fuera de la imagen.
- Arrastrar la copia mueve solo la copia; arrastrar la zona de origen mueve la
  lupa entera. Antes cualquier arrastre movía todo y no había forma de
  recolocar la copia.

Y en el editor:

- La ruta del archivo se enseña bajo la barra, se puede seleccionar con el
  ratón y tiene un botón «Copiar ruta». También es seleccionable en el detalle
  de la galería y bajo la última captura.

## 0.2.1 — 2026-10-15

Correcciones a la lupa (HU-38), tras la primera prueba:

- Arrastrarla mueve la zona de origen y la copia juntas; antes se quedaba la
  zona atrás.
- Casilla **Marco** en la barra para dejar solo la copia ampliada, sin borde,
  recuadro ni línea.

## 0.2.0 — 2026-10-15

Historias nuevas:

- **HU-34** Copiar original y copiar editado, en el editor, la galería y la
  vista de resultado. La edición se guarda también como imagen (ADR 0018).
- **HU-35** Cerrar o guardar en el editor vuelve a la sección desde la que se
  abrió.
- **HU-36** Ampliar la vista dentro del editor: Ctrl y rueda, botones y
  Ctrl+más, menos y cero.
- **HU-37** Caja de texto redimensionable: los lados fijan el ancho y el texto
  se parte en líneas.
- **HU-38** Lupa: encuadrar una zona pequeña y verla ampliada al lado, dentro de
  la imagen exportada.

Criterios añadidos a historias existentes:

- **HU-33** Los atajos que abren el editor —Ctrl+Alt+1, Ctrl+Alt+0 y ahora
  también Ctrl+Alt+5— traen la ventana al frente con el editor a la vista.
- **HU-16** Sello de peligro, con una calavera.

Correcciones:

- **Incidencia 0007** La biblioteca enseñaba solo las 60 capturas más
  recientes; ahora va por páginas.
- **Incidencia 0008** Una franja a la izquierda del overlay de región por la
  que se escapaba el ratón.

## 0.1.0 — 2026-09-01

Primera versión instalable: las historias HU-01 a HU-33 del plan, con captura
de pantalla, región y ventana, editor de anotaciones, biblioteca, grabación de
vídeo, páginas enteras, exportación y envío. El detalle está en
`docs/seguimiento-hu.xlsx`.
