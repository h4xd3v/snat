# Firma los binarios de Snat con el certificado de la organizacion.
#
# Lo invoca Tauri durante el empaquetado, una vez por archivo, cuando se compila
# con `tools/firma.conf.json`. Tambien se puede llamar a mano:
#
#     powershell -ExecutionPolicy Bypass -File tools\firmar.ps1 -Archivo ruta\al.exe
#
# Tauri lo llama **desde `src-tauri/`**, no desde la raiz del proyecto, y por eso
# `tools/firma.conf.json` apunta a `../tools/firmar.ps1`. Sin el `..` el
# empaquetado falla con un escueto «failed to run powershell», que no dice que lo
# que no encuentra es este archivo.
#
# # De donde sale el certificado
#
# De una de estas tres, en este orden:
#
#   SNAT_TS_METADATA  Microsoft Trusted Signing: JSON con la cuenta y el perfil,
#                     junto a SNAT_TS_DLIB (Azure.CodeSigning.Dlib.dll)
#   SNAT_CERT_HUELLA  huella digital de un certificado del almacen del usuario
#   SNAT_CERT_PFX     ruta a un .pfx, con SNAT_CERT_CLAVE como contrasena
#
# Nunca de un archivo dentro del repositorio: una clave de firma en el control
# de versiones es una clave comprometida, y con ella cualquiera puede publicar
# software que parezca de la empresa.
#
# # Por que sella el tiempo
#
# Sin sello, la firma deja de valer el dia que caduque el certificado, y con
# ella los instaladores ya repartidos. Con sello, sigue valiendo despues:
# Windows comprueba que el certificado era valido *cuando se firmo*.

[CmdletBinding()]
param(
    # El archivo a firmar. Tauri lo pasa como argumento posicional.
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Archivo,

    # Servidor de sellado. El de DigiCert es publico y no pide cuenta.
    [string]$SelloUrl = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"

function Buscar-Signtool {
    # El SDK instala una carpeta por version; se coge la mas nueva.
    $bases = @(
        "${env:ProgramFiles(x86)}\Windows Kits\10\bin",
        "${env:ProgramFiles}\Windows Kits\10\bin"
    )
    foreach ($base in $bases) {
        if (-not (Test-Path $base)) { continue }
        $encontrado = Get-ChildItem $base -Recurse -Filter "signtool.exe" -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match "\\x64\\" } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($encontrado) { return $encontrado.FullName }
    }
    return $null
}

if (-not (Test-Path $Archivo)) {
    throw "no existe el archivo a firmar: $Archivo"
}

$signtool = Buscar-Signtool
if (-not $signtool) {
    throw "no se encuentra signtool.exe; instala el SDK de Windows 10/11"
}

$comunes = @("/fd", "sha256", "/tr", $SelloUrl, "/td", "sha256", "/v")

# --- Microsoft Trusted Signing ---
#
# Es lo que la mayoria de departamentos de seguridad quiere decir con «fírmalo
# con Microsoft»: un servicio de Azure donde el certificado lo emite una CA de
# Microsoft, asi que Windows confia en el desde la primera instalacion sin
# esperar a acumular reputacion.
#
# Firma igual que cualquier otro certificado, pero en vez de una huella o un
# .pfx se le pasa a signtool una biblioteca (`dlib`) que habla con el servicio,
# y un JSON que dice a que cuenta y perfil.
#
# Va **antes** que las otras dos ramas a proposito: si estan definidas las
# variables de Trusted Signing es porque se quiere firmar con Microsoft, y una
# huella suelta en el entorno no deberia ganarle.
if ($env:SNAT_TS_METADATA) {
    if (-not (Test-Path $env:SNAT_TS_METADATA)) {
        throw "SNAT_TS_METADATA apunta a un archivo que no existe: $($env:SNAT_TS_METADATA)"
    }
    if (-not $env:SNAT_TS_DLIB) {
        throw "falta SNAT_TS_DLIB con la ruta de Azure.CodeSigning.Dlib.dll. Ver docs/despliegue-restringido.md"
    }
    if (-not (Test-Path $env:SNAT_TS_DLIB)) {
        throw "SNAT_TS_DLIB apunta a un archivo que no existe: $($env:SNAT_TS_DLIB)"
    }

    # El sello de tiempo tambien es de Microsoft con este servicio; usar otro
    # funciona, pero conviene que la cadena entera venga del mismo sitio.
    $sello = if ($env:SNAT_TS_SELLO) { $env:SNAT_TS_SELLO } else { "http://timestamp.acs.microsoft.com" }
    $conMicrosoft = @("/fd", "sha256", "/tr", $sello, "/td", "sha256", "/v")

    Write-Output "firmando con Microsoft Trusted Signing"
    & $signtool sign @conMicrosoft /dlib $env:SNAT_TS_DLIB /dmdf $env:SNAT_TS_METADATA $Archivo

    if ($LASTEXITCODE -ne 0) {
        throw "signtool devolvio $LASTEXITCODE al firmar con Trusted Signing $Archivo"
    }
    Write-Output "firmado: $Archivo"
    exit 0
}

if ($env:SNAT_CERT_HUELLA) {
    Write-Output "firmando con el certificado $($env:SNAT_CERT_HUELLA) del almacen"
    & $signtool sign /sha1 $env:SNAT_CERT_HUELLA @comunes $Archivo
}
elseif ($env:SNAT_CERT_PFX) {
    if (-not (Test-Path $env:SNAT_CERT_PFX)) {
        throw "SNAT_CERT_PFX apunta a un archivo que no existe: $($env:SNAT_CERT_PFX)"
    }
    Write-Output "firmando con el .pfx indicado"
    if ($env:SNAT_CERT_CLAVE) {
        & $signtool sign /f $env:SNAT_CERT_PFX /p $env:SNAT_CERT_CLAVE @comunes $Archivo
    }
    else {
        & $signtool sign /f $env:SNAT_CERT_PFX @comunes $Archivo
    }
}
else {
    throw "no hay certificado: define SNAT_TS_METADATA (Microsoft Trusted Signing), SNAT_CERT_HUELLA o SNAT_CERT_PFX. Ver docs/despliegue-restringido.md"
}

if ($LASTEXITCODE -ne 0) {
    throw "signtool devolvio $LASTEXITCODE al firmar $Archivo"
}

Write-Output "firmado: $Archivo"
