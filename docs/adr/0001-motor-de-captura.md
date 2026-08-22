# ADR 0001 — Dos motores de captura: `xcap` para imagen, `windows-capture` para vídeo

- **Fecha:** 2026-07-29
- **Estado:** aceptado
- **Fase:** 0

## Contexto

El plan deja abierta la elección entre `windows-capture` y `xcap` para el motor
de captura. Ambos envuelven [Windows Graphics Capture][wgc], la API que Microsoft
recomienda desde Windows 10 1803 y la única que funciona con ventanas aceleradas
por hardware, UWP y contenido protegido por DWM.

Al revisar el código de ambos crates aparecen dos formas distintas:

- **`windows-capture` 2.0** expone una sesión continua: se implementa el trait
  `GraphicsCaptureApiHandler` y se recibe un `on_frame_arrival` por cada
  fotograma, con encoder de vídeo incluido. Está construido para grabar.
- **`xcap` 0.9** expone `Monitor::capture_image()` y `capture_region()`, que
  abren una sesión, toman un fotograma y la cierran. Está construido para
  capturar imágenes fijas.

## Decisión

Usar **`xcap` para las Fases 1–3** (captura de imagen) y **`windows-capture`
para la Fase 4** (grabación de vídeo). Ambos conviven en el workspace sin
conflicto: comparten `windows` 0.62 como dependencia transitiva.

La feature `wgc` de `xcap` es **obligatoria** y así queda declarada en el
`Cargo.toml` del workspace. Sin ella, `xcap` cae silenciosamente a GDI/BitBlt,
que devuelve negro en ventanas aceleradas por hardware — exactamente el fallo
que la mayoría de los usuarios reportaría como «Snat no captura mi navegador».

Ningún tipo de estos crates cruza la frontera de `snat-capture`: el resto del
proyecto ve `Screenshot`, `MonitorInfo` y `Rect`. Cambiar de backend, o mover
también la imagen fija a `windows-capture` más adelante, no toca a nadie más.

## Consecuencias

**A favor.** Una sola llamada por captura, sin montar y desmontar un handler de
streaming. `xcap` ya resuelve el recorte de región y la corrección de DPI por
ventana, que en crudo son bastante código de COM.

**En contra.** Dos dependencias donde podría haber una, y dos superficies de API
que mantener al día.

**Limitaciones que esto nos impone y hay que resolver en Fase 1:**

1. **El cursor nunca sale.** ✅ *Resuelto en la Fase 1.* La ruta WGC de `xcap`
   llama a `SetIsCursorCaptureEnabled(false)` sin ofrecer alternativa, así que
   `snat_capture::cursor` lee el puntero aparte con `GetCursorInfo` y lo compone
   sobre la imagen ya capturada cuando `capture.includeCursor` está activo.

   Se descartó el `DrawIconEx` que preveía esta decisión: dibujar el icono sobre
   un DIB con `DI_NORMAL` mezcla el cursor contra el fondo del propio DIB y
   pierde el canal alfa de los cursores de 32 bits, que son la mayoría. En su
   lugar se leen los dos mapas de bits del icono con `GetDIBits` y se componen a
   mano, lo que además deja la lógica de decodificación en funciones puras que
   se pueden probar sin pantalla.
2. **Borde amarillo en Windows 10 antiguo.** `SetIsBorderRequired(false)` no
   existe antes de 20H1; ahí la captura llevará el borde de WGC. `xcap` lo
   intenta y lo ignora si falla, que es el comportamiento correcto.

   *Confirmado y peor de lo previsto en la Fase 4:* la máquina de desarrollo
   (10.0.19043) también lo rechaza, y por la ruta de `windows-capture` el
   rechazo no es un aviso sino un fallo de la sesión entera. El grabador lo
   intenta y reintenta sin la opción; ver [ADR 0004](0004-grabacion-de-pantalla.md).
3. **Captura de ventana pendiente de evaluar.** HU-03 usará `xcap::Window`, cuyo
   manejo de DPI por ventana todavía no hemos verificado en multi-monitor con
   escalados distintos.

## Alternativas descartadas

- **DXGI Desktop Duplication en crudo.** Más rápido para vídeo, pero no captura
  ventanas individuales ni respeta el aislamiento de sesión; además es bastante
  código `unsafe` de COM para el mismo resultado en imagen fija.
- **GDI `BitBlt`.** Funciona en todo Windows y es trivial, pero falla justo con
  lo que la gente captura: navegadores, reproductores y aplicaciones UWP.
- **Solo `windows-capture`.** Viable, pero obliga a montar un handler de
  streaming y esperar un fotograma para cada captura fija. Se reevaluará en la
  Fase 4, cuando el crate ya esté integrado por el grabador.

  *Reevaluado en la Fase 4:* se mantienen los dos. `windows-capture` entró para
  el vídeo —`xcap` da 13 fps montando y desmontando la sesión en cada llamada—
  pero para imagen fija sigue ganando la llamada única. Los detalles están en
  [ADR 0004](0004-grabacion-de-pantalla.md).

[wgc]: https://learn.microsoft.com/windows/uwp/audio-video-camera/screen-capture
