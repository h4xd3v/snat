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
- **Lanza un proceso externo** (FFmpeg) para codificar vídeo, y **la primera
  grabación lo descarga de internet** si no está ya instalado. Esto último es lo
  que más se parece a un descargador de malware; se evita por completo
  instalando FFmpeg y apuntándolo con `SNAT_FFMPEG`, y entonces Snat no toca la
  red por este motivo.

Cada cosa por separado es normal. Juntas son el perfil de un programa espía, y
un heurístico no distingue intenciones.

Lo que Snat **no** hace, para acotar el perfil:

- **No pide privilegios de administrador.** Corre como el usuario que lo lanza
  (`asInvoker`); no hay manifiesto que eleve.
- **No se relanza a sí mismo.** Un ejecutable que ejecuta copias de sí mismo con
  argumentos es un patrón que los EDR marcan. Hubo una excepción —una
  comprobación de ventana en un proceso hijo— y **se retiró justo por esto**;
  ver la incidencia 0001.
- **No engancha el teclado a bajo nivel** (ver más abajo), **no abre puertos** y
  **no lee el portapapeles salvo cuando el usuario lo pide** con su atajo.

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

## El bloqueo que se ha visto de verdad: una regla ASR

En un equipo gestionado, al abrir el instalador salió esto en el historial de
protección de Windows:

```
Acción de riesgo bloqueada                                    Baja
El administrador bloqueó esta acción.
Aplicación o proceso bloqueado: svchost.exe
Bloqueado por: Reducción de la superficie expuesta a ataques
Regla: Impedir la ejecución de los archivos ejecutables, a menos que
       cumplan criterios de la lista de confianza, antigüedad o prevalencia
Elementos afectados: ...\Downloads\Snat_0.1.0_x64-setup.exe
```

Conviene leerlo despacio, porque **no dice lo que parece**:

- **No es una detección.** El antivirus no ha encontrado nada en Snat. La línea
  «El administrador bloqueó esta acción» es literal: lo bloquea una política de
  la organización, no un análisis del archivo.
- **La regla es de Reducción de la Superficie de Ataque (ASR)**, no del
  antivirus. Se llama en inglés *Block executable files from running unless they
  meet a prevalence, age, or trusted list criterion*, y su identificador es
  `01443614-cd74-433a-b99e-2ecdc07bfc25`.
- **Sus tres criterios son prevalencia, antigüedad y lista de confianza.**
  Cualquier binario recién compilado incumple los tres: no lo ejecuta mucha
  gente en el mundo, no lleva meses circulando, y no está en la lista de la
  organización. Le pasa igual a cualquier software interno.

### Firmar ayuda, pero no basta por sí solo

Es importante no vender lo que no es. Un certificado de firma **no es uno de los
tres criterios**. Lo que hace la firma es dar a Defender algo estable sobre lo
que acumular reputación: sin ella cada compilación es un archivo nuevo y
desconocido; con ella, la reputación se acumula sobre el certificado.

- Un certificado **EV** da reputación desde la primera instalación y en la
  práctica resuelve también SmartScreen.
- Un certificado **OV** la acumula con el tiempo, que en una empresa con esta
  regla puesta puede no llegar nunca a ser suficiente.
- Un certificado **interno de la organización**, si la empresa tiene su propia
  autoridad y la distribuye por directiva, sí cuenta como confianza en sus
  equipos. Suele ser la vía más rápida y no cuesta dinero.

La que resuelve el bloqueo con certeza es la **lista de confianza**: que
seguridad añada la exclusión. Ver más abajo.

## Firmar con Microsoft (Trusted Signing)

Es lo que suele querer decir un equipo de seguridad con «fírmalo con Microsoft»:
**Microsoft Trusted Signing**, un servicio de Azure donde el certificado lo
emite una autoridad de Microsoft. Es la opción que mejor resuelve este problema,
porque Windows confía en esa cadena desde la primera instalación en vez de
esperar a que se acumule reputación.

### Lo que hay que tener antes de empezar

No es solo configurar algo; hay requisitos que dependen de la empresa y conviene
saberlos antes de prometer una fecha:

- **Una suscripción de Azure.** El servicio se factura ahí, por uso mensual.
- **Verificación de la identidad de la organización.** Microsoft comprueba que
  la empresa existe y que quien pide el certificado la representa. Para el nivel
  estándar se pide que la organización tenga **tres años de antigüedad
  verificable**; si no los tiene, hay un nivel para particulares con otras
  condiciones.
- **Un rol con permiso** sobre la cuenta de firma (`Trusted Signing Certificate
  Profile Signer`).

La verificación tarda: cuenta con días, no con horas. Es lo que hace que la
firma valga algo, así que no hay forma de saltárselo.

### Cómo se firma una vez concedido

Se necesitan dos cosas en la máquina que compila: la biblioteca que habla con el
servicio y un JSON que dice a qué cuenta y perfil.

```json
{
  "Endpoint": "https://eus.codesigning.azure.net/",
  "CodeSigningAccountName": "nombre-de-la-cuenta",
  "CertificateProfileName": "nombre-del-perfil"
}
```

```powershell
$env:SNAT_TS_METADATA = "C:\ruta\metadata.json"
$env:SNAT_TS_DLIB     = "C:\ruta\Azure.CodeSigning.Dlib.dll"

# Autenticación de Azure: az login, o las variables del principal de servicio
# AZURE_TENANT_ID / AZURE_CLIENT_ID / AZURE_CLIENT_SECRET.

npm run build:firmado
```

El sello de tiempo por defecto pasa a ser el de Microsoft
(`http://timestamp.acs.microsoft.com`); se puede cambiar con `SNAT_TS_SELLO`.

**Esta rama no se ha podido probar de extremo a extremo**: hace falta una cuenta
del servicio y la verificación de la organización, y en la máquina donde se
escribió no hay ninguna de las dos. Lo que sí está comprobado es que las
comprobaciones previas avisan de lo que falta —el JSON, la biblioteca— en vez de
dejar que `signtool` falle con un error suyo. La forma del comando es la que
documenta Microsoft.

### Qué esperar de los certificados de Trusted Signing

Duran tres días y se renuevan solos en cada firma. Suena raro y es a propósito:
una clave que vive tres días vale poco si alguien la roba. Por eso el sello de
tiempo no es opcional aquí —sin él, lo firmado dejaría de validar en tres
días— y el script lo pone siempre.

## Firmar Snat cuando haya certificado

El proyecto ya está preparado. No hay que tocar código: se compila con la
configuración de firma y el certificado sale de una variable de entorno.

```powershell
# Opción A: certificado en el almacén del usuario
$env:SNAT_CERT_HUELLA = "la huella del certificado"

# Opción B: un .pfx
$env:SNAT_CERT_PFX   = "C:utal\certificado.pfx"
$env:SNAT_CERT_CLAVE = "la contraseña"

npm run build:firmado
```

Firma el ejecutable y el instalador, con SHA-256 y **sello de tiempo**. El sello
importa: sin él la firma caduca con el certificado y los instaladores ya
repartidos dejan de valer; con él, Windows comprueba que el certificado era
válido cuando se firmó.

La clave nunca va en el repositorio. Una clave de firma en el control de
versiones es una clave comprometida, y con ella cualquiera puede publicar
software que parezca de la empresa.

Para comprobar cómo quedó:

```powershell
Get-AuthenticodeSignature .	argeteleaseundle
sis\Snat_0.1.0_x64-setup.exe |
  Select-Object Status, SignerCertificate, TimeStamperCertificate
```

`Status` debe decir `Valid`. Si dice `UnknownError`, la firma está puesta pero
el certificado no es de confianza en ese equipo —es lo que pasa con uno
autofirmado— y para el bloqueo sirve de poco.

## Qué pedir al equipo de seguridad

Concreto y con motivo, que es lo que hace que aprueben. Lo primero es lo que
desbloquea de verdad:

1. **Una exclusión en la regla ASR** `01443614-cd74-433a-b99e-2ecdc07bfc25`,
   para el instalador y para el ejecutable instalado. Es lo que quita el bloqueo
   de la captura de arriba; sin esto, lo demás no importa.

   ```powershell
   # Lo aplica un administrador, en la consola de seguridad o por directiva
   Add-MpPreference -AttackSurfaceReductionOnlyExclusions "C:\Program Files\Snat\snat.exe"
   ```

   Motivo: herramienta de capturas de uso interno, sin la prevalencia mundial
   que la regla exige y que ningún software propio va a tener nunca.

2. **Permitir el ejecutable por huella o ruta.** `%LOCALAPPDATA%\Snat\snat.exe`.
   Motivo: lee la pantalla y registra atajos por diseño.
3. **Permitir FFmpeg**, o darlo instalado y apuntarlo con `SNAT_FFMPEG`. Motivo:
   codificación de vídeo; sin él la grabación no funciona.
4. **Un certificado de firma de código**, si la organización emite los suyos.
   Con él, los puntos 1 y 2 dejan de hacer falta en cada versión: la confianza
   pasa a estar en el certificado y no en la huella de cada compilación.
5. **Excluir de análisis en tiempo real las carpetas de trabajo**, si el
   rendimiento sufre al grabar:
   - `%APPDATA%\snat` — configuración, biblioteca, miniaturas y logos.
   - `%TEMP%\snat` — vistas previas, se limpia sola.
   - La carpeta de salida que el usuario tenga configurada.

   Esto es rendimiento, no funcionalidad: sin las exclusiones Snat funciona, pero
   cada captura pasa por el antivirus antes de aparecer.

La huella de cada compilación, para el punto 2:

```powershell
Get-FileHash .	argeteleaseundle
sis\Snat_0.1.0_x64-setup.exe -Algorithm SHA256
```

No pedir: desactivar SmartScreen, desactivar la protección en tiempo real, ni
apagar la regla ASR para todo el parque. Ninguna de las tres hace falta —lo que
hace falta es una exclusión para un ejecutable concreto— y las tres se rechazan
con razón.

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
