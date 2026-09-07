# ADR 0018 — La edición se guarda también como imagen, para poder copiarla desde fuera del editor

- **Fecha:** 2026-09-07
- **Estado:** aceptado
- **Fase:** 2 (HU-34, HU-35)

## Contexto

Pedido por el usuario: donde haya un «Copiar» tiene que haber dos, **copiar
original** y **copiar editado**. Y, aparte, que cerrar el editor no lo devuelva
a la pestaña principal sino a la sección desde la que lo abrió.

Lo primero choca con una decisión anterior. Desde la HU-15 editar no toca el
archivo: lo dibujado se guarda como documento del editor en la biblioteca y la
imagen sigue siendo la original. Eso dio integridad y poder volver atrás, pero
dejó una consecuencia: **fuera del editor no existe ninguna imagen editada**. La
galería tiene el documento y no sabe dibujarlo; solo el lienzo del editor sabe.

Y [`src-tauri/src/export.rs`](../../src-tauri/src/export.rs) explica por qué no
se quiere que Rust aprenda: dos motores de dibujo —el del lienzo y uno en Rust—
acabarían discrepando en una tipografía o en la punta de una flecha, y en una
herramienta de captura que el archivo no sea lo que el usuario vio es un fallo
grave.

## Decisión

### La imagen editada la manda el editor al guardar, y se guarda junto al documento

Al pulsar **Guardar edición**, el editor manda dos cosas: el documento, como
hasta ahora, y justo después el PNG ya aplanado de lo que se ve en el lienzo. El
PNG va a `%APPDATA%\snat\editadas\<id>.png` y su ruta queda en una columna nueva
de la ficha, `edited` (migración v6 de la biblioteca).

Es una **copia derivada**, como la miniatura: no sustituye al documento, que
sigue siendo lo que se reabre y la verdad de la edición. Por eso:

- se escribe **después** del documento: si fallara, la edición sigue guardada y
  solo falta poder copiarla desde la galería, que es lo que dice el error;
- **volver al original** la borra a la vez que el documento, y quitar la captura
  de la biblioteca también;
- guardar otra vez **sobrescribe** la anterior: una captura tiene a lo sumo una
  versión editada, la última guardada;
- no lleva marca de agua. El lienzo no la pinta —es una capa HTML sobre el
  escenario— y se compone al copiar, igual que con el original, para que las
  dos versiones salgan de Snat con la misma marca.

Con esto el único motor de dibujo sigue siendo el lienzo, y la imagen que se
copia desde la galería es píxel a píxel la que el usuario vio al guardar.

### Las tres pantallas copian resolviendo en la biblioteca

«Copiar original» y «Copiar editado» son dos comandos que reciben el
identificador de la captura y leen ellos la ficha: qué archivo, si la marca ya
va dentro, si hay imagen editada. El editor, la galería y la vista de resultado
llaman a lo mismo, así que no pueden copiar cosas distintas. La excepción es una
captura sin ficha —guardado automático apagado—, donde el editor y el resultado
copian la vista previa, que es lo único que hay.

En el editor, «Copiar editado» copia **lo que se ve ahora** en el lienzo, no la
última guardada: quien está editando quiere pegar lo que tiene delante.

### La versión editada se ofrece solo cuando existe, y una vieja dice cómo obtenerla

Las ediciones guardadas antes de esta decisión tienen documento y no imagen. En
la galería el botón sale, deshabilitado, con el remedio en el título: abrir con
«Anotar» y pulsar «Guardar edición». Esconderlo dejaría al usuario buscando algo
que la galería promete; ofrecerlo y fallar sería peor.

### Cerrar el editor vuelve donde se estaba (HU-35)

Había dos causas, y ninguna era un salto deliberado a la portada:

1. El editor **sustituía** toda la ventana. Al cerrarlo, la galería se volvía a
   montar de cero: sin la captura abierta, sin la búsqueda, arriba del todo.
2. **Guardar** del editor exporta un archivo nuevo, y el backend lo anuncia con
   el mismo evento que una captura hecha desde la bandeja. La ventana atendía
   ese evento cambiando a «Capturar», que es lo correcto para una captura de
   atajo y no para una exportación desde la galería.

Ahora las vistas de debajo se **ocultan sin desmontarse** mientras el editor está
delante, y el evento de captura respeta la pestaña mientras el editor está
abierto. Al cerrarlo, la galería relee para reflejar lo guardado y el usuario
está donde estaba.

## Consecuencias

- La biblioteca sube a la versión 6 de esquema. Las anteriores migran sin perder
  nada; las ediciones viejas quedan sin imagen hasta que se vuelvan a guardar.
- Guardar una edición cuesta ahora una rasterización más y un PNG en disco. Es
  el mismo trabajo que exportar, y solo ocurre al guardar.
- `%APPDATA%\snat\editadas` es caché derivada: borrarla no rompe nada, solo deja
  «Copiar editado» deshabilitado hasta volver a guardar.
