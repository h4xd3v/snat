# ADR 0003 — El editor dibuja en el lienzo y exporta los píxeles

- **Fecha:** 2026-08-21
- **Estado:** aceptado
- **Fase:** 2 (HU-15)

## Contexto

El editor de anotaciones vive en el WebView, sobre Konva.js, tal y como fija el
plan. El usuario dibuja flechas, cajas y notas sobre la captura y al final quiere
un archivo o una imagen en el portapapeles.

Eso choca de frente con una regla que Snat venía respetando: **las imágenes no
viajan por IPC**. Una captura 4K son unos 30 MB en crudo, y mandarla codificada
en base64 por el puente bloquea el WebView; por eso las capturas se escriben en
`%TEMP%\snat` y al frontend solo le llega la ruta (ver `src-tauri/src/preview.rs`).

Al exportar el problema es el contrario: los píxeles anotados **solo existen
dentro del lienzo del navegador**. Rust no los ha visto nunca.

## Decisión

El lienzo aplana la imagen y **manda los bytes del PNG a Rust** por el cuerpo
binario de la petición (`InvokeBody::Raw`). Rust los vuelve a convertir en una
`Screenshot` y los entrega por el mismo camino que una captura recién tomada:
misma conversión de formato, mismo nombre de archivo, mismo portapapeles.

Los destinos —guardar, copiar— van en cabeceras de la petición, porque una
petición con cuerpo crudo no admite además argumentos con nombre.

El modelo del documento (`ui/src/lib/editor/model.ts`) es aparte del lienzo:
estructuras inmutables y funciones puras, sin Konva ni DOM.

## Alternativas descartadas

- **Mandar solo las anotaciones en JSON y redibujarlas en Rust.** Habría
  respetado la regla anterior, y las anotaciones son diminutas comparadas con la
  imagen. Se descarta porque obliga a mantener **dos motores de dibujo**: el del
  lienzo, que produce lo que el usuario ve mientras edita, y el de Rust, que
  produce el archivo. Cualquier diferencia entre ellos —una tipografía que no es
  la misma, otro antialias, una punta de flecha de otra proporción— haría que el
  archivo no fuese lo que el usuario vio. En una herramienta de captura, eso no
  es un detalle estético: es el fallo más grave posible.
- **Base64 por el puente.** Multiplica el tamaño por cuatro y pasa por el
  serializador JSON. El cuerpo crudo transfiere los mismos bytes sin inflarlos.
- **Un array JSON de números.** Peor todavía: unos diez bytes de texto por cada
  byte de imagen.
- **Escribir el archivo desde el WebView.** Obligaría a dar acceso al sistema de
  archivos al frontend, que es justo lo que la arquitectura evita.

## Consecuencias

**A favor.** Un solo motor de dibujo, así que lo exportado es exactamente lo que
se vio. La entrega reutiliza `flow::deliver` entera, sin código nuevo para
guardar, nombrar o copiar.

**En contra.** La regla «las imágenes no viajan por IPC» pasa a tener una
excepción, que hay que conocer para no tomarla como precedente: vale para una
exportación puntual que el usuario pide, no para el flujo de cada captura.

**Riesgo cubierto.** La vista previa se sirve desde otro origen (`asset:`), y
dibujarla en un lienzo lo contaminaría, con lo que `toBlob` fallaría al exportar.
La imagen se pide con `crossOrigin = "anonymous"`, que el protocolo de Tauri
admite porque devuelve la cabecera CORS correspondiente.

**Límite conocido.** El tamaño del cuerpo se topa en 64 MB. Está muy por encima
de cualquier captura real y solo existe para que una petición corrupta falle con
un mensaje en vez de agotar la memoria.

## Lo que queda fuera de esta decisión

El editor de la Fase 2 arranca con las formas de HU-15. Los tiradores de
redimensión solo se ofrecen en rectángulo y elipse; un segmento se redimensiona
moviendo sus extremos, que es otra interacción, y el cuerpo del texto se elige en
la barra para que sea un número redondo. El resto de la fase —sellos, difuminado,
recorte, capas combinadas, PDF— se apoyará sobre este mismo modelo.
