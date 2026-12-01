"""Genera el libro de seguimiento de historias de usuario de Snat.

Se ejecuta con `python tools/seguimiento.py` y reescribe
`docs/seguimiento-hu.xlsx` a partir de los datos de este archivo.

# Por qué el origen es un script y no la hoja

Un `.xlsx` es un binario: en el repositorio no se puede leer un diff ni resolver
un conflicto. Teniendo el contenido aquí, el historial de git cuenta qué cambió
en cada historia, y la hoja pasa a ser lo que se entrega, no lo que se mantiene.

Para añadir una historia nueva basta con añadir su fila a `HISTORIAS` y volver a
ejecutar. La hoja también se puede editar a mano —tiene listas desplegables en
Estado y Pruebas—, pero entonces conviene reflejar el cambio aquí para que la
siguiente ejecución no lo pise.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from openpyxl import Workbook
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side
from openpyxl.utils import get_column_letter
from openpyxl.worksheet.datavalidation import DataValidation

# --- Paleta de la guía de estilo de Snat ---
ROJO = "E63946"
NAVY = "0D1B2A"
HUESO = "F1FAEE"
GRIS = "8D99AE"

VERDE_OK = "1B4332"
AMBAR = "6B4E00"

ESTADOS = ("Completada", "Parcial", "Pendiente")
PRUEBAS = ("Sí", "Parcial", "No", "—")


@dataclass(frozen=True)
class Historia:
    """Una fila del seguimiento."""

    codigo: str
    fase: str
    titulo: str
    descripcion: str
    criterios: str
    estado: str
    pruebas: str
    detalle_pruebas: str
    inicio: str
    cierre: str
    actualizado: str
    commit: str
    notas: str


# Criterio común a todas, tomado de la definición de hecho del plan.
DOD = (
    "Funciona con multi-monitor y escalado ≥150 %; no bloquea la interfaz; "
    "los errores se ven; hay prueba automatizada del núcleo."
)

HISTORIAS: list[Historia] = [
    Historia(
        "HU-01", "1 · Captura", "Captura de pantalla completa",
        "Capturar la pantalla entera, y un monitor concreto en multi-monitor. "
        "El puntero del ratón se incluye si el usuario lo pide.",
        "Captura el monitor primario y cualquier otro por su identificador; "
        "compone todos los monitores en una sola imagen; el puntero aparece "
        "solo si «Incluir el puntero» está activo.",
        "Completada", "Sí",
        "20 pruebas del compositor del puntero + verificación visual del sprite",
        "2026-08-21", "2026-08-21", "2026-08-21", "5dcdb41",
        "El puntero exigió leerlo aparte con GetCursorInfo: Windows Graphics "
        "Capture no lo dibuja.",
    ),
    Historia(
        "HU-02", "1 · Captura", "Captura de región",
        "Elegir una región arrastrando sobre un overlay a pantalla completa, "
        "con lupa de precisión y dimensiones en vivo.",
        "El overlay no sale en la imagen; el recorte coincide con lo encuadrado "
        "aunque el contenido cambie; Esc cancela; el overlay atiende el ratón "
        "hasta el último píxel de cada borde, y un arrastre que sale de la "
        "pantalla se cierra donde se suelta.",
        "Completada", "Sí", "Pruebas de recorte y geometría en snat-capture",
        "2026-08-21", "2026-08-21", "2026-10-06", "7b2816f",
        "El overlay congela el escritorio; el porqué está en el ADR 0002. "
        "Incidencia 0008 (2026-10-06): la sombra por defecto de Tauri dejaba "
        "un marco invisible en el lado izquierdo por el que el ratón se "
        "escapaba; se quitó la sombra y el arrastre captura el puntero.",
    ),
    Historia(
        "HU-03", "1 · Captura", "Captura de ventana",
        "Señalar una ventana y capturarla, con resaltado de la que está bajo el "
        "cursor.",
        "Enumera las ventanas visibles de delante hacia atrás; el resultado "
        "coincide con lo resaltado aunque la ventana se mueva o se cierre.",
        "Completada", "Sí", "Pruebas de enumeración y selección por punto",
        "2026-08-21", "2026-08-21", "2026-08-21", "7b2816f", "",
    ),
    Historia(
        "HU-04", "5 · Avanzadas", "Captura con desplazamiento",
        "Recorrer una ventana desplazándola y unir los fotogramas en una sola "
        "imagen de la página completa.",
        "Detecta la zona que se mueve y descarta el marco; los fotogramas se "
        "unen sin repetir ni perder filas; si la ventana no responde, devuelve "
        "lo visible en vez de fallar.",
        "Completada", "Sí",
        "32 pruebas del cosido, incluida la reconstrucción exacta de un "
        "documento troceado + verificación contra el Explorador real",
        "2026-08-21", "2026-08-21", "2026-08-21", "1a70c0d",
        "Límite conocido: los navegadores basados en Chromium no atienden la "
        "rueda sintética. Ver ADR 0005.",
    ),
    Historia(
        "HU-05", "5 · Avanzadas", "Captura panorámica manual",
        "El usuario desplaza a mano y Snat va capturando y uniendo. Es el "
        "respaldo para las aplicaciones que no responden a HU-04.",
        "Captura a petición o por temporizador; une con el mismo motor que "
        "HU-04; permite descartar el último fotograma.",
        "Completada", "Sí",
        "Pruebas del motor de cosido y del veto de «quitar el último» + "
        "panorámica real de una ventana de Chromium lanzada desde la interfaz "
        "(1091 × 2969 px sin repetir ni perder filas)",
        "2026-08-22", "2026-08-22", "2026-08-22", "48c4637",
        "Resuelve el límite de HU-04: aquí desplaza el usuario, así que "
        "funciona también en Chromium.",
    ),
    Historia(
        "HU-06", "1 · Captura", "Temporizador",
        "Retrasar la captura entre 1 y 60 segundos con cuenta regresiva "
        "visible, para poder abrir menús.",
        "Cuenta atrás en pantalla; se puede cancelar con Esc; el retraso se "
        "valida entre 0 y 60.",
        "Completada", "Sí", "Pruebas de validación y de cancelación",
        "2026-08-21", "2026-08-21", "2026-08-21", "7b2816f", "",
    ),
    Historia(
        "HU-07", "1 · Captura", "Presets",
        "Guardar combinaciones de tipo de captura, destino, formato y atajo "
        "propio.",
        "Un preset se valida antes de guardarse; su atajo puede sustituir al "
        "global; se ejecuta desde la bandeja sin abrir la ventana.",
        "Completada", "Sí", "11 pruebas de presets y atajos",
        "2026-08-21", "2026-08-21", "2026-08-21", "7b2816f", "",
    ),
    Historia(
        "HU-08", "4 · Vídeo", "Grabación de pantalla a MP4",
        "Grabar la pantalla a MP4 con H.264, con controles de grabar, pausar y "
        "detener, contador y límite de fotogramas.",
        "El archivo abre en cualquier reproductor; pausar recorta y no congela; "
        "el contador descuenta las pausas; los lados son pares.",
        "Completada", "Sí",
        "50 pruebas del reloj y los argumentos + 8 de extremo a extremo "
        "grabando de verdad y comprobando el MP4 con ffprobe",
        "2026-08-21", "2026-08-21", "2026-08-21", "2942241",
        "Arquitectura de tres hebras explicada en el ADR 0004.",
    ),
    Historia(
        "HU-09", "4 · Vídeo", "Cámara web superpuesta",
        "Mostrar la cámara en una esquina del vídeo, con posición y tamaño "
        "configurables.",
        "La cámara se compone sobre la grabación sin desincronizarse; se puede "
        "mover y cambiar de tamaño antes de empezar.",
        "Completada", "Parcial",
        "23 pruebas de la colocación y el dibujado + 5 de extremo a extremo "
        "grabando la pantalla de verdad con una fuente superpuesta y mirando los "
        "píxeles del MP4: el recuadro sale en la esquina pedida, mide 636 px "
        "sobre los 644 pedidos, el círculo no llena su cuadrado y sin cámara no "
        "aparece un solo píxel del color",
        "2026-08-25", "2026-08-25", "2026-08-25", "beee106",
        "Verificado todo salvo la entrega de fotogramas de una cámara real: en "
        "este equipo la webcam está registrada pero no conectada. La enumeración "
        "sí habla con Media Foundation. Ver ADR 0013.",
    ),
    Historia(
        "HU-10", "4 · Vídeo", "Audio de micrófono y del sistema",
        "Grabar el micrófono y el sonido del sistema, y mezclarlos en el vídeo.",
        "Las dos fuentes se pueden activar por separado; el audio no se "
        "desincroniza en grabaciones largas.",
        "Completada", "Sí",
        "24 pruebas del WAV, la conversión de muestras, el relleno de silencio y "
        "los argumentos de mezcla + 4 de extremo a extremo grabando de verdad y "
        "midiendo con ffprobe: en un minuto de grabación el vídeo dura 59,90 s y "
        "el audio 59,88; las dos fuentes juntas dan una sola pista mezclada; "
        "pausar cinco segundos deja 10,00 s de vídeo y 9,98 de audio",
        "2026-08-25", "2026-08-25", "2026-08-25", "0056618",
        "El sonido del sistema va por el modo escucha de WASAPI, no por un "
        "dispositivo: en este equipo no hay «Stereo Mix» y DirectShow no lo ve. "
        "Ver ADR 0012.",
    ),
    Historia(
        "HU-11", "4 · Vídeo", "Exportar a GIF",
        "Convertir una grabación, o un tramo de ella, en un GIF optimizado con "
        "paleta adaptativa.",
        "El GIF se reproduce en navegador y en chat; la paleta se calcula del "
        "propio vídeo; se puede acotar el tramo y la cadencia.",
        "Completada", "Sí",
        "24 pruebas de opciones y argumentos + 4 de extremo a extremo grabando "
        "y convirtiendo de verdad, más inspección visual del GIF",
        "2026-08-22", "2026-08-22", "2026-08-22", "(este commit)",
        "Paleta calculada del propio vídeo en una sola pasada. Un GIF pesa más "
        "que su MP4: por eso las opciones por defecto bajan cadencia y anchura.",
    ),
    Historia(
        "HU-12", "4 · Vídeo", "Editor de vídeo simple",
        "Línea de tiempo con recorte y eliminación de tramos, sin recodificar "
        "cuando se pueda.",
        "Recortar por los extremos no recodifica; los cortes interiores "
        "producen un archivo continuo.",
        "Completada", "Sí",
        "14 pruebas de los argumentos y la lista de concatenación + 4 de extremo "
        "a extremo recortando grabaciones reales y comprobándolas con ffprobe + "
        "verificación en la aplicación (pedido 10-20 s → 10,07 s; quitado 5-10 s "
        "de 14,9 s → 9,97 s continuos)",
        "2026-08-24", "2026-08-24", "2026-08-24", "221035e",
        "Copia los flujos sin recodificar; para que el corte sea preciso, la "
        "grabación pasa a escribir un fotograma clave cada dos segundos. "
        "Ver ADR 0010.",
    ),
    Historia(
        "HU-13", "4 · Vídeo", "Screen Draw",
        "Dibujar en vivo sobre la pantalla durante la grabación, con "
        "desvanecido automático.",
        "El trazo aparece en el vídeo; no bloquea el uso del resto del "
        "escritorio; se sale con Esc.",
        "Completada", "Sí",
        "8 pruebas del desvanecido + verificación en la aplicación: con el lápiz "
        "apagado el punto bajo el cursor lo recibe la ventana de debajo y no la "
        "del trazo, y encendido pasa a recibirlo ella; el trazo aparece en el MP4 "
        "(101 de 101 puntos de la recta) y se desvanece en los cuadros siguientes",
        "2026-08-24", "2026-08-24", "2026-08-24", "af9f7cf",
        "Dos ventanas: la del trazo deja pasar los clics salvo mientras se "
        "dibuja, y por eso los mandos van aparte. Ver ADR 0011.",
    ),
    Historia(
        "HU-14", "4 · Vídeo", "Vídeo desde una serie de imágenes",
        "Montar un vídeo a partir de varias capturas, con duración por imagen y "
        "narración de micrófono.",
        "Cada imagen dura lo indicado; la narración se graba sobre el montaje.",
        "Completada", "Sí",
        "21 pruebas del montaje y del encaje del sonido + 5 de extremo a extremo "
        "con FFmpeg: tres imágenes a 2 s dan 6,000 s exactos; narrando 3 s sobre "
        "un montaje de 9 el vídeo sigue durando 9,00 y la voz 8,98; volver a "
        "narrar deja una sola pista + verificación en la aplicación: cortando la "
        "narración en el segundo 1,73 de un montaje de 6, el archivo mide 6,000 s "
        "de imagen y 5,995 de voz",
        "2026-08-25", "2026-08-25", "2026-08-25", "5727342",
        "La voz se graba viendo el montaje dentro de la aplicación, para que caiga "
        "donde toca. El vídeo manda sobre la duración: callarse antes no recorta "
        "el montaje. Ver ADR 0012.",
    ),
    Historia(
        "HU-15", "2 · Editor", "Anotaciones: formas y texto",
        "Flechas, líneas, rectángulos, elipses y texto sobre la captura, con "
        "color y grosor, editables después de creadas.",
        "El editor enseña la ruta del archivo, seleccionable con el ratón y "
        "con un botón para copiarla; "
        "cada anotación se puede seleccionar, mover y borrar; deshacer y "
        "rehacer sin tope; lo exportado es exactamente lo que se ve.",
        "Completada", "Sí",
        "52 pruebas del modelo y del historial + camino de exportación "
        "comprobado en Rust",
        "2026-08-21", "2026-08-21", "2026-10-16", "943b707",
        "Decisión de exportar los píxeles y no las anotaciones: ADR 0003. "
        "Criterio añadido el 2026-10-16 a petición del usuario: la ruta del "
        "archivo no se podía resaltar para copiarla —la interfaz no se "
        "selecciona como una página web—; ahora el editor la enseña, es "
        "seleccionable y tiene botón de copiar.",
    ),
    Historia(
        "HU-16", "2 · Editor", "Sellos y numeración de pasos",
        "Marcas numeradas que se autoincrementan para montar guías paso a paso, "
        "y sellos gráficos reutilizables.",
        "Cada clic pone la marca siguiente; borrar una renumera las demás; "
        "deshacer devuelve la numeración anterior; hay cinco sellos: visto, "
        "aspa, aviso, estrella y peligro (calavera).",
        "Completada", "Sí",
        "15 pruebas de numeración y contraste + 7 de los sellos + verificación "
        "con el ratón (1,2,3,4 → borrar la 2 → 1,2,3) y colocando los cuatro "
        "sellos originales, comprobados en el PNG exportado",
        "2026-08-22", "2026-08-25", "2026-10-06", "ddaa482",
        "Los sellos se dibujan con trazos, así que valen a cualquier tamaño y "
        "toman el color de la barra. No entran en la numeración de los pasos. "
        "La calavera se añadió el 2026-10-06 a petición del usuario, como signo "
        "común de peligro; se dibuja con el contorno y tres huecos calados, "
        "igual que el aviso.",
    ),
    Historia(
        "HU-17", "2 · Editor", "Difuminar, pixelar y tapar",
        "Ocultar zonas sensibles de la captura antes de compartirla.",
        "Tapar garantiza que lo cubierto no se recupera; difuminar y pixelar "
        "avisan de que no lo garantizan; lo oculto lo está en el archivo "
        "exportado, no solo en pantalla.",
        "Completada", "Sí",
        "22 pruebas del modelo + verificación con el ratón sobre la imagen real",
        "2026-08-22", "2026-08-22", "2026-08-22", "7f40e7d",
        "Son tres tipos distintos y no una opción porque la diferencia es de "
        "seguridad, no de aspecto.",
    ),
    Historia(
        "HU-18", "2 · Editor", "Recortar, redimensionar, rotar",
        "Cambiar la imagen misma: quedarse con una parte, cambiar su tamaño, "
        "girarla o ampliar el lienzo.",
        "El recorte se deshace con Ctrl+Z; las anotaciones se desplazan con la "
        "imagen; recortar dos veces se compone bien.",
        "Completada", "Sí",
        "13 pruebas de recorte y composición + 15 de girar, redimensionar y "
        "ampliar el lienzo + verificación en la aplicación: girado, a la mitad y "
        "con margen, una captura de 2250 × 1280 exporta 880 × 1365",
        "2026-08-22", "2026-08-25", "2026-08-25", "179eb00",
        "Las tres transformaciones viven en el documento, así que se deshacen "
        "como el recorte y las anotaciones van con la imagen.",
    ),
    Historia(
        "HU-19", "5 · Avanzadas", "Simplify",
        "Detectar bloques de la interfaz y sustituirlos por rectángulos "
        "simplificados de la paleta.",
        "La versión simplificada conserva la estructura reconocible; se puede "
        "ajustar el nivel de simplificación.",
        "Completada", "Sí",
        "16 pruebas del detector de bloques y de los niveles + 6 del modelo del "
        "editor + verificación en la aplicación: captura → Simplificar → "
        "exportar, con los tres niveles (676 / 587 / 44 bloques)",
        "2026-08-22", "2026-08-22", "2026-08-22", "7bbc097",
        "Devuelve rectángulos editables, no píxeles. El fondo se busca dentro de "
        "cada ventana y no una sola vez; ver ADR 0006.",
    ),
    Historia(
        "HU-20", "5 · Avanzadas", "Eliminar o reemplazar objetos",
        "Quitar un elemento de la captura rellenando con el fondo dominante o "
        "clonando de al lado.",
        "El relleno no deja bordes evidentes en fondos planos.",
        "Completada", "Sí",
        "10 pruebas del relleno (fondo plano exacto, degradado continuado, "
        "bordes de la imagen, sin veteado) + 3 del modelo del editor + "
        "verificación en la aplicación: quitar y deshacer sobre una captura real",
        "2026-08-22", "2026-08-22", "2026-08-22", "61706e4",
        "Rellena por difusión desde los cuatro bordes, no por color dominante; "
        "ver ADR 0007. El modelo ONNX sigue siendo opcional para v1.1.",
    ),
    Historia(
        "HU-21", "2 · Editor", "Combinar capturas",
        "Lienzo con varias imágenes, alineación y guías.",
        "Las imágenes se colocan y alinean; el resultado se exporta como una.",
        "Completada", "Sí",
        "15 pruebas de la colocación (fila, columna, cuadrícula, alineación, "
        "hueco y margen) + verificación en la aplicación combinando dos capturas "
        "reales de distinto tamaño en una de 4330 × 1312 px",
        "2026-08-24", "2026-08-24", "2026-08-24", "a52148b",
        "La geometría va aparte del dibujo, así que se comprueba con números y "
        "no con imágenes. El resultado entra como una captura más.",
    ),
    Historia(
        "HU-22", "2 · Editor", "Efectos de imagen",
        "Borde, sombra, esquinas redondeadas, resaltador y recorte con borde "
        "rasgado.",
        "Los efectos se aplican sin destruir la imagen hasta exportar.",
        "Completada", "Sí",
        "9 pruebas del margen, la sombra, el contorno rasgado y el resaltador + "
        "verificación en la aplicación midiendo el píxel exportado: borde de 8 px, "
        "sombra, esquinas y silueta rasgada, y el resaltador multiplicando",
        "2026-08-24", "2026-08-24", "2026-08-24", "9c377e5",
        "El acabado vive en el documento, así que se deshace como todo lo demás; "
        "el resaltador es una anotación más. Ver ADR 0009.",
    ),
    Historia(
        "HU-23", "3 · Biblioteca", "Reconocimiento de texto",
        "Extraer el texto de una captura y dejarlo buscable en la biblioteca.",
        "Usa el OCR del sistema sin instalar nada; si no hay idioma instalado lo "
        "dice en vez de devolver vacío; el texto queda guardado y se busca.",
        "Completada", "Sí",
        "8 pruebas + verificación de extremo a extremo leyendo la pantalla real",
        "2026-08-21", "2026-08-21", "2026-08-21", "a40d0cb",
        "Sobre Windows.Media.Ocr; ninguna dependencia externa.",
    ),
    Historia(
        "HU-24", "3 · Biblioteca", "Plantillas de composición",
        "Diseños prehechos —guía de pasos, comparación lado a lado, ficha con "
        "título— donde se arrastran capturas.",
        "Cada plantilla acepta el número de capturas que declara; el resultado "
        "se exporta como una imagen.",
        "Completada", "Sí",
        "13 pruebas de las plantillas y 8 del trazado de texto + verificación en "
        "la aplicación: con tres capturas marcadas solo la guía de pasos está "
        "disponible, y las tres montan bien (guía numerada, comparación y ficha "
        "con su banda de título)",
        "2026-08-25", "2026-08-25", "2026-08-25", "02cf17c",
        "Se apoya en el motor de composición de HU-21. El texto se dibuja con la "
        "tipografía del sistema, sin empaquetar ninguna.",
    ),
    Historia(
        "HU-25", "3 · Biblioteca", "Biblioteca automática",
        "Indexar cada captura guardada con su fecha, origen, dimensiones y "
        "miniatura, con galería, búsqueda y filtros.",
        "Toda captura que llega a disco se indexa; la galería busca por nombre, "
        "origen y texto reconocido; un fallo al indexar no pierde la captura; "
        "la galería enseña el historial completo, por páginas de 60 que se "
        "piden al bajar hasta el final o con «Mostrar más», y dice cuántas se "
        "ven.",
        "Completada", "Sí",
        "41 pruebas de integración contra base de datos real, incluidas "
        "inyección SQL y escapado de comodines. La paginación de la galería "
        "solo se comprueba usando la aplicación.",
        "2026-08-21", "2026-08-21", "2026-09-30", "37c1099",
        "SQLite con migraciones por PRAGMA user_version. Incidencia 0007 "
        "(2026-09-30): la galería hacía una sola consulta y el backend la "
        "acota a 60, así que a partir de la sexagésima captura las antiguas no "
        "se veían; ahora va por páginas.",
    ),
    Historia(
        "HU-26", "3 · Biblioteca", "Etiquetas y favoritos",
        "Marcar capturas como favoritas y organizarlas con etiquetas.",
        "Las etiquetas no distinguen mayúsculas; filtrar por etiqueta y por "
        "favorito se combina con la búsqueda.",
        "Completada", "Sí", "Incluidas en las 41 de la biblioteca",
        "2026-08-21", "2026-08-21", "2026-08-21", "37c1099", "",
    ),
    Historia(
        "HU-27", "6 · Lanzamiento", "Compartir: menú «Enviar a»",
        "Enviar la captura a portapapeles, correo, carpeta o servicios "
        "externos, con los destinos como sistema de complementos.",
        "Los destinos locales funcionan sin cuenta; añadir un destino nuevo no "
        "obliga a tocar el resto.",
        "Completada", "Sí",
        "9 pruebas del catálogo y del nombre libre + verificación en la "
        "aplicación: los cinco destinos salen del backend, copiar dos veces no "
        "pisa el archivo y un destino inexistente se rechaza",
        "2026-08-23", "2026-08-23", "2026-08-23", "3703457",
        "Cinco destinos locales; la interfaz se dibuja a partir del catálogo "
        "(ADR 0008). Los destinos con API (Slack, Drive) necesitan credenciales "
        "del usuario y quedan fuera.",
    ),
    Historia(
        "HU-28", "6 · Lanzamiento", "Enlace para compartir",
        "Subir la captura a un servicio configurable y dejar la URL corta en el "
        "portapapeles.",
        "El servicio es configurable; la URL llega al portapapeles; se avisa "
        "antes de subir nada.",
        "Completada", "Sí",
        "25 pruebas del formulario, la extracción del enlace y el filtro de destinos, ocho de ellas contra un servidor HTTP de verdad levantado en la propia prueba + verificación en la aplicación con un servicio de mentira en local: sin configurar no aparece el botón, configurado aparece, el archivo llega íntegro (230 774 bytes, mismo hash) con el campo y el tipo pedidos, y el enlace acaba en el portapapeles",
        "2026-08-26", "2026-08-26", "2026-08-26", "dc80a15",
        "No viene ningún servicio configurado y la función no existe hasta que el usuario ponga uno: es la única que saca las capturas del equipo. Genérica en vez de una lista de servicios. Ver ADR 0014.",
    ),
    Historia(
        "HU-29", "6 · Lanzamiento", "Exportaciones completas",
        "Guardar en PNG, JPEG, BMP, WebP y PDF de varias páginas; y en MP4, GIF "
        "y WebM para vídeo.",
        "El WebP es sin pérdida y pesa menos que PNG; el PDF abre en un lector "
        "real y respeta una página por captura.",
        "Completada", "Sí",
        "22 pruebas de WebP y PDF + 14 de los argumentos de WebM + 3 de extremo "
        "a extremo convirtiendo una grabación real y comprobándola con ffprobe",
        "2026-08-22", "2026-08-23", "2026-08-23", "3703457",
        "WebP, PDF, GIF (vía HU-11) y WebM con VP9. El WebM pesa más que el MP4: "
        "se ofrece por dónde se reproduce, no por tamaño.",
    ),
    Historia(
        "HU-30", "1 · Captura", "Portapapeles y guardado automático",
        "Copiar la captura al portapapeles y guardarla en la carpeta elegida, "
        "con plantilla de nombre.",
        "Las dos salidas se activan por separado; un portapapeles ocupado avisa "
        "pero no pierde la captura.",
        "Completada", "Sí", "Pruebas de plantillas de nombre y de entrega",
        "2026-08-21", "2026-08-21", "2026-08-21", "7b2816f", "",
    ),
    Historia(
        "HU-31", "3 · Biblioteca", "Espacios de trabajo y borrado en lote",
        "Trabajar dentro de un espacio con nombre: lo que se capture cae en él y "
        "la galería enseña solo lo suyo; ver la biblioteca entera mezclada o "
        "segregada por espacio; y marcar varias a la vez para quitarlas o borrarlas.",
        "Una captura está en un espacio o en ninguno; lo que entra con un espacio "
        "activo cae en él; «Este espacio» enseña solo lo suyo, «Todo» la "
        "biblioteca entera y «Por espacio» una sección por espacio; marcar varias "
        "y borrarlas pide confirmación y distingue quitar del índice de borrar el "
        "archivo; borrar un espacio no borra sus imágenes.",
        "Completada", "Sí",
        "Pruebas de esquema —incluida la migración de álbumes a espacios—, de la "
        "API de espacios, del filtro y del camino feliz completo, más una prueba "
        "de uso sobre la aplicación construida",
        "2026-08-29", "2026-11-21", "2026-08-27", "",
        "Rehecha el 2026-11-21 como espacios de trabajo a petición del usuario: "
        "«que mejor exista la función de workspace que me permita trabajar bajo "
        "un espacio de trabajo para ver solo los items que tengo sobre mi espacio "
        "de trabajo», con vista combinada y segregada. El álbum agrupaba después "
        "y una captura podía estar en varios; el espacio es dónde se está, así "
        "que una captura está en uno o en ninguno y lo nuevo cae en el activo. "
        "Ver ADR 0021. "
        "Nació como álbumes, pedidos así: «de la biblioteca crear álbumes, ya que ciertas "
        "imágenes las voy a trabajar en proyectos y solo quiero tener vista de "
        "ese proyecto, además de la opción de seleccionar y eliminar». "
        "La duda que quedaba abierta era si un álbum es algo más que una "
        "etiqueta, y sí lo es: una etiqueta vive mientras alguien la use "
        "—`prune_tags` borra las que se quedan sin capturas— y un álbum de "
        "proyecto se crea vacío y sigue existiendo al vaciarse. Por eso tiene "
        "tabla propia y no se resolvió reutilizando HU-26. "
        "El borrado en lote se partió en dos botones en vez de una casilla "
        "«borrar también el archivo»: una casilla que recuerda lo marcado la "
        "vez anterior es justo lo que hace que alguien borre treinta archivos "
        "creyendo que solo los descataloga.",
    ),
    Historia(
        "HU-32", "1 · Captura", "Marca de agua con el logo del usuario",
        "Estampar un logo en cada captura, con una biblioteca de logos que se "
        "suben, se guardan y se borran, y la opción de dejarla encendida.",
        "La marca se puede encender y apagar y el ajuste persiste; se puede "
        "subir un logo y luego otro sin que el segundo pise al primero; se "
        "puede borrar uno y quedarse con el resto; el logo elegido sale igual "
        "en el archivo, en el portapapeles y en la vista previa; lo que exporta "
        "el editor no se marca dos veces.",
        "Completada", "Sí",
        "13 de colocación y estampado + 9 de configuración + 6 del almacén de "
        "logos, más un caso de uso sobre la aplicación construida",
        "2026-08-28", "2026-08-28", "2026-08-28", "",
        "Pedida por el usuario. Viene apagada por defecto: estampar el logo de "
        "alguien en sus capturas sin que lo haya pedido sería una decisión que "
        "no es del programa. La configuración guarda el nombre del logo y no su "
        "ruta, para que no pueda apuntar fuera de la carpeta de Snat.",
    ),
    Historia(
        "HU-33", "1 · Captura", "Atajos globales configurables",
        "Atajos de teclado para capturar y para abrir imágenes, con valores de "
        "fábrica y todos reasignables desde Ajustes.",
        "De fábrica: Ctrl+Alt+5 región, Ctrl+Alt+6 pantalla completa, "
        "Ctrl+Alt+1 abrir del portapapeles, Ctrl+Alt+0 abrir la última; cada "
        "uno se puede cambiar o dejar en blanco para quedarse sin él; ninguno "
        "choca con otro; una combinación tomada por otra aplicación se omite "
        "sin impedir que las demás funcionen; los atajos que abren el editor "
        "(Ctrl+Alt+1 y Ctrl+Alt+0) traen la ventana de Snat al frente con el "
        "editor a la vista, aunque estuviera en la bandeja o minimizada; "
        "Ctrl+Alt+5 termina igual: la región recortada se abre en el editor "
        "con la ventana delante, sin depender del ajuste «abrir el editor tras "
        "capturar», y el botón «Región…» de la ventana sigue respetándolo.",
        "Completada", "Sí",
        "Pruebas de los aceleradores de fábrica, de reasignación, de dejarlos "
        "en blanco, de que no se solapen, y de la lectura del portapapeles. "
        "Traer la ventana al frente solo se comprueba usando la aplicación.",
        "2026-08-30", "2026-08-30", "2026-09-07", "",
        "Pedida por el usuario a partir del menú de otra herramienta, con esos "
        "cuatro números. El de ventana se dejó en Ctrl+Shift+W: no estaba en la "
        "lista y cambiarlo dejaría sin atajo a quien ya lo tuviera aprendido. "
        "«Abrir del portapapeles» obliga a leer el portapapeles, que hasta "
        "ahora Snat solo escribía; se lee únicamente al pulsar el atajo, nunca "
        "en segundo plano, y está anotado en docs/despliegue-restringido.md "
        "porque ese documento afirmaba lo contrario. Criterio añadido el "
        "2026-09-07: Ctrl+Alt+1 abría el editor en segundo plano, con la "
        "ventana escondida en la bandeja, y había que ir a buscarla a mano; "
        "ahora los dos atajos que abren el editor traen la ventana al frente. "
        "El mismo día se pidió que Ctrl+Alt+5 hiciera lo mismo: el atajo de "
        "región dispara ahora la acción «Annotate», que al cerrar el overlay "
        "abre el editor y trae la ventana, en vez de anunciarse como una "
        "captura corriente.",
    ),
    Historia(
        "HU-34", "2 · Editor", "Copiar original y copiar editado",
        "Donde haya un «Copiar» —editor, galería y vista de resultado— tiene "
        "que haber dos: la captura tal como se tomó y la versión con la "
        "edición guardada.",
        "«Copiar original» copia el archivo limpio sin lo dibujado, con la marca "
        "compuesta salvo en las que ya la llevan dentro; «Copiar editado» copia "
        "la imagen con la edición guardada; en el editor «Copiar editado» copia "
        "lo que se ve en el lienzo; la versión editada solo se ofrece cuando "
        "existe, y con una edición de una versión anterior se dice cómo "
        "obtenerla; volver al original la borra.",
        "Completada", "Sí",
        "Pruebas de la migración de la biblioteca, de que la imagen editada va "
        "y viene con la edición, y de la cabecera con la que el editor la manda",
        "2026-09-07", "2026-09-07", "2026-09-07", "",
        "Pedida por el usuario. Obligó a guardar, además del documento de la "
        "edición, su imagen aplanada (columna «edited», carpeta "
        "%APPDATA%\\snat\\editadas): fuera del editor nadie sabe dibujar el "
        "documento y no se quiso un segundo motor de dibujo. Ver ADR 0018.",
    ),
    Historia(
        "HU-35", "2 · Editor", "Cerrar el editor vuelve donde se estaba",
        "Al cerrar o guardar en el editor, Snat tiene que quedarse en la "
        "sección desde la que se abrió —la galería con su captura, búsqueda y "
        "desplazamiento— y no saltar a «Capturar».",
        "Cerrar el editor abierto desde la galería devuelve a la galería con "
        "el mismo detalle abierto y los mismos filtros; guardar desde el editor "
        "tampoco cambia de pestaña; la galería se relee al volver para "
        "reflejar lo guardado; una captura que llega por atajo con el editor "
        "cerrado sigue llevando a «Capturar».",
        "Completada", "Parcial",
        "Sin prueba automatizada propia: es navegación de la interfaz y solo "
        "se comprueba usando la aplicación",
        "2026-09-07", "2026-09-07", "2026-09-07", "",
        "Pedida por el usuario. Dos causas: el editor sustituía toda la "
        "ventana y la galería se volvía a montar de cero al volver, y «Guardar» "
        "del editor emite el mismo evento que una captura nueva, que cambiaba "
        "la pestaña a «Capturar». Ahora las vistas se ocultan sin desmontarse y "
        "el evento respeta la pestaña mientras el editor está abierto.",
    ),
    Historia(
        "HU-36", "2 · Editor", "Ampliar la vista para editar",
        "Acercarse a la imagen dentro del editor para colocar anotaciones con "
        "precisión, sin cambiar el tamaño de la imagen ni de lo exportado.",
        "Ctrl y rueda amplía alrededor del puntero y la rueda sola desplaza; "
        "hay botones de acercar, alejar y volver a la imagen entera, y los "
        "atajos Ctrl+más, Ctrl+menos y Ctrl+0; el mínimo es la imagen entera "
        "y el máximo ocho veces; la ampliación no toca el documento, el "
        "historial ni la exportación, que sale a la resolución real; el campo "
        "de escribir una nota cae en el mismo sitio con la vista ampliada.",
        "Completada", "Sí",
        "Pruebas de los pasos de ampliación y sus límites",
        "2026-09-16", "2026-09-16", "2026-09-16", "",
        "Pedida por el usuario: «quiero hacer zoom en la imagen para editarlo». "
        "Es de la vista y no del documento: el «Tamaño» de HU-18 cambia la "
        "imagen; esto solo cuánto se ve, y por eso va en su propio grupo de la "
        "barra con otro nombre.",
    ),
    Historia(
        "HU-37", "2 · Editor", "Caja de texto redimensionable",
        "Cambiar el ancho de una nota de texto ya puesta, para que el texto se "
        "parta en líneas y quepa donde se quiere.",
        "Una nota seleccionada ofrece tiradores laterales además de las "
        "esquinas; un lado cambia solo el ancho y el texto se parte en "
        "palabras; una esquina sigue escalando la letra y, si la caja tiene "
        "ancho, lo escala con ella; el ancho tiene un mínimo agarrable; una "
        "nota sin ancho fijado mide lo que dice, como antes.",
        "Completada", "Sí",
        "Pruebas del ancho por tirador lateral, del mínimo, del tirador "
        "izquierdo y de la esquina sobre una caja con ancho",
        "2026-09-16", "2026-09-16", "2026-09-16", "",
        "Pedida por el usuario: «poder hacer un resize de una caja de texto que "
        "ya agregué». El texto ya se escalaba por las esquinas (cuerpo de "
        "letra); faltaba el ancho. Se guarda como campo opcional «width» de la "
        "nota, así las ediciones antiguas siguen leyéndose.",
    ),
    Historia(
        "HU-38", "2 · Editor", "Lupa sobre una zona de la imagen",
        "Encuadrar una zona pequeña de la captura y verla ampliada al lado, "
        "dentro de la imagen que se exporta, para los apartados que no se ven.",
        "La herramienta Lupa (Z) se dibuja arrastrando como un rectángulo; la "
        "copia nace al doble en el primer lado donde quepa (derecha, "
        "izquierda, debajo, encima), y nunca fuera de la imagen; arrastrar la "
        "copia mueve solo la copia y arrastrar la zona de origen mueve la lupa "
        "entera; la copia se estira con proporción atada, y estirarla es "
        "ampliar más; un marco fino señala la zona y una línea la une con la "
        "copia, y la casilla «Marco» los quita dejando solo la copia; "
        "recortar, girar y cambiar el tamaño de la imagen mueven las dos cajas "
        "a la vez; sale en la exportación y en el portapapeles.",
        "Completada", "Sí",
        "Pruebas del nacimiento y de dónde cae la copia según el borde, de "
        "arrastrar por la copia y por la zona, de estirar la copia, del marco "
        "por defecto y sin él, y de recorte, giro y tamaño sobre las dos cajas",
        "2026-10-15", "2026-10-15", "2026-10-15", "",
        "Pedida por el usuario: «hacer zoom a una sección de la imagen, ya que "
        "a veces hay apartados que no se ven». Es distinto de ampliar la vista "
        "(HU-36), que solo ayuda a quien anota: esto queda en la imagen para "
        "quien la mira. El aumento no se guarda: es la relación entre los dos "
        "tamaños. Tras la primera prueba se corrigió: faltaba poder quitar el "
        "marco. Tras la segunda (2026-10-16): la copia iba siempre a la derecha "
        "y se perdía al filo de la imagen; ahora nace donde cabe y se mueve "
        "por separado cogiéndola por la copia.",
    ),
    Historia(
        "HU-39", "5 · Avanzadas", "Imágenes de código con resaltado",
        "Fabricar una imagen a partir de código pegado: con resaltado de "
        "sintaxis, marco de ventana y tema de color, y guardarla en la "
        "biblioteca junto al texto del que salió, para poder cambiar el texto "
        "después y volver a generar la imagen.",
        "La pestaña «Código» tiene su propia pantalla; el resaltado cubre "
        "catorce lenguajes más «texto sin resaltar» y el lenguaje se adivina "
        "de la extensión del título mientras no se elija a mano; el marco "
        "puede ser ventana de macOS, barra con título o ninguno; hay cuatro "
        "temas y todos sus colores de sintaxis cumplen 4,5:1 sobre su panel; "
        "la vista previa es la imagen que se guarda, al píxel; guardar la "
        "indexa en la biblioteca como una captura más —con su origen "
        "«Código»— y guarda además el fragmento; «Editar código» en la ficha "
        "reabre la pantalla con el texto; regenerar reescribe el mismo "
        "archivo y conserva etiquetas, álbum y favorito; la imagen siempre es "
        "PNG aunque la salida esté en JPEG.",
        "Completada", "Sí",
        "80 pruebas del analizador, los temas y la geometría; el ciclo del "
        "fragmento en la biblioteca; y un caso de uso que escribe código, lo "
        "guarda y lo vuelve a editar desde la galería",
        "2026-10-19", "2026-10-19", "2026-10-19", "",
        "Pedida por el usuario: «syntax highlighting a través de código [...] "
        "marcos tipo mac, asignar el lenguaje, el estilo [...] y guardar en la "
        "biblioteca no solo como imagen sino como imagen texto». Tres "
        "decisiones se consultaron: pestaña propia (no una herramienta del "
        "editor, porque esto fabrica la imagen en vez de anotar una que ya "
        "existe), analizador propio sin dependencias (datos por lenguaje, no "
        "una gramática), y el texto en la biblioteca y no dentro del PNG "
        "—dentro sería autosuficiente, pero cualquiera con el archivo leería "
        "el código y la galería tendría que abrir cada PNG para saber cuáles "
        "llevan—.",
    ),
    Historia(
        "HU-40", "5 · Avanzadas", "Usar Snat desde un agente (MCP)",
        "Dejar que un agente use Snat a través del protocolo MCP: capturar la "
        "pantalla, una ventana o una región, consultar la biblioteca y leer el "
        "texto de una imagen, sin abrir la aplicación.",
        "El binario `snat-mcp` habla MCP por la entrada y la salida estándar y "
        "ofrece cinco herramientas; funciona con Snat cerrado y con Snat "
        "abierto; ninguna herramienta escribe en la biblioteca —la conexión es "
        "de solo lectura y el esquema se comprueba en vez de migrarse—; "
        "capturar deja el archivo en la carpeta del usuario con su plantilla y "
        "su formato, y no lo indexa; la imagen solo viaja en la respuesta si se "
        "pide, reducida a 1280 px; el fallo de una herramienta vuelve como "
        "resultado con isError y no como error de protocolo; una notificación "
        "no se contesta; el proceso declara el escalado al arrancar.",
        "Completada", "Sí",
        "25 pruebas del protocolo, del catálogo, de los argumentos y de "
        "base64; dos de la biblioteca en solo lectura; y una sesión MCP "
        "completa contra el binario, con captura real y la imagen incrustada "
        "comprobada",
        "2026-10-22", "2026-10-22", "2026-10-22", "",
        "Pedida por el usuario: «¿se puede conectar Snat a través de un MCP "
        "para que lo pueda utilizar un agente?», y al elegir el alcance: «la "
        "lista corta, solo lectura y capturar». La puerta son los crates y no "
        "la ventana: ninguno de los cinco depende de Tauri, así que el servidor "
        "es un binario pequeño en vez de una interfaz pública montada sobre el "
        "arnés de pruebas. Queda fuera lo que necesita interfaz (elegir región "
        "o ventana a mano) y lo que dibuja el lienzo (anotaciones, imágenes de "
        "código). Ver docs/adr/0020.",
    ),
]

# --- Trazabilidad de pruebas ---
#
# El informe lo genera `tools/trazabilidad.py` a partir de una ejecucion real.
# No se inventa aqui a proposito: una hoja que diga «pasan» sin que nadie las
# haya corrido es peor que una hoja vacia.
TRAZABILIDAD = Path(__file__).resolve().parent.parent / "docs" / "trazabilidad-pruebas.json"


def _informe() -> dict:
    """Lee el informe de la ultima ejecucion, o devuelve uno vacio."""
    if not TRAZABILIDAD.is_file():
        return {"fecha": "sin ejecutar", "historias": {}, "pruebas": []}

    import json

    return json.loads(TRAZABILIDAD.read_text(encoding="utf-8"))


COLUMNAS = [
    ("HU", 9),
    ("Fase", 17),
    ("Título", 30),
    ("Descripción", 52),
    ("Criterios de aceptación", 58),
    ("Estado", 13),
    ("Pruebas", 10),
    ("Detalle de las pruebas", 46),
    ("Pruebas que pasan", 17),
    ("Pruebas que fallan", 17),
    ("Sin ejecutar", 13),
    ("Veredicto", 14),
    # Aparte del recuento, porque no dicen lo mismo.
    #
    # Las otras columnas cuentan pruebas que llaman a una función. Esta cuenta
    # las que abren la aplicación construida, pulsan sus botones y miran lo que
    # sale. Una historia puede tener cien de las primeras y cero de estas, y ese
    # cero es justo lo que hay que poder ver: es donde han aparecido los
    # defectos que el usuario encontró usando el programa.
    ("Pruebas de uso", 15),
    ("Ejecutado el", 13),
    ("Fecha inicio", 13),
    ("Fecha cierre", 13),
    ("Últ. actualización", 17),
    ("Commit", 11),
    ("Notas", 46),
]

BORDE = Border(*[Side(style="thin", color="D8DEE9")] * 4)


def _cabecera(hoja) -> None:
    """Escribe la fila de títulos con el estilo de la marca."""
    for indice, (titulo, ancho) in enumerate(COLUMNAS, start=1):
        celda = hoja.cell(row=1, column=indice, value=titulo)
        celda.font = Font(bold=True, color=HUESO, size=11)
        celda.fill = PatternFill("solid", fgColor=NAVY)
        celda.alignment = Alignment(vertical="center", horizontal="left", wrap_text=True)
        celda.border = BORDE
        hoja.column_dimensions[get_column_letter(indice)].width = ancho

    hoja.row_dimensions[1].height = 32


def _fila(hoja, numero: int, historia: Historia, informe: dict) -> None:
    """Escribe una historia, con el resultado de su ultima ejecucion de pruebas."""
    medido = informe.get("historias", {}).get(historia.codigo, {})

    valores = [
        historia.codigo,
        historia.fase,
        historia.titulo,
        historia.descripcion,
        historia.criterios,
        historia.estado,
        historia.pruebas,
        historia.detalle_pruebas,
        medido.get("pasan", 0),
        medido.get("fallan", 0),
        medido.get("ignoradas", 0),
        medido.get("veredicto", "Sin ejecutar"),
        medido.get("uso", 0),
        informe.get("fecha", "sin ejecutar") if medido else "",
        historia.inicio,
        historia.cierre,
        historia.actualizado,
        historia.commit,
        historia.notas,
    ]

    for indice, valor in enumerate(valores, start=1):
        celda = hoja.cell(row=numero, column=indice, value=valor)
        celda.alignment = Alignment(vertical="top", wrap_text=True)
        celda.border = BORDE

    _pinta_estado(hoja.cell(row=numero, column=6), historia.estado)
    _pinta_veredicto(hoja.cell(row=numero, column=12), medido.get("veredicto", "Sin ejecutar"))

    if medido.get("fallan"):
        hoja.cell(row=numero, column=10).font = Font(bold=True, color=ROJO)

    # Una historia sin ninguna prueba de uso está comprobada por dentro y sin
    # usar por fuera. En ámbar, no en rojo: es una deuda, no un fallo.
    uso = hoja.cell(row=numero, column=13)
    uso.font = Font(bold=True, color=VERDE_OK) if medido.get("uso") else Font(color=AMBAR)


def _pinta_estado(celda, estado: str) -> None:
    """Colorea el estado con el codigo de la marca."""
    if estado == "Completada":
        celda.font = Font(bold=True, color=VERDE_OK)
    elif estado == "Parcial":
        celda.font = Font(bold=True, color=AMBAR)
    else:
        celda.font = Font(color=GRIS)


def _pinta_veredicto(celda, veredicto: str) -> None:
    """Un fallo tiene que verse desde lejos."""
    if veredicto == "Pasan":
        celda.font = Font(bold=True, color=VERDE_OK)
    elif veredicto == "Fallan":
        celda.font = Font(bold=True, color=ROJO)
    else:
        celda.font = Font(color=GRIS)


def _validaciones(hoja, ultima: int) -> None:
    """Listas desplegables, para que añadir filas a mano no invente estados.

    El rango llega mucho más abajo que la última fila escrita a propósito: así
    las historias que se añadan después heredan la lista sin tocar nada.
    """
    hasta = max(ultima, 200)

    estados = DataValidation(type="list", formula1=f'"{",".join(ESTADOS)}"', allow_blank=True)
    estados.error = "Usa Completada, Parcial o Pendiente."
    hoja.add_data_validation(estados)
    estados.add(f"F2:F{hasta}")

    pruebas = DataValidation(type="list", formula1=f'"{",".join(PRUEBAS)}"', allow_blank=True)
    pruebas.error = "Usa Sí, Parcial, No o —."
    hoja.add_data_validation(pruebas)
    pruebas.add(f"G2:G{hasta}")


def _resumen(libro, ultima: int, informe: dict) -> None:
    """Hoja de recuento, con fórmulas para que siga viva al añadir filas."""
    hoja = libro.create_sheet("Resumen")
    hoja.column_dimensions["A"].width = 26
    hoja.column_dimensions["B"].width = 12
    hoja.column_dimensions["C"].width = 12

    titulo = hoja.cell(row=1, column=1, value="Avance de Snat")
    titulo.font = Font(bold=True, size=14, color=NAVY)

    hoja.cell(row=2, column=1, value="Recuento por estado").font = Font(bold=True, color=ROJO)

    # El rango se estira hasta 200 para que las historias nuevas cuenten solas.
    rango = "Historias!$F$2:$F$200"
    total = f'COUNTA(Historias!$A$2:$A$200)'

    fila = 3
    for estado in ESTADOS:
        hoja.cell(row=fila, column=1, value=estado)
        hoja.cell(row=fila, column=2, value=f'=COUNTIF({rango},"{estado}")')
        hoja.cell(row=fila, column=3, value=f'=IFERROR(B{fila}/{total},0)').number_format = "0 %"
        fila += 1

    hoja.cell(row=fila, column=1, value="Total").font = Font(bold=True)
    hoja.cell(row=fila, column=2, value=f"={total}").font = Font(bold=True)

    fila += 2
    hoja.cell(row=fila, column=1, value="Con pruebas automatizadas").font = Font(bold=True, color=ROJO)
    fila += 1
    hoja.cell(row=fila, column=1, value="Sí")
    hoja.cell(row=fila, column=2, value='=COUNTIF(Historias!$G$2:$G$200,"Sí")')

    fila += 2
    hoja.cell(row=fila, column=1, value="Última ejecución de pruebas").font = Font(
        bold=True, color=ROJO
    )
    fila += 1
    hoja.cell(row=fila, column=1, value="Fecha")
    hoja.cell(row=fila, column=2, value=informe.get("fecha", "sin ejecutar"))
    for etiqueta, clave in (("Pasan", "pasan"), ("Fallan", "fallan"), ("Sin ejecutar", "ignoradas")):
        fila += 1
        hoja.cell(row=fila, column=1, value=etiqueta)
        celda = hoja.cell(row=fila, column=2, value=informe.get(clave, 0))
        if clave == "fallan" and informe.get(clave, 0):
            celda.font = Font(bold=True, color=ROJO)
    fila += 1
    hoja.cell(row=fila, column=1, value="Total").font = Font(bold=True)
    hoja.cell(row=fila, column=2, value=informe.get("total", 0)).font = Font(bold=True)

    fila += 2
    hoja.cell(row=fila, column=1, value="Definición de hecho").font = Font(bold=True, color=ROJO)
    fila += 1
    nota = hoja.cell(row=fila, column=1, value=DOD)
    nota.alignment = Alignment(wrap_text=True, vertical="top")
    hoja.merge_cells(start_row=fila, start_column=1, end_row=fila + 2, end_column=3)


def _trazabilidad(libro, informe: dict) -> None:
    """Una fila por prueba, con la historia a la que responde.

    # Por que una prueba por fila y no un resumen

    El resumen ya esta en la hoja de historias. Lo que hace falta aqui es poder
    contestar «que comprueba exactamente la HU-10», y para eso hay que ver los
    nombres: son frases que dicen que se espera. Con el filtro de la cabecera se
    llega a las de una historia, o a las que fallan, en dos clics.
    """
    hoja = libro.create_sheet("Trazabilidad de pruebas")

    columnas = [("HU", 9), ("Origen", 26), ("Modulo o grupo", 26), ("Prueba", 74), ("Resultado", 13)]
    for indice, (titulo, ancho) in enumerate(columnas, start=1):
        celda = hoja.cell(row=1, column=indice, value=titulo)
        celda.font = Font(bold=True, color=HUESO, size=11)
        celda.fill = PatternFill("solid", fgColor=NAVY)
        celda.alignment = Alignment(vertical="center", horizontal="left")
        celda.border = BORDE
        hoja.column_dimensions[get_column_letter(indice)].width = ancho

    hoja.row_dimensions[1].height = 26

    for numero, prueba in enumerate(informe.get("pruebas", []), start=2):
        valores = [
            prueba["hu"],
            prueba["origen"],
            prueba["modulo"],
            prueba["nombre"],
            prueba["resultado"],
        ]
        for indice, valor in enumerate(valores, start=1):
            celda = hoja.cell(row=numero, column=indice, value=valor)
            celda.alignment = Alignment(vertical="top", wrap_text=(indice == 4))
            celda.border = BORDE

        _pinta_resultado(hoja.cell(row=numero, column=5), prueba["resultado"])

        # Las de uso van destacadas entre las cientos de unitarias: son nueve
        # filas en ochocientas y son las que hablan de lo que el usuario ve.
        if prueba["origen"].startswith("Uso"):
            hoja.cell(row=numero, column=2).font = Font(bold=True, color=NAVY)

    ultima = len(informe.get("pruebas", [])) + 1
    hoja.auto_filter.ref = f"A1:E{max(ultima, 2)}"
    hoja.freeze_panes = "A2"


def _pinta_resultado(celda, resultado: str) -> None:
    """Verde, rojo o gris; lo que falla tiene que saltar a la vista."""
    if resultado == "Pasa":
        celda.font = Font(color=VERDE_OK)
    elif resultado == "Falla":
        celda.font = Font(bold=True, color=ROJO)
    else:
        celda.font = Font(color=GRIS)


def _instrucciones(libro) -> None:
    """Cómo se mantiene esto, escrito donde se va a buscar."""
    hoja = libro.create_sheet("Cómo se mantiene")
    hoja.column_dimensions["A"].width = 100

    lineas = [
        ("Cómo se mantiene este seguimiento", True),
        ("", False),
        ("El origen de estos datos es tools/seguimiento.py, no esta hoja.", False),
        ("Un .xlsx es binario: en el repositorio no se puede leer un diff ni", False),
        ("resolver un conflicto. Con los datos en el script, el historial de git", False),
        ("cuenta qué cambió en cada historia.", False),
        ("", False),
        ("Para añadir una historia nueva:", True),
        ("  1. Añade su fila a la lista HISTORIAS del script.", False),
        ("  2. Ejecuta:  python tools/seguimiento.py", False),
        ("  3. La hoja se regenera y el Resumen la cuenta sola.", False),
        ("", False),
        ("Para cambiar el estado de una existente:", True),
        ("  Lo mismo: edita su fila en el script y vuelve a ejecutar.", False),
        ("", False),
        ("También se puede editar a mano —Estado y Pruebas tienen listas", False),
        ("desplegables—, pero conviene reflejarlo luego en el script o la", False),
        ("siguiente ejecución lo pisará.", False),
        ("", False),
        ("Estados:", True),
        ("  Completada · cumple sus criterios y la definición de hecho.", False),
        ("  Parcial    · parte de la historia funciona; el resto sigue abierto.", False),
        ("  Pendiente  · sin empezar.", False),
        ("", False),
        ("De dónde salen las columnas de resultado", True),
        ("", False),
        ("Las columnas Pruebas que pasan / fallan / Sin ejecutar, el Veredicto y", False),
        ("la hoja Trazabilidad de pruebas NO se escriben a mano: salen de una", False),
        ("ejecución de verdad. Se regeneran con:", False),
        ("", False),
        ("      sh tools/valida-todo.sh", False),
        ("", False),
        ("que corre todas las pruebas —incluidas las ignoradas, que son las que", False),
        ("graban la pantalla y abren el micrófono—, escribe la evidencia en", False),
        ("docs/trazabilidad-pruebas.json y vuelve a construir este libro.", False),
        ("", False),
        ("Tarda unos minutos: hay pruebas que graban un minuto de vídeo real.", False),
        ("", False),
        ("Si el Veredicto de una historia dice Sin ejecutar, no es que no tenga", False),
        ("pruebas: es que nadie ha corrido el guión desde la última vez que se", False),
        ("regeneró la hoja.", False),
        ("", False),
        ("Qué prueba pertenece a qué historia lo decide tools/trazabilidad.py,", False),
        ("por módulo y, donde un módulo sirve a dos historias, por el nombre de", False),
        ("la prueba. Añadir una historia es añadir una línea a ese archivo.", False),
        ("", False),
        ("Por qué las Pruebas de uso van en columna aparte", True),
        ("", False),
        ("Las demás columnas cuentan pruebas que llaman a una función. La de", False),
        ("uso cuenta las que abren Snat ya construido, pulsan sus botones y", False),
        ("miden lo que se dibuja.", False),
        ("", False),
        ("La distinción no es cosmética. Había 847 pruebas en verde y las", False),
        ("treinta historias cerradas cuando aparecieron ocho defectos que se", False),
        ("veían al primer uso: la vista previa vacía, su marco descuadrado, las", False),
        ("figuras que no se movían ni cambiaban de tamaño, el campo de texto", False),
        ("que no dejaba escribir, guardar tras anotar fallando siempre.", False),
        ("", False),
        ("Ninguna prueba falló por ninguno. Todas paraban en el límite del", False),
        ("módulo, y los defectos vivían en el montaje: un selector que no", False),
        ("encontraba el nodo, una política de seguridad que rompía el", False),
        ("transporte, un flex sin altura contra la que resolverse.", False),
        ("", False),
        ("Un cero en esta columna significa que la historia está comprobada", False),
        ("por dentro y sin usar por fuera. Sale en ámbar: es una deuda", False),
        ("conocida, no un fallo. Hoy son nueve casos para treinta criterios de", False),
        ("aceptación, y deberían llegar a uno por criterio.", False),
        ("", False),
        ("Necesitan una ventana de Snat abierta y en primer plano, así que", False),
        ("valida-todo.sh no las arranca: las usa si están y avisa si no.", False),
        ("", False),
        ("Si Snat se cierra solo", True),
        ("", False),
        ("El registro del día está en:", False),
        ("      %APPDATA%\\snat\\registro\\snat-AAAA-MM-DD.log", False),
        ("", False),
        ("Ahí queda anotado en qué hebra y en qué línea falló. Ver también", False),
        ("docs/incidencias/0001-cierre-inesperado.md.", False),
    ]

    for numero, (texto, negrita) in enumerate(lineas, start=1):
        celda = hoja.cell(row=numero, column=1, value=texto)
        if negrita:
            celda.font = Font(
                bold=True,
                color=ROJO if numero == 1 else NAVY,
                size=14 if numero == 1 else 11,
            )


def construir(destino: Path) -> None:
    """Escribe el libro completo."""
    libro = Workbook()
    hoja = libro.active
    hoja.title = "Historias"

    informe = _informe()

    _cabecera(hoja)
    for numero, historia in enumerate(HISTORIAS, start=2):
        _fila(hoja, numero, historia, informe)

    ultima = len(HISTORIAS) + 1
    hoja.auto_filter.ref = f"A1:{get_column_letter(len(COLUMNAS))}{ultima}"
    hoja.freeze_panes = "C2"
    _validaciones(hoja, ultima)

    _resumen(libro, ultima, informe)
    _trazabilidad(libro, informe)
    _instrucciones(libro)

    destino.parent.mkdir(parents=True, exist_ok=True)
    libro.save(destino)


if __name__ == "__main__":
    salida = Path(__file__).resolve().parent.parent / "docs" / "seguimiento-hu.xlsx"
    construir(salida)
    completadas = sum(1 for h in HISTORIAS if h.estado == "Completada")
    parciales = sum(1 for h in HISTORIAS if h.estado == "Parcial")
    print(f"{salida}")
    print(f"{len(HISTORIAS)} historias · {completadas} completadas · {parciales} parciales")
