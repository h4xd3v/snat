# Trae la ventana de Snat al primer plano.
#
# Lo necesitan las pruebas de uso: son de interfaz, y en segundo plano el
# navegador deja de entregar fotogramas y cambia el reparto del foco, así que
# los casos del editor fallan por eso y no por lo que comprueban.
#
# Va en un archivo y no incrustado en `valida-todo.sh` porque el escapado de
# comillas entre `sh` y `powershell -Command` no sobrevive al viaje: el primer
# intento se escribió así y falló en silencio, dejando los mismos fallos que
# venía a evitar.

Add-Type @"
using System;
using System.Runtime.InteropServices;
public class SnatAlFrente {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
}
"@

$ventana = Get-Process -Name snat -ErrorAction SilentlyContinue |
  Where-Object { $_.MainWindowHandle -ne 0 } |
  Select-Object -First 1

if ($null -eq $ventana) {
  Write-Output "no hay ninguna ventana de Snat abierta"
  exit 1
}

# 9 es SW_RESTORE: si estaba minimizada, la saca.
[SnatAlFrente]::ShowWindow($ventana.MainWindowHandle, 9) | Out-Null
[SnatAlFrente]::SetForegroundWindow($ventana.MainWindowHandle) | Out-Null
Write-Output "ventana de Snat al frente"
