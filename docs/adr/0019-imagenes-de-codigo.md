# ADR 0019 — Las imágenes de código guardan el código, y el resaltado es propio

- **Fecha:** 2026-10-19
- **Estado:** aceptado
- **Fase:** 5 (HU-39)

## Contexto

Pedido por el usuario: «syntax highlighting a través de código, que se me
permita crear una imagen que me permita agregar marcos tipo mac, asignar el
lenguaje de programación, el estilo si va ser dark, light, etc., y luego que se
pueda guardar en la biblioteca no solo como imagen sino como imagen texto para
poder así editar el texto en caso quiera y se pueda volver a actualizar la
imagen con el nuevo texto».

Es la primera función de Snat que **fabrica** una imagen. Todo lo demás parte de
algo que ya existe: un monitor, una ventana, una región, un archivo del disco.
Aquí la entrada es texto escrito por el usuario y la salida un PNG que antes no
estaba en ninguna parte.

Eso deja tres preguntas abiertas, y las tres se consultaron antes de escribir
código, porque cada una lleva a un trabajo distinto.

## Decisión

### 1. Vive en su propia pestaña, no como herramienta del editor

El editor anota **una captura**: necesita una imagen de fondo y un documento que
cuelga de una ficha de la biblioteca. Una imagen de código no tiene nada de eso
cuando se empieza a escribir, así que meterla ahí obligaría a inventar una
captura vacía para poder empezar.

La pestaña **Código** se añade junto a Capturar, Biblioteca, Presets y Ajustes.
Lo que produce entra en la biblioteca como una captura más, y desde ahí se anota
con el editor igual que cualquier otra: las dos funciones se encuentran donde
tienen sentido —en la ficha— y no antes.

### 2. El resaltado es propio y está en una tabla de datos

Un solo analizador recorre el texto —[`ui/src/lib/codigo/resaltado.ts`](../../ui/src/lib/codigo/resaltado.ts)—
y todo lo que cambia de un lenguaje a otro son datos: palabras reservadas,
tipos, literales, marcas de comentario, delimitadores de cadena y unas pocas
reglas propias (el atributo de Rust, el cmdlet de PowerShell, la clave de un
objeto JSON). Añadir un lenguaje es añadir una fila en
[`lenguajes.ts`](../../ui/src/lib/codigo/lenguajes.ts).

La alternativa era traer una dependencia con gramáticas de verdad —del orden de
190 lenguajes y un megabyte— y se descartó para esta versión: lo que se nota en
una imagen de doce líneas es distinguir comentarios, cadenas, números, palabras
clave y llamadas, y eso cabe en una tabla y se puede probar entero. No es una
gramática y hay casos que saldrán aproximados; está escrito donde se vería.

El orden en que el analizador prueba las cosas **es** su regla de precedencia, y
por eso está documentado en su cabecera. Dos ejemplos de por qué importa: las
comillas triples de Python tienen que ganarle a la simple, y la clave de un JSON
*es* una cadena, así que hay que reconocerla antes de tragársela como tal.

### 3. El texto se guarda en la biblioteca, no dentro del PNG

De un PNG no se saca el texto de vuelta. Para poder cambiar una línea meses
después hay que haber guardado el fragmento, y había tres sitios posibles:

| Dónde | A favor | En contra |
|---|---|---|
| **El índice** (elegido) | La pregunta «¿esta se puede editar?» es una columna. Mismo mecanismo que el documento del editor (HU-15) | El código no viaja con el archivo |
| Dentro del PNG | La imagen sería autosuficiente: se lleva a otro equipo y sigue editándose | Cualquiera con el archivo lee el código **aunque la imagen lo tenga tapado**; la galería tendría que abrir y decodificar cada PNG para saber cuáles llevan |
| Solo en el PNG | Una única fuente de verdad | Lo anterior, y además sin forma de listar las editables |

Es la **v7** del esquema: una columna `snippet` con el fragmento en JSON —código,
lenguaje, tema, marco, título y medidas—. No guarda nada calculado: ni el tamaño
de la imagen ni las líneas ya analizadas, porque un dato calculado que se guarda
es un dato que puede contradecir a su origen.

### Regenerar reescribe el mismo archivo

Editar el código de una imagen ya guardada sobrescribe su PNG y vuelve a pasar
por `record` con **la misma ruta**, que es lo que actualiza la fila en vez de
crear otra: la ficha conserva sus etiquetas, su álbum y su favorito. Escribir un
archivo nuevo en cada regenerado dejaría un PNG huérfano en la carpeta del
usuario y una ficha más en la galería por cada línea arreglada.

### La vista previa es la imagen

El lienzo se compone al tamaño real de la imagen y se enseña reducido con CSS;
guardar es mandar sus bytes al backend. No hay un segundo camino que dibuje «lo
mismo» para el archivo, por la razón que ya está escrita en
[`src-tauri/src/export.rs`](../../src-tauri/src/export.rs): con dos motores basta
una diferencia de medio píxel para que el archivo no sea lo que el usuario vio.

Por eso la aritmética está separada del dibujo. [`fragmento.ts`](../../ui/src/lib/codigo/fragmento.ts)
calcula qué mide la imagen y dónde va cada cosa, y se puede comprobar sin un
lienzo; [`dibuja.ts`](../../ui/src/lib/codigo/dibuja.ts) solo pinta lo que ese
reparto dice.

### Siempre PNG

Aunque el usuario tenga la salida en JPEG. Un bloque de código es texto fino
sobre fondo plano: el caso exacto en el que el JPEG ensucia los bordes de las
letras, y aquí no hay ninguna fotografía que comprimir.

## Consecuencias

- La biblioteca sube a la **v7** de esquema. Las anteriores migran sin perder
  nada; las capturas existentes se quedan con `snippet` vacío, que es la verdad:
  no vinieron de ningún texto.
- `CaptureSource` gana una variante, `Code`, con la etiqueta «Código». La galería
  enseña ese origen y el nombre del archivo lo puede llevar.
- Guardar son **dos** llamadas al backend: el PNG por el cuerpo binario de la
  petición y el fragmento aparte, porque una petición con cuerpo binario no
  admite además argumentos con nombre. El orden no es el mismo en los dos casos:
  al actualizar va primero el texto —es la verdad de la que sale la imagen—, y
  al crear va primero la imagen, porque hasta que la ficha no existe no hay a
  qué atar el texto.
- Los cuatro temas están medidos: cada color de sintaxis cumple 4,5:1 contra su
  panel y lo vigila una prueba que los recorre. Un tema elegido a ojo en una
  buena pantalla es ilegible en un proyector, y la imagen se hace justo para
  enseñarla.
- El rojo de marca deja de estar reservado dentro de estas imágenes: un tema de
  código usa rojos y rosas para las palabras clave. No choca con la guía porque
  dentro de una imagen no hay nada que pulsar.
