# Desplegar Snat en un equipo con la seguridad apretada

Este documento es para quien tiene que instalar Snat en máquinas donde Windows
Defender, SmartScreen o una política corporativa deciden qué se ejecuta.

En una máquina de desarrollo Snat arranca sin fricción. En una gestionada, no
necesariamente, y conviene saber **por qué** antes de pedir excepciones.

## Lo primero: qué mecanismo está bloqueando

Son tres, se parecen y se arreglan distinto. Confundirlos hace perder tiempo.

| Lo que se ve | Quién es | Qué lo causa |
|---|---|---|
| «Windows protegió su PC», con «Ejecutar de todas formas» | SmartScreen | El binario no está firmado y no tiene reputación |
| «Amenaza encontrada» en rojo, con el archivo en cuarentena | Defender (antivirus) | Una detección, casi siempre heurística |
| «Risky action blocked» | Reglas ASR de Defender | Una *acción* concreta, no el programa |
| El programa no arranca y no dice nada | Política de aplicaciones, o el ámbito de una carpeta | AppLocker, WDAC, o permisos |

Para saber cuál es: **Seguridad de Windows → Protección antivirus y contra
amenazas → Historial de protección**. Cada entrada dice la fecha y el archivo.
Si la ruta que aparece no es la de Snat, el bloqueo es de otra cosa.

## Por qué Snat llama la atención

No es mala suerte. Snat hace, legítimamente, cosas que también hace el software
que un antivirus busca:

- **Lee la pantalla entera**, continuamente durante una grabación.
- **Registra atajos globales**, o sea que ve pulsaciones fuera de su ventana.
- **Vive en la bandeja** y sigue activo con la ventana cerrada.
- **Escribe archivos** en carpetas del usuario sin que este los pida uno a uno.
- **Lanza un proceso externo** (FFmpeg) para codificar vídeo.

Cada cosa por separado es normal. Juntas son el perfil de un programa espía, y
un heurístico no distingue intenciones.

## Los dos puntos que más fricción causan, y qué se ha hecho

### 1. FFmpeg se descargaba en tiempo de ejecución

Era el peor. La primera vez que alguien grababa vídeo, Snat **bajaba un
ejecutable de internet, lo descomprimía y lo lanzaba**. Da igual que sea FFmpeg:
ese es el patrón exacto de un descargador de malware, y en un equipo gestionado
se bloquea —a veces sin decir nada, dejando la grabación colgada.

Ahora hay una salida. Si existe la variable de entorno `SNAT_FFMPEG` apuntando a
un ejecutable, Snat lo usa **sin tocar la red**:

```
setx /M SNAT_FFMPEG "C:\Program Files\FFmpeg\bin\ffmpeg.exe"
```

Vale cualquier ubicación que la política ya permita: una carpeta aprobada, un
recurso de red, o junto al propio Snat. Si la ruta no existe, se avisa en el
registro y se sigue por el camino de siempre, sin romper nada.

Sin esa variable el orden es: FFmpeg del `PATH` → descarga. Así que instalar
FFmpeg por los medios habituales de la organización también resuelve el
problema, sin tocar variables.

### 2. El instalador descargaba WebView2

El paquete usaba `downloadBootstrapper`, que baja el instalador de WebView2
durante la instalación. Dos problemas: exige red en ese momento, y es otra
descarga que justificar.

Ahora usa `embedBootstrapper`: va dentro del instalador. Pesa algo más y no
necesita salir a internet.

En Windows 11 y en Windows 10 al día, WebView2 ya viene con el sistema y no se
instala nada.

## Lo que queda sin resolver: la firma

**Snat no está firmado.** Es la causa del aviso de SmartScreen, y no se arregla
desde el código: hace falta un certificado de firma de código.

```
firma: NotSigned
```

Sin firmar, cada versión nueva vuelve a ser desconocida para SmartScreen. Con
firma, la reputación se acumula sobre el certificado y deja de avisar tras unas
instalaciones; con un certificado EV, desde la primera.

Mientras tanto, en un despliegue gestionado la salida es que la organización
apruebe el binario por su huella:

```
snat.exe                  SHA256  (cambia en cada compilación; sacarlo con Get-FileHash)
Snat_0.1.0_x64-setup.exe  SHA256  (ídem)
```

```powershell
Get-FileHash .\target\release\bundle\nsis\Snat_0.1.0_x64-setup.exe -Algorithm SHA256
```

## Qué pedir al equipo de seguridad

Concreto y con motivo, que es lo que hace que aprueben:

1. **Permitir el ejecutable por huella o ruta.** `%LOCALAPPDATA%\Snat\snat.exe`.
   Motivo: herramienta de capturas; lee la pantalla y registra atajos por
   diseño.
2. **Permitir FFmpeg**, o darlo instalado y apuntarlo con `SNAT_FFMPEG`. Motivo:
   codificación de vídeo; sin él la grabación no funciona.
3. **Excluir de análisis en tiempo real las carpetas de trabajo**, si el
   rendimiento sufre al grabar:
   - `%APPDATA%\snat` — configuración, biblioteca, miniaturas y logos.
   - `%TEMP%\snat` — vistas previas, se limpia sola.
   - La carpeta de salida que el usuario tenga configurada.

   Esto es rendimiento, no funcionalidad: sin las exclusiones Snat funciona, pero
   cada captura pasa por el antivirus antes de aparecer.

No pedir: desactivar SmartScreen, ni desactivar la protección en tiempo real.
Ninguna de las dos hace falta y las dos se rechazan con razón.

## Comprobar que ha quedado bien

```powershell
# ¿Hay alguna detección sobre Snat?
Get-MpThreatDetection | Where-Object { $_.Resources -match 'snat' }

# ¿Reglas ASR activas que puedan afectar?
(Get-MpPreference).AttackSurfaceReductionRules_Ids

# ¿Arranca?
Start-Process "$env:LOCALAPPDATA\Snat\snat.exe"
```

Y si algo se cierra solo, el registro del día está en:

```
%APPDATA%\snat\registro\snat-AAAA-MM-DD.log
```

## Lo que Snat no hace

Útil para responder a una revisión de seguridad:

- **No sube nada a ninguna parte por defecto.** El enlace para compartir
  (HU-28) viene sin servicio configurado, a propósito: es la única función que
  saca capturas del equipo y el destino lo elige el usuario. Ver el ADR 0014.
- **No instala servicios** ni tareas programadas. El arranque con Windows, si se
  activa, es una entrada de registro del usuario.
- **Lee el portapapeles solo cuando el usuario lo pide.** Hay una función para
  traer una imagen del portapapeles al editor, y se dispara únicamente con su
  atajo (`Ctrl+Alt+1` de fábrica) o su entrada de menú. **Nunca se lee en
  segundo plano, ni al arrancar, ni de forma periódica**, que es lo que
  distingue esto de un programa que vigila lo que copias. Lo leído no se manda a
  ninguna parte ni aparece en el registro: solo se abre en el editor, y se
  guarda si el usuario lo guarda.

  Hasta la versión que añadió esa función, Snat solo escribía en el
  portapapeles. Queda dicho porque este documento vale para que alguien de
  seguridad decida, y una afirmación que fue cierta y dejó de serlo es peor que
  no tenerla.
- Los atajos globales se registran con `RegisterHotKey` de Windows, **no con un
  enganche de teclado de bajo nivel** (`SetWindowsHookEx`/`WH_KEYBOARD_LL`). La
  diferencia importa: un enganche ve *todas* las pulsaciones del sistema; un
  atajo registrado solo recibe la combinación que pidió.
- **No abre puertos.** El único `TcpListener` del código está en una prueba, que
  levanta un servidor local para comprobar la subida sin salir a la red.
