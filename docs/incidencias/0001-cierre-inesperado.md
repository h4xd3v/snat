# Incidencia 0001 — Snat se cierra de golpe

- **Abierta:** 2026-08-26
- **Estado:** cuatro causas cerradas; la quinta —la captura que aborta el
  proceso— con dos disparadores quitados pero **la fragilidad de fondo sigue**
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

## La quinta causa: ventanas que no se pueden capturar

Durante la primera pasada completa de la batería, el proceso abortó con **el
mismo código que el crash del usuario**:

```
test panorama::tests::a_session_starts_with_one_frame ...
fatal runtime error: Rust cannot catch foreign exceptions, aborting
process didn't exit successfully: ... (exit code: 0xc0000409)
```

«Rust cannot catch foreign exceptions» significa que una excepción estructurada
de Windows —de las que lanza C++, no Rust— atravesó código Rust. Viene de la pila
de captura: `xcap` con Windows Graphics Capture por debajo.

Durante mucho tiempo **no se consiguió reproducir**: doce repeticiones seguidas
de esas mismas pruebas no lo provocaron. Se dejó anotado sin resolver.

### Cómo apareció

Volvió el 27/08, y esta vez de forma determinista: un solo comando bastaba.

```
cargo test -p snat-capture --lib -- --include-ignored a_session_starts_with_one_frame
```

Esa prueba coge `list_windows().first()`. Como el orden de la lista cambia con lo
que haya abierto, unas veces la primera ventana era capturable y otras no: de ahí
la intermitencia que había despistado antes.

Una sonda que intentaba capturar las diez ventanas del escritorio, una a una,
imprimiendo el título **antes** de intentarlo, dejó el culpable a la vista:

```
10 ventanas
--- 0: id=65698 app="Windows Explorer" titulo=""
fatal runtime error: Rust cannot catch foreign exceptions, aborting
```

Las otras nueve se capturaban sin queja. La primera —el escritorio, que el
sistema lista como «Windows Explorer» con el título vacío— mataba el proceso.

### Por qué se colaba

`enumerate` descartaba dos clases de ventana: las minimizadas y las de 0 px. El
escritorio no es ninguna de las dos. Ocupa la pantalla entera y está siempre
visible, así que pasaba los dos filtros y **se le ofrecía al usuario como una
ventana capturable más**.

Y capturarla no devuelve un error. Windows Graphics Capture lanza una excepción
del sistema, Rust no puede atraparla y el proceso aborta con `0xc0000409`. Sin
pánico, sin registro, sin nada que mirar después: la aplicación desaparece. Es
exactamente lo que describía el usuario.

Esto también explica por qué el registro en disco que se añadió antes no ayudó:
no hay pánico que registrar. El proceso muere antes.

### El segundo disparador, y por qué importa

Con el escritorio fuera, la batería volvió a abortar. Otro objetivo:

```
objetivo: "Can't update Brave" Rect { x: 1275, y: 73, width: 334, height: 196 }
fatal runtime error: Rust cannot catch foreign exceptions, aborting
```

Una burbuja de notificación de Brave. **Con título**, así que el filtro anterior
no la cogía.

Comparando los estilos Win32 de las nueve ventanas ofrecidas, la diferencia era
limpia:

```
   2164632 cmd.exe                        LAYERED                    ok
    853474 Windows Terminal               NOREDIRECTIONBITMAP        ok
   8914462 "Can't update Brave"           POPUP · TOOLWINDOW ·
                                          LAYERED · con dueño        ABORTA
```

`WS_EX_TOOLWINDOW` es la marca con la que Windows dice «esto no sale en la barra
de tareas ni en Alt+Tab». Era la única que la llevaba y la única que reventaba.
`WS_EX_LAYERED` no sirve como criterio —`cmd.exe` la lleva y se captura bien— ni
`WS_EX_NOREDIRECTIONBITMAP`, que lleva la terminal.

### El arreglo

`enumerate` descarta ahora dos clases de ventana:

- **sin título**, que además de reventar no se le puede ofrecer a nadie —sería
  una entrada en blanco en el selector—;
- **de herramienta** (`WS_EX_TOOLWINDOW`), que por definición no son ventanas de
  aplicación.

Las dos reglas coinciden con lo que el propio sistema considera «ventana que el
usuario elegiría», que es la lista que Snat debería estar ofreciendo de todas
formas.

### Las pruebas

Tres, porque hacen falta las tres:

- `ninguna_ventana_ofrecida_tiene_el_titulo_vacio` es barata y **falla
  limpiamente**, nombrando la ventana.
- `ninguna_ventana_ofrecida_es_de_herramienta`, lo mismo para el segundo
  disparador.
- `todas_las_ventanas_ofrecidas_se_pueden_capturar` comprueba el contrato de
  verdad —si se ofrece, se captura—, y si se rompe **no falla: aborta**. No es un
  defecto de la prueba; es lo que le pasa al usuario, y por eso está escrita así.
  La última línea que imprime dice qué ventana fue.

Verificadas al revés, quitando el filtro:

```
se ofrece una ventana sin título (app "Windows Explorer", id 65698):
capturarla mata el proceso

capturando "" (app "Windows Explorer")
fatal runtime error: Rust cannot catch foreign exceptions, aborting
```

## Lo que sigue abierto

**Se han quitado dos disparadores, no la fragilidad.**

El problema de fondo es que `capture_image` puede lanzar una excepción del
sistema, y una excepción del sistema en Rust **no se puede atrapar**: no hay
`Result` que devolver ni `catch_unwind` que valga —ese es literalmente el
mensaje— y el proceso muere. Cualquier ventana que Windows Graphics Capture
rechace de esa manera se lleva Snat por delante.

Los dos filtros reducen mucho la superficie: dejan la lista en lo que el sistema
considera ventanas de aplicación, que es lo que se le debería ofrecer al usuario.
Pero no es una demostración de que no quede ninguna más.

Un arreglo de la clase, y no del caso, pasa por que la captura no comparta
proceso con la aplicación: llamarla desde un proceso hijo y tratar su muerte como
un error. Es un cambio de calado y no se ha hecho aquí.

Mientras tanto, `todas_las_ventanas_ofrecidas_se_pueden_capturar` recorre la
lista real y la captura entera. Si aparece otro disparador, esa prueba lo dice
—abortando, que es lo que pasa— y nombra la ventana en su última línea.

## Cómo comprobarlo

```
sh tools/valida-todo.sh      # todas las pruebas, incluidas las ignoradas
```

Y si vuelve a cerrarse, el archivo que hay que mirar es el del día en:

```
%APPDATA%\snat\registro\snat-AAAA-MM-DD.log
```
