# ADR 0021 — Espacios de trabajo en vez de álbumes: dónde se está, no en qué se apunta

- **Fecha:** 2026-11-21
- **Estado:** aceptado
- **Fase:** 3 (HU-31)

## Contexto

Pedido por el usuario, con los álbumes ya hechos: «si bien existe la función de
álbumes, requiero que mejor exista la función de workspace que me permita
trabajar bajo un espacio de trabajo para ver solo los items que tengo sobre mi
espacio de trabajo. También requiero una vista combinada de todos los workspaces
como lo que se tiene actual en biblioteca; sin embargo, también tener la
visualización segregada por workspace».

El álbum (HU-31, ADR implícito en `schema.rs` v3) agrupaba **después**: se
capturaba, se marcaba, se metía. Una captura podía estar en varios, y mirar un
álbum era aplicar un filtro. Eso resuelve «ver solo las de un proyecto» cuando
las capturas ya existen. Lo que no resuelve es *trabajar en* un proyecto: cada
captura nueva había que archivarla a mano, y entre tanto caía mezclada con todo.

Lo que se pide son tres cosas, y la primera cambia el modelo:

1. **Trabajar dentro** de un espacio: lo que se capture cae ahí solo, y la
   galería enseña solo eso.
2. Una **vista combinada**: la biblioteca entera, como hasta ahora.
3. Una **vista segregada**: la biblioteca entera, separada por espacio.

## Decisión

### Un espacio es un sitio, y en un sitio se está en uno solo

Una captura pertenece a **un** espacio o a ninguno. Es una columna de la
captura (`workspace_id`), no una tabla intermedia. Con el álbum la pregunta era
«¿en qué listas está apuntada?»; con el espacio es «¿dónde se archivó?», y a eso
hay una sola respuesta.

Se consideró conservar el muchos-a-muchos y añadirle encima el espacio activo.
Habría evitado la migración de datos, pero dejaría la vista segregada enseñando
la misma captura en dos secciones, y «mover a» siendo en realidad «añadir a».
Un espacio en el que se puede estar en dos sitios a la vez no es un espacio.

### Hay un espacio activo, y vive en la biblioteca

El activo es una columna `active` en la tabla de espacios, con un índice único
parcial que impide dos a la vez. **No va en la configuración**: es un
identificador de *esta* biblioteca, y un `config.json` apuntando al espacio 3
seguiría apuntando a algo aunque el índice se reiniciara o se restaurara de una
copia.

Sobrevive a cerrar Snat. Quien estaba trabajando en «Rimac» al salir sigue en
«Rimac» al volver; el selector de la cabecera lo enseña.

### Lo que entra mientras se trabaja en un espacio, entra en el espacio

Lo decide `Library::record`, no quien llama. Entran capturas por tres caminos
—la captura de pantalla, la importación de imágenes y la imagen de código— y la
regla es una. Con cada camino decidiéndolo por su cuenta, uno se olvidaría y el
usuario vería que «las que arrastro no caen en mi espacio».

Volver a guardar sobre la misma ruta —regenerar una imagen de código, reindexar
el archivo— **no** cambia el espacio: la ficha es la misma y se archivó donde se
archivó. Activar un espacio tampoco mueve lo anterior: dice dónde va lo
siguiente.

### Tres vistas, y cuál se usa lo decide el espacio

- **Este espacio**: solo lo del activo. Existe solo cuando hay uno.
- **Todo**: la biblioteca entera por fecha, lo que había.
- **Por espacio**: una sección por espacio, cada una con su paginación, y las
  que no están en ninguno al final bajo «Sin espacio».

Sin elección del usuario, la vista la pone el espacio: activar uno abre «Este
espacio», desactivarlo vuelve a «Todo». Y al cambiar de espacio se vuelve a esa
decisión automática, porque quien activa un espacio quiere ver ese espacio.

Son tres botones fijos y no un desplegable: son tres y no van a crecer. Es una
elección de **cómo** mirar; **qué** espacio se mira lo decide el selector de la
cabecera, que es el mismo que decide dónde caen las capturas.

### El selector va en la cabecera, no en la biblioteca

El espacio activo manda sobre lo que pase en cualquier pestaña —capturar,
dibujar código, un atajo global, la bandeja—. Un control que cambia dónde cae
una captura hecha con `Ctrl+Alt+5` no puede estar escondido en la tercera
pestaña.

### Crear un espacio es ponerse a trabajar en él

Al revés que con el álbum, que se creaba sin abrirse (se probó abrirlo y la
galería quedaba vacía justo cuando había que llenarla). Un álbum se llenaba a
mano; un espacio se abre para capturar dentro, y lo primero que quiere quien lo
crea es que lo siguiente caiga ahí. La galería vacía que resulta lo dice, y dice
cómo traer lo anterior: «Todo», marcar, «Mover a…».

La biblioteca, en cambio, sigue teniendo crear y activar como dos operaciones:
encadenarlas es decisión de la interfaz.

### Migración: v8 convierte los álbumes en espacios

Cada álbum pasa a ser un espacio con **el mismo identificador**, nombre y fecha.
Cada captura se queda en el **primer** álbum en que la metieron (`MIN(album_id)`):
con el modelo nuevo no puede estar en dos, y el primero es el proyecto al que se
archivó originalmente. Las demás pertenencias se pierden, a sabiendas, y se dice
en el registro de cambios. Ningún espacio queda activo tras migrar: migrar no se
pone a trabajar en ningún sitio por cuenta del usuario.

Borrar un espacio deja sus capturas sin espacio (`ON DELETE SET NULL`), igual
que borrar un álbum las soltaba: cerrar un trabajo no es tirar sus imágenes.

### El MCP gana una herramienta de solo lectura

`listar_espacios` dice qué espacios hay, cuántas capturas tiene cada uno y cuál
está activo; `buscar_capturas` acepta `espacio` y `sin_espacio`. Siguen sin
escribir nada: el agente puede saber dónde está trabajando el usuario, no
cambiarlo.

## Consecuencias

- Las capturas que estaban en varios álbumes quedan en uno. Es la pérdida de
  información de esta migración, y es deliberada.
- La barra de la biblioteca pierde el desplegable de álbumes y gana la fila de
  vistas; «Sacar del álbum» pasa a ser la opción «Sin espacio» de «Mover a…».
- `Capture` lleva su espacio (`workspace`), así que la ficha de detalle puede
  decir dónde está sin otra consulta.
- La prueba de uso de la HU-31 se reescribe sobre el flujo nuevo: crear, ver
  vacío, ir a «Todo», mover, ver uno en «Este espacio», ver la sección en «Por
  espacio», borrar.
