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
# De una de estas dos, en este orden:
#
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
    throw "no hay certificado: define SNAT_CERT_HUELLA o SNAT_CERT_PFX. Ver docs/despliegue-restringido.md"
}

if ($LASTEXITCODE -ne 0) {
    throw "signtool devolvio $LASTEXITCODE al firmar $Archivo"
}

Write-Output "firmado: $Archivo"
