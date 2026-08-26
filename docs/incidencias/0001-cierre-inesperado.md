# Incidencia 0001 — Snat se cierra de golpe

- **Abierta:** 2026-08-26
- **Estado:** cuatro causas cerradas, una abierta
- **Reportado por:** el usuario («se crashea y se cierra el Snat»), al capturar
  imagen, al grabar pantalla y en el editor o la galería.

## Qué se sabía al empezar

Nada, y ese era el problema.

Snat se compila como aplicación de ventana (`windows_subsystem = "windows"`), o
sea **sin consola**: abierto con doble clic, todo lo que escribía `tracing` se
perdía. Y el perfil de release usaba `panic = "abort"`, así que un pánico en
cualquier hebra mataba el proceso de golpe. Un cierre no dejaba ni mensaje, ni
archivo, ni nada en el registro de eventos más allá de «abortó».

La única pista era una entrada del registro de eventos de Windows del 24/08:

```
Faulting application name: snat.exe
Faulting module name: ucrtbase.dll
Exception code: 0xc0000409
```

`0xc0000409` es `STATUS_STACK_BUFFER_OVERRUN`, que a pesar del nombre es lo que
Windows enseña cuando un programa llama a `abort()`. No es corrupción de memoria:
es la firma de un pánico de Rust en un binario compilado con `panic = "abort"`.

## Lo primero: que un cierre deje rastro

Antes de perseguir causas concretas, se arregló el poder verlas.

- Las trazas van además a `%APPDATA%\snat\registro`, un archivo por día, los
  últimos siete.
- Un gancho de pánico escribe **en qué hebra, en qué archivo y en qué línea**
  antes de que el proceso muera.

Ver `src-tauri/src/diagnostico.rs`. Con eso, «se me cierra solo» pasa a ser una
línea que se puede leer.

## Lo segundo: que un pánico no se lleve la aplicación

El perfil de release pasó de `panic = "abort"` a `panic = "unwind"`.

No es una preferencia: **el código ya estaba escrito esperándolo**. Cada
`spawn_blocking` de `commands.rs` envuelve su resultado en un `AppError::Task`
que con `abort` no llegaba a ejecutarse nunca, porque el proceso moría antes de
que el pánico se convirtiera en un `JoinError`. Desenrollando, ese manejo de
errores hace su trabajo: una tarea que falla se convierte en un aviso.

Los pánicos no pueden escaparse hacia el código de Windows: las funciones
`extern "C"` abortan al desenrollar por su cuenta, así que los callbacks de
captura se comportan igual que antes.

## Causas concretas, cerradas

Las cuatro salieron de un repaso sistemático de las fuentes de pánico en código
de producción. Las tres primeras coinciden con las tres áreas donde el usuario lo
había visto.

### 1. Resumir una imagen sin anchura — al capturar

`crates/snat-capture/src/stitch.rs`. `Fingerprint::of_columns` recorría la imagen
con `chunks_exact(stride)`, y `chunks_exact(0)` **entra en pánico**.

No es rebuscado: el recorte a la zona que se desplaza usa un encuadre medido en
el **primer** fotograma. Si el usuario estrecha la ventana a mitad de una
panorámica, `crop_imm` recorta en silencio y puede dejar el recorte en cero de
ancho. Afecta a HU-04 y HU-05.

Ahora una imagen sin superficie devuelve una huella vacía, que no casa con
ninguna otra: el fotograma se descarta y la panorámica sigue con el siguiente.

### 2. Duraciones imposibles desde la interfaz — en el editor y la galería

`src-tauri/src/commands.rs`. `Duration::from_secs_f64` **entra en pánico** si el
número no es finito o no cabe en una `Duration`, y los segundos venían tal cual
de la interfaz: de la línea de tiempo (HU-12) y del montaje de vídeo (HU-14).

Un `Infinity` sale de dividir entre cero en JavaScript sin que nadie lo note, y
`f64::max` no lo neutraliza —solo neutraliza el `NaN`—. La validación del tramo
llegaba después, o sea tarde.

Ahora pasan por un ayudante que las rechaza con un error legible.

### 3. Un dispositivo de audio sin canales — al grabar

`crates/snat-record/src/audio/`. `Format::frame_bytes()` vale `canales * 2`, y el
contador de instantes divide entre él. Nada comprobaba que `GetMixFormat`
devolviera más de cero canales, y una división entera por cero es un pánico —en
la hebra del audio, o sea Snat cerrándose a mitad de una grabación. Afecta a
HU-10.

Ahora un formato imposible se rechaza al abrir el dispositivo, con un aviso.

### 4. Una duración absurda de `ffprobe`

`crates/snat-record/src/ffmpeg.rs`. `duration_of` filtraba `NaN` e infinitos pero
no un finito descomunal, y se alimenta de lo que imprima `ffprobe` sobre un
archivo que puede estar a medio escribir. Se le puso tope.

## Lo que queda abierto

Durante la primera pasada completa de la batería de pruebas, el proceso abortó
con **el mismo código que el crash del usuario**:

```
test panorama::tests::a_session_starts_with_one_frame ...
fatal runtime error: Rust cannot catch foreign exceptions, aborting
process didn't exit successfully: ... (exit code: 0xc0000409)
```

«Rust cannot catch foreign exceptions» significa que una excepción estructurada
de Windows —de las que lanza C++, no Rust— atravesó código Rust. Viene de la pila
de captura: `xcap` con Windows Graphics Capture por debajo.

**No se ha conseguido reproducir.** Doce repeticiones seguidas de esas mismas
pruebas no lo provocaron, ni tampoco las dos pasadas completas posteriores. Sale
en el desmontaje de una sesión de captura y parece depender del momento: la vez
que salió, la máquina estaba corriendo además las pruebas de los otros crates.

Se deja anotado en vez de darlo por resuelto. Con el registro en disco ya puesto,
la próxima vez que ocurra —en las pruebas o en uso real— quedará dicho qué se
estaba haciendo, que es lo que falta para poder atacarlo.

## Cómo comprobarlo

```
sh tools/valida-todo.sh      # todas las pruebas, incluidas las ignoradas
```

Y si vuelve a cerrarse, el archivo que hay que mirar es el del día en:

```
%APPDATA%\snat\registro\snat-AAAA-MM-DD.log
```
