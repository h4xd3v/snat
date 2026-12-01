# Incidencia 0009 — Dos capturas en el mismo segundo se pisaban

- **Abierta:** 2026-11-21
- **Estado:** cerrada
- **Reportado por:** una batería de pruebas externa sobre el servidor MCP
  (`RESUMEN-CONSOLIDADO.md`, hallazgo P0): «dos capturas en el mismo segundo
  devuelven la misma ruta y la segunda sobrescribe a la primera sin aviso.
  Pantalla completa (560 KB) reemplazada por región 1x1 (73 bytes)». Lo
  reprodujeron dos agentes por separado.

## La causa

La plantilla de nombre de fábrica es `Snat_{yyyy}-{MM}-{dd}_{HH}-{mm}-{ss}`:
va al segundo. `resolve_path` la expande y devuelve la ruta sin mirar si ya hay
algo ahí, y `save_to` escribe encima. Dos capturas dentro del mismo segundo
—un agente por MCP las hace sin despeinarse; una persona con el atajo también
puede— daban la misma ruta, y la segunda pisaba a la primera.

No era solo del MCP. La aplicación usaba la misma función para guardar, y las
imágenes de código y las grabaciones también: en todos los caminos el archivo
anterior desaparecía sin que nada lo dijera.

## El arreglo

Una función en el núcleo, `paths::unique_path`, que mira el disco y, si la ruta
pedida está ocupada, devuelve la siguiente libre con ` (2)`, ` (3)`… antes de la
extensión, como hace el Explorador de Windows al pegar dos veces el mismo
archivo. `OutputConfig::free_path` la envuelve para las capturas, y la usan los
cuatro sitios que escriben: la entrega de la aplicación, el MCP, las imágenes de
código y el arranque de una grabación.

`resolve_path` se queda como estaba —determinista, sin tocar el disco— porque es
lo que prueban los tests de la plantilla. La regla es: **quien calcula un nombre
usa `resolve_path`; quien va a escribir usa `free_path`.**

## Lo que no se tocó

La plantilla. Es del usuario, y meterle milisegundos solo haría el choque más
raro, no imposible. Y el nombre con ` (2)` dice lo que pasó —hubo otra en el
mismo segundo— en vez de esconderlo detrás de tres decimales.

## Lo demás que trajo la misma batería

Se arregló en la misma tanda, en el servidor MCP:

- `arguments` que no eran un objeto se tomaban como `{}` y **capturaban la
  pantalla** con los valores por defecto. Ahora es un error de protocolo
  (`-32602`) antes de llegar a ninguna herramienta.
- Los filtros ilegibles de `buscar_capturas` —`desde: "ayer"`, `limite: -5`,
  `espacio: "x"`— se ignoraban y devolvían la biblioteca entera como si
  hubieran filtrado. Ahora cada herramienta declara qué argumentos admite y de
  qué tipo, y lo que no encaja vuelve con `isError` diciendo qué vale. Una
  propiedad desconocida también.
- Un lote JSON-RPC o un valor que no fuera un objeto no recibía respuesta y el
  cliente se quedaba esperando. Ahora recibe `-32600`.
- `total_en_la_biblioteca` era el total del índice, no de la búsqueda: una
  búsqueda sin resultados seguía diciendo 887 y el modelo pasaba página sobre la
  nada. Ahora hay `coincidencias` y `hay_mas`, y `Library::count_matching`
  detrás.
- Una línea que no era UTF-8 válido cerraba el servidor. Ahora se contesta con
  un error y se sigue; y una línea sin fin ya no se come la memoria: hay tope.
- `extraer_texto` leía rutas de red y daba errores distintos según existiera el
  archivo o no. Ahora solo rutas locales de imagen, y el mismo error en los dos
  casos.
- El error de una región fuera del escritorio enseñaba el `Debug` de Rust.
- `limite: 0` devolvía 60 en vez de 20: ahora es un error, como cualquier valor
  fuera de 1 a 200. `ancho_maximo` pasa a llamarse `lado_maximo`, que es lo que
  es; el nombre antiguo se sigue aceptando.
- El `initialize` lleva `instructions` con el flujo y la advertencia de
  privacidad, y cada herramienta lleva `title`, `annotations` y un esquema con
  `default`, `minimum`/`maximum`, `format` y `additionalProperties: false`.
