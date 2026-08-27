# Incidencia 0003 — El editor no dejaba seleccionar, mover ni escribir

- **Abierta:** 2026-08-26
- **Estado:** los tres cerrados, con prueba de uso cada uno
- **Reportado por:** el usuario, tras la tanda anterior de arreglos.

## Lo que se encontró

1. La sección de «última captura» salía vacía.
2. Al añadir una figura, la herramienta saltaba sola a «mover y redimensionar»,
   que además no hacía nada.
3. Con la herramienta de texto no se podía escribir.

Las 154 pruebas de la interfaz seguían en verde. Prueban el modelo del editor
—`applyTransform`, `boxFrom`, el historial, las transformaciones del documento—
y **ninguna monta el editor**. Es el mismo patrón de la incidencia 0002, un nivel
más arriba: allí faltaba probar la aplicación en vez de los módulos; aquí falta
probar el editor en vez de su modelo.

## 1. La imagen se dibujaba a cero de alto

La vista previa **cargaba**: 2554 px de ancho, medido en la ventana. Y su caja
medía 0×0.

```
img { max-width: 100%; max-height: 100%; }
```

El `max-height: 100%` se resuelve contra el marco, que a su vez saca su altura de
su contenido —la imagen—. Una referencia circular, y el navegador la resuelve con
cero. Puesto en unidades de ventana (`52vh`), que siempre resuelven.

Es el mismo error que ya se había evitado en el reproductor de la narración
(HU-14), donde el vídeo lleva `max-height: 46vh` justamente por esto.

## 2. `CSS.escape` sobre un selector que no es de CSS

El transformador —los tiradores para mover y redimensionar— se enganchaba así:

```js
shapeLayer.findOne(`#${CSS.escape(selectedId)}`)
```

Los identificadores de las anotaciones son numéricos: «1», «2», «3». Y:

```
CSS.escape('3')      →  "\33 "
findOne('#\33 ')     →  no encuentra nada
findOne('#3')        →  la encuentra
```

`CSS.escape` prepara una cadena para un selector **de CSS**, donde un
identificador no puede empezar por un dígito. El buscador de Konva tiene su
propia sintaxis y compara la cadena tal cual. Mezclarlos hacía que el
transformador no se enganchara **a ninguna anotación, nunca**: seleccionar, mover
y redimensionar no han funcionado en toda la vida del editor.

Se ha quitado el selector: el nodo se guarda por referencia mientras se crea, que
además es más rápido y no puede escribirse mal.

De paso, la selección se resuelve ahora en el manejador del escenario en vez de
en uno por nodo. Konva hace burbujear el evento desde la figura, así que
`event.target` ya dice qué se ha pulsado, y con un solo manejador no hay dos
sitios que puedan discrepar.

### Y el salto automático

Tras dibujar, la herramienta pasaba sola a «seleccionar». Con la selección rota,
eso dejaba al usuario en un modo que no hacía nada —de ahí el «no veo que esté
funcional»—. Se ha quitado el salto: dibujar tres rectángulos seguidos ya no
obliga a volver a elegir la herramienta cada vez.

## 3. El campo de texto se cerraba con el mismo clic que lo abría

Este costó. El manejador estaba bien —trazado en vivo:

```
[snat] mousedown {"tool":"text","picking":false,"point":{"x":906,"y":556}}
[snat] typing asignado {"at":{...},"value":""}
[snat] tras microtarea  typing= {...}  inputs= 3
[snat] 200ms            typing= null   inputs= 2
```

El campo **se creaba**, se le daba el foco, y a los pocos milisegundos
desaparecía. Lo mataba el propio clic: al terminar, el navegador devolvía el foco
al lienzo, eso disparaba el `blur` del campo, el `blur` confirma lo escrito, y
como no había nada escrito la nota se descartaba.

Desde fuera parecía que pulsar no hiciera nada.

Se arregla con `event.evt.preventDefault()` en ese `mousedown`: el navegador no
mueve el foco y el que se le da al campo se queda.

## Las pruebas

`tools/pruebas-de-uso.mjs` pasa de cinco casos a ocho:

- La última captura **se ve** —que la imagen ocupe sitio, no solo que cargue—.
- Una figura dibujada se puede seleccionar, y la herramienta **no salta**.
- Se puede escribir una nota y queda en el documento.

Las dos del editor verificadas al revés, revirtiendo cada arreglo por separado:

| Arreglo revertido | Lo que dijo la prueba |
| --- | --- |
| `preventDefault` del texto | «no apareció el campo para escribir» |
| El selector con `CSS.escape` | «pulsar la figura no la selecciona» |

### Dos condiciones que costó descubrir

**Contra la compilación de distribución, no contra `tauri dev`.** Las dos pruebas
nuevas usaban `window.Konva` para preguntarle al escenario. Existe en desarrollo
y **no al compilar**, donde es un módulo y no una variable global: pasaban en dev
y fallaban donde importa. Reescritas contra lo que sí es observable —el botón
«Borrar», que solo se habilita si hay algo seleccionado—.

**Con la ventana en primer plano.** En segundo plano el navegador deja de
entregar fotogramas y reparte el foco de otra forma; los casos del editor fallaban
por eso y no por lo que comprueban.

Aun así queda una intermitencia: de cada cinco pasadas, una suele fallar en un
caso del editor por una carrera al montarse la vista. Las esperas y los
reintentos la reducen y no la eliminan; queda anotado en la cabecera del guion.

La batería necesitó además un arreglo propio: cada caso empieza dejando la
aplicación en su pantalla inicial. Sin eso, un caso que terminara dentro del
editor hacía fallar al siguiente con «no hay pestaña Capturar», que no habla de
lo que se estaba comprobando.

## Lo que sigue faltando

Ocho casos para treinta criterios de aceptación. Cubren lo que se ha roto, no lo
que podría romperse. Cada defecto que aparezca debería entrar aquí como caso
antes de darse por arreglado.
