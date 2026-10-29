# ADR 0020 — Snat se deja usar por un agente, en solo lectura y sin ventana

- **Fecha:** 2026-10-22
- **Estado:** aceptado
- **Fase:** 5 (HU-40)

## Contexto

Pedido por el usuario: «¿se puede conectar Snat a través de un MCP para que lo
pueda utilizar un agente?». Y, al decidir el alcance: la lista corta, **solo
lectura y capturar**.

MCP es un protocolo para que un modelo llame a herramientas de fuera. Lo que
había que decidir no era si se puede —se puede—, sino **por dónde entra**, y en
Snat hay tres puertas posibles:

1. **Por la ventana.** La aplicación tiene ya un WebView con depuración remota
   (lo usa `tools/pruebas-de-uso.mjs`) y comandos de Tauri detrás. Se llega a
   todo, incluido lo que dibuja el lienzo. Pero exige Snat abierto, y convierte
   un arnés de pruebas en una interfaz pública.
2. **Por los crates.** `snat-core`, `snat-capture`, `snat-library` y `snat-ocr`
   **no dependen de Tauri**: son bibliotecas de Rust normales. Un binario que
   las enlaza hace capturas y consultas sin que exista ninguna ventana.
3. **Las dos.** Lo de dentro por los crates, lo que dibuja delegado a la ventana
   cuando esté abierta.

## Decisión

### La puerta son los crates: un binario aparte, sin ventana

`crates/snat-mcp` enlaza los mismos crates que la aplicación y habla MCP por la
entrada y la salida estándar. Lo arranca el cliente que lo use; no hay servicio
que dejar corriendo ni puerto que abrir, que es la diferencia práctica entre
«una herramienta que uso» y «una cosa escuchando en mi equipo».

Funciona con Snat cerrado y con Snat abierto.

### Cinco herramientas, y ninguna escribe en la biblioteca

`listar_monitores`, `listar_ventanas`, `capturar`, `buscar_capturas` y
`extraer_texto`.

Que no escriban no es una promesa: el índice se abre con
[`Library::open_read_only`](../../crates/snat-library/src/lib.rs), una conexión
que **SQLite** rechaza para cualquier escritura, y el esquema se comprueba en
vez de migrarse. Esto último importa más de lo que parece: migrar desde un
binario más nuevo dejaría el archivo en una versión que el Snat instalado
rechaza abrir, y el usuario se encontraría la galería vacía por haber dejado que
un agente leyera su biblioteca.

Capturar sí escribe un archivo —eso es capturar— en la carpeta de capturas del
usuario, con su plantilla de nombre y su formato. Lo que no hace es anotarlo en
el índice; lo recogerá el escaneo de carpeta (HU-25).

### Lo que no se expone, y por qué no es pereza

- **Elegir** una región o una ventana a mano: eso es el overlay, y el overlay es
  interfaz. Por coordenadas y por identificador sí se puede.
- **Dibujar** anotaciones o imágenes de código: las dibuja el lienzo del WebView.
  Hay un solo motor de dibujo a propósito ([`export.rs`](../../src-tauri/src/export.rs)):
  con dos, el archivo dejaría de ser lo que el usuario vio.

Queda una puerta entreabierta para el futuro, que conviene anotar porque no es
obvia: una edición de Snat **es un documento JSON**, no una imagen, así que un
agente podría preparar anotaciones sin dibujar nada y que aparezcan al abrir esa
captura en el editor. Eso sí sería escribir en la biblioteca, y hoy el acuerdo
es que no escribe.

### El protocolo, escrito a mano

Hay SDK oficial de Rust, y traerlo significaba traer un runtime asíncrono entero
para un bucle que lee una línea y escribe otra. Un servidor de solo herramientas
habla cinco mensajes —`initialize`, la notificación de arranque, `tools/list`,
`tools/call` y `ping`—, y eso cabe en un archivo de doscientas líneas que se
prueba sin levantar nada.

El precio está asumido y escrito: si el protocolo crece, esto se actualiza a
mano. Por eso [`protocolo.rs`](../../crates/snat-mcp/src/protocolo.rs) no sabe
qué hace ninguna herramienta: cambiar de protocolo —o pasarse al SDK el día que
compense— es cambiar un archivo.

Dos detalles del protocolo que es fácil hacer mal y que están probados: una
notificación —mensaje sin `id`— **no se contesta**, y el fallo de una herramienta
vuelve como resultado con `isError`, no como error de JSON-RPC. Lo segundo es lo
que permite al agente leer el motivo y probar otra cosa en vez de quedarse sin
sesión.

### El escalado se declara al arrancar

La ventana de Snat hereda de Tauri la declaración de que entiende de escalado;
un binario suelto, no. Sin declararla, Windows le enseña una pantalla virtual
reducida y sus capturas saldrían más pequeñas que las de la aplicación sobre el
mismo monitor. Se declara en [`snat_capture::dpi`](../../crates/snat-capture/src/dpi.rs),
que es donde vive lo de capturar, y no en cada binario que lo necesite.

## Consecuencias

- **Esto le da a un agente la capacidad de ver la pantalla.** Lo que haya
  delante —un correo, una contraseña a medio escribir— acaba en el modelo que lo
  pidió, y la herramienta no puede distinguir lo sensible de lo que no. Por eso:
  la decisión de enchufarlo es del usuario, cada captura queda anotada en el
  registro, y la imagen solo viaja dentro de la respuesta si se pide
  (`devolver_imagen`); por defecto solo va la ruta.
- La imagen incrustada se reduce a 1280 px de lado. Una captura 4K en base64 son
  varios megas de texto metidos en la conversación del agente, y para leer una
  interfaz no hacen falta. El original queda en disco.
- `snat-library` gana dos funciones públicas (`open_read_only` y su variante por
  defecto) y `snat-capture` un módulo (`dpi`). Las dos son útiles fuera de este
  servidor: cualquier binario que consulte o capture sin ventana las necesita.
- El binario **no entra en el instalador**: se compila aparte y se apunta desde
  la configuración del cliente MCP. Meterlo en el paquete es un cambio pequeño
  si algún día se quiere que se instale junto a la aplicación.
