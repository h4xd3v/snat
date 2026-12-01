# Snat — Plan de Trabajo

**Herramienta de captura y grabación de pantalla para Windows, escrita en Rust**

| | |
|---|---|
| **Producto** | Snat |
| **Plataforma** | Windows 10 / 11 (x64) |
| **Lenguaje** | Rust (backend/motor) + TypeScript (UI del editor vía Tauri) |
| **Equipo** | 1 desarrollador |
| **Alcance** | 38 historias de usuario (HU-01 a HU-38); HU-31 a HU-38 pedidas después del cierre inicial |
| **Duración estimada** | ~12 meses hasta v1.0 (MVP usable en el mes 3) |

---

## 1. Identidad visual

- **Logo:** una "S" en tono rojizo — se recomienda **#E63946** (rojo carmín, moderno y legible) — sobre **fondo azul muy oscuro #0D1B2A** (navy casi negro). El azul oscuro es más armonioso que el negro puro: el contraste rojo/navy es cálido-frío y se siente menos agresivo que rojo/negro, además de funcionar mejor en modo claro y oscuro. Mantener una variante sobre negro #0B0B0D para el icono de la bandeja del sistema.
- **Tipografía:** **Inter** (UI) y su variante SemiBold para el logotipo — sencilla, limpia, open source y excelente en pantallas. Alternativa: Manrope.
- **Paleta base:** rojo #E63946 (acción/marca), navy #0D1B2A (fondo), gris azulado #8D99AE (texto secundario), blanco #F1FAEE (texto principal en oscuro).
- Entregables de esta sección: icono .ico multiresolución (16–256 px), logo SVG, splash y guía mínima de estilo (1 página).

---

## 2. Arquitectura y stack técnico

**Estructura del repositorio (Cargo workspace):**

```
snat/
├── crates/
│   ├── snat-capture/    # Motor de captura (pantalla, ventana, región, scroll)
│   ├── snat-record/     # Grabación de video/audio y encoding
│   ├── snat-ocr/        # OCR vía Windows.Media.Ocr
│   ├── snat-library/    # Biblioteca de capturas (SQLite, tags, favoritos)
│   └── snat-core/       # Tipos comunes, presets, config, exportación
├── src-tauri/           # App Tauri 2: comandos, tray, hotkeys, overlays
└── ui/                  # Frontend TS (editor canvas, biblioteca, ajustes)
```

**Dependencias clave:**

| Área | Crate / tecnología | Uso |
|---|---|---|
| API de Windows | `windows` (windows-rs, oficial de Microsoft) | Graphics Capture, DXGI, EnumWindows, UI Automation |
| Captura | `windows-capture` o `xcap` | Frames de pantalla/ventana |
| Shell de la app | **Tauri 2** (WebView2) | Ventanas, tray, editor con UI web |
| Hotkeys globales | `global-hotkey` | PrintScreen y atajos configurables |
| Portapapeles | `arboard` | Copiar imagen automáticamente (HU-30) |
| Imagen | `image`, `imageproc` | PNG/JPG, blur, recorte, rotación, stitching |
| Video/GIF | `ffmpeg-sidecar` (FFmpeg como binario acompañante) + `gif` | Encoding MP4, GIF, trim, video desde imágenes |
| Audio | `cpal` + loopback WASAPI (vía `windows`) | Micrófono y audio del sistema |
| Cámara web | `nokhwa` | Picture-in-picture |
| OCR | `Windows.Media.Ocr` (vía windows-rs) | Sin dependencias externas, multilenguaje |
| Persistencia | `rusqlite` + `serde`/`serde_json` | Biblioteca, tags, presets |
| Editor (frontend) | TypeScript + Svelte o React + **Konva.js** (canvas) | Anotaciones, formas, texto, sellos |

**Decisiones de diseño importantes:**

1. El motor de captura vive 100 % en Rust; la UI del editor vive en el WebView. La imagen viaja como archivo temporal o stream, nunca como base64 gigante por IPC.
2. Los overlays de selección de región y Screen Draw son ventanas Tauri sin bordes, transparentes, siempre-encima, a pantalla completa — no parte del editor.
3. FFmpeg se usa como *sidecar* (proceso externo) y no como librería enlazada: simplifica el build en Windows y las licencias.
4. Cada historia de usuario se implementa detrás de un comando Tauri (`#[tauri::command]`) para mantener el frontend delgado.

---

## 3. Fases del plan

> Estimaciones para 1 desarrollador a tiempo completo. Si es a tiempo parcial (por ejemplo 15 h/semana), multiplicar por ~2.5.

### Fase 0 — Fundaciones y branding (Semanas 1–3)

**Objetivo:** proyecto compilando, decisiones cerradas, identidad lista.

- Configurar workspace Cargo + Tauri 2 + frontend TS; CI en GitHub Actions (build + clippy + fmt + test en Windows).
- Prueba de concepto: capturar pantalla completa con Windows Graphics Capture y mostrarla en una ventana Tauri. **Esta PoC valida todo el stack; hacerla antes de escribir nada más.**
- Icono de bandeja del sistema (tray) con menú básico.
- Diseñar logo, icono .ico, paleta y tipografía (sección 1).
- Definir formato de configuración y presets (JSON en `%APPDATA%/snat`).

**Entregable:** app esqueleto que vive en el tray y hace una captura cruda.

### Fase 1 — MVP de captura de imagen (Semanas 4–10) · HU-01, 02, 03, 06, 07, 30

**Objetivo:** Snat ya es útil a diario y reemplaza la tecla PrintScreen.

- HU-01 Captura de pantalla completa (y de monitor específico en multi-monitor).
- HU-02 Overlay de selección de región: crosshair, lupa de precisión, dimensiones en vivo.
- HU-03 Captura de ventana: resaltado de ventana bajo el cursor (EnumWindows/DWM); captura de menús vía retraso.
- HU-06 Temporizador/retraso (1–60 s) con cuenta regresiva visible.
- HU-30 Copia automática al portapapeles + guardado automático en carpeta configurable (PNG/JPG).
- HU-32 Marca de agua con el logo del usuario: biblioteca de logos que se suben, se guardan
  y se borran, y un interruptor que deja la marca puesta en cada captura. Viene apagada:
  estampar el logo de alguien sin que lo haya pedido no es decisión del programa.
- HU-07 Presets: combinación guardada de tipo de captura + destino + formato + hotkey propia.
- Hotkeys globales configurables; captura del cursor opcional.

**Entregable:** v0.1 interna — capturar, copiar y guardar sin editor.

### Fase 2 — Editor y anotación (Semanas 11–20) · HU-15, 16, 17, 18, 21, 22, 29 (imagen)

**Objetivo:** el corazón de Snat: editor canvas no destructivo.

- Editor sobre Konva.js con capas de objetos (cada anotación es editable después).
- HU-15 Flechas, líneas, rectángulos, elipses, texto, callouts con estilos.
- HU-16 Sellos (stamps) y numeración automática de pasos (auto-incremento).
- HU-17 Blur/pixelado y redacción sólida de zonas sensibles (aplicado destructivamente al exportar).
- HU-18 Recortar, redimensionar, rotar, lienzo extendido.
- HU-22 Efectos: borde, sombra, esquinas redondeadas, resaltador, recorte con borde rasgado.
- HU-21 Combinar capturas: lienzo multi-imagen con alineación y guías.
- HU-29 (parcial) Exportar PNG, JPG, BMP, WebP y PDF de una imagen.
- Deshacer/rehacer ilimitado; guardar proyecto editable (formato propio `.snat` = JSON + PNGs en zip).
- HU-34 (añadida) Donde haya un «Copiar» hay dos: **Copiar original** —la captura tal como se
  tomó— y **Copiar editado** —con la edición guardada—, en el editor, la galería y la vista de
  resultado. Para que la versión editada exista fuera del editor, al guardar la edición se
  guarda también su imagen aplanada (ADR 0018).
- HU-35 (añadida) Cerrar o guardar en el editor devuelve a la sección desde la que se abrió,
  con la misma captura, búsqueda y desplazamiento, en vez de saltar a «Capturar».
- HU-36 (añadida) Ampliar la vista dentro del editor —Ctrl y rueda, botones, Ctrl+más/menos/0—
  para anotar con precisión; no cambia la imagen ni lo exportado.
- HU-37 (añadida) Caja de texto redimensionable: los tiradores laterales fijan el ancho y el
  texto se parte en líneas; las esquinas siguen escalando la letra.
- HU-38 (añadida) Lupa: encuadrar una zona pequeña y verla ampliada al lado, dentro de la
  imagen exportada; la copia se mueve y se estira, la zona de origen se queda.

**Entregable:** v0.3 — flujo captura → editar → exportar completo.

### Fase 3 — Biblioteca y productividad (Semanas 21–26) · HU-23, 24, 25, 26, 31

- HU-25 Biblioteca automática: toda captura se indexa en SQLite con fecha, aplicación de origen, dimensiones y miniatura; vista de galería con búsqueda y filtros.
- HU-26 Etiquetas y favoritos.
- HU-31 Espacios de trabajo y borrado en lote: trabajar dentro de un espacio con nombre
  —lo que se capture cae en él y la galería enseña solo lo suyo—, ver la biblioteca entera
  mezclada o segregada por espacio, y marcar varias a la vez para quitarlas del índice o
  borrarlas. **Hecha.** Nació como «álbumes» (agrupar a mano, después); se rehízo como
  espacios a petición del usuario. Ver ADR 0021.
- HU-23 OCR con `Windows.Media.Ocr`: botón "Grab Text" en el editor y búsqueda por texto dentro de la biblioteca (indexar el OCR de cada captura — diferenciador fuerte).
- HU-24 Plantillas: layouts prediseñados (guía paso a paso, comparación lado a lado, ficha con título) donde se arrastran capturas.

**Entregable:** v0.5 — primera versión pública (beta).

### Fase 4 — Video y GIF (Semanas 27–38) · HU-08, 09, 10, 11, 12, 13, 14

La fase de mayor riesgo técnico; se subdivide:

- **4a (sem. 27–30):** HU-08 grabación de pantalla/región a MP4 (H.264 vía FFmpeg sidecar), controles grabar/pausar/detener, contador y límite de FPS.
- **4b (sem. 31–33):** HU-10 audio de micrófono (cpal) + audio del sistema (WASAPI loopback), mezcla en FFmpeg. HU-09 webcam picture-in-picture con `nokhwa` (posición y tamaño configurables).
- **4c (sem. 34–36):** HU-12 editor de video simple: línea de tiempo, trim y corte de segmentos (sin re-encode cuando sea posible, con `-c copy`). HU-11 exportar selección como GIF optimizado (paleta adaptativa, dithering).
- **4d (sem. 37–38):** HU-13 Screen Draw: overlay transparente para dibujar en vivo durante la grabación (pincel, flechas, desvanecido automático). HU-14 video desde serie de imágenes con duración por slide y narración de micrófono.

**Entregable:** v0.8 — paridad con el núcleo de Snagit en video.

### Fase 5 — Capturas avanzadas e IA ligera (Semanas 39–46) · HU-04, 05, 19, 20

- HU-04 Scrolling capture: scroll programático (mensajes WM_MOUSEWHEEL / UI Automation) + captura por frames + *stitching* con detección de solapamiento (correlación de filas de píxeles con `imageproc`). Empezar por navegadores y documentos; es la HU más difícil del proyecto.
- HU-05 Captura panorámica: variante manual del stitching (el usuario desplaza, Snat une).
- HU-19 Simplify: detección de bloques (segmentación por color/bordes) y sustitución por rectángulos simplificados de la paleta.
- HU-20 Eliminar/reemplazar objetos: relleno por color dominante y clonado simple (inpainting básico; un modelo ONNX opcional puede quedar para v1.1).

**Entregable:** v0.9.

### Fase 6 — Compartir, pulido y lanzamiento (Semanas 47–52) · HU-27, 28, 29 (video)

- HU-29 Completar exportaciones: MP4, GIF, WebM; PDF multipágina.
- HU-27 Compartir: menú "Enviar a" con portapapeles, correo (mailto), carpeta, y destinos vía APIs (Slack webhook, Google Drive OAuth). Diseñar como sistema de *plugins* de destino para que la comunidad agregue más.
- HU-28 Enlace para compartir: integración con un servicio de subida configurable (S3/backblaze propio o servicios tipo Imgur para imágenes) que devuelve URL corta al portapapeles.
- Instalador (Inno Setup o MSIX), auto-actualización de Tauri, firma de código si hay presupuesto.
- Onboarding de primer uso, accesibilidad básica, telemetría *opt-in* o ninguna.
- QA final: matriz de pruebas en Windows 10/11, multi-monitor, escalados DPI 100–200 %.

**Entregable:** 🎉 **Snat v1.0**.

---

## 4. Cronograma resumido

| Fase | Semanas | Historias | Hito |
|---|---|---|---|
| 0 · Fundaciones | 1–3 | — | PoC de captura + branding |
| 1 · Captura de imagen | 4–10 | 1, 2, 3, 6, 7, 30 | v0.1 uso diario propio |
| 2 · Editor | 11–20 | 15–18, 21, 22, 29a | v0.3 flujo completo |
| 3 · Biblioteca + OCR | 21–26 | 23–26 | v0.5 beta pública |
| 4 · Video y GIF | 27–38 | 8–14 | v0.8 |
| 5 · Capturas avanzadas | 39–46 | 4, 5, 19, 20 | v0.9 |
| 6 · Compartir y release | 47–52 | 27, 28, 29b | **v1.0** |

---

## 5. Riesgos principales y mitigación

| Riesgo | Impacto | Mitigación |
|---|---|---|
| Curva de aprendizaje de windows-rs/COM | Retrasos en Fases 0–1 | PoC temprana; usar `windows-capture` en lugar de DXGI crudo |
| Scrolling capture inconsistente entre apps | HU-04 parcial | Limitar alcance v1.0 a navegadores/documentos; ofrecer modo panorámico manual como respaldo |
| Audio del sistema (WASAPI loopback) con drift A/V | Videos desincronizados | Timestamps de captura y mezcla en FFmpeg con `aresample=async` |
| Rendimiento del canvas con imágenes 4K | Editor lento | Konva con capas cacheadas; downscale de previsualización |
| Alcance demasiado grande para 1 persona | Burnout / abandono | Los hitos v0.1–v0.5 son productos útiles por sí mismos; cada fase termina en algo publicable |

---

## 6. Definición de "hecho" (DoD) por historia

Una HU se considera terminada cuando: funciona con multi-monitor y DPI ≥ 150 %, tiene hotkey/entrada de menú, no bloquea la UI (operaciones pesadas en hilos/tareas async), tiene manejo de errores visible para el usuario, y cuenta con al menos una prueba automatizada del núcleo en Rust más una prueba manual documentada.