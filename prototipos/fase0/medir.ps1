# Ejecuta la prueba de la fase 0 sobre un archivo y guarda resultados y captura.
param(
    [Parameter(Mandatory)] [string] $Archivo,
    [Parameter(Mandatory)] [string] $Salida,
    [switch] $SinLsp,
    [switch] $Autocompletado,
    [switch] $SoloCaptura,
    [int] $LimiteSegundos = 55
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot '..\..\target\release\codia-fase0.exe' | Resolve-Path
New-Item -ItemType Directory -Force $Salida | Out-Null
$json = Join-Path $Salida 'resultado.json'
if (Test-Path $json) { Remove-Item $json }

Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Ven {
  public struct R { public int L, T, Ri, B; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out R r, int s);
}
'@
[Ven]::SetProcessDPIAware() | Out-Null

$argumentos = @("`"$Archivo`"")
if (-not $SoloCaptura) { $argumentos += '--medir', "`"$json`"" }
if ($SinLsp) { $argumentos += '--sin-lsp' }
if ($Autocompletado) { $argumentos += '--autocompletado' }
$p = Start-Process $exe -ArgumentList $argumentos -PassThru
try {
    $limite = (Get-Date).AddSeconds($LimiteSegundos)
    if ($SoloCaptura) { Start-Sleep 8 }
    while (-not $SoloCaptura -and -not (Test-Path $json) -and -not $p.HasExited -and (Get-Date) -lt $limite) {
        Start-Sleep -Milliseconds 300
    }
    if ($p.HasExited) { throw "La prueba se cerró sola (código $($p.ExitCode))" }
    Start-Sleep 1
    $p.Refresh()
    # Captura solo la ventana de la prueba, y solo si está delante.
    [Ven]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
    Start-Sleep -Milliseconds 500
    if ([Ven]::GetForegroundWindow() -eq $p.MainWindowHandle) {
        $r = New-Object Ven+R
        [Ven]::DwmGetWindowAttribute($p.MainWindowHandle, 9, [ref]$r, 16) | Out-Null
        $img = New-Object Drawing.Bitmap ($r.Ri - $r.L), ($r.B - $r.T)
        [Drawing.Graphics]::FromImage($img).CopyFromScreen($r.L, $r.T, 0, 0, $img.Size)
        $img.Save((Join-Path $Salida 'captura.png'))
    } else { 'Sin captura: la ventana no estaba delante.' }

    $cpu = $p.TotalProcessorTime; Start-Sleep 5; $p.Refresh()
    "Memoria privada: $([math]::Round($p.PrivateMemorySize64/1MB)) MB; residente: $([math]::Round($p.WorkingSet64/1MB)) MB"
    "CPU en reposo: $([math]::Round(($p.TotalProcessorTime - $cpu).TotalMilliseconds / 5000 / [Environment]::ProcessorCount * 100, 2)) % del total"
    if (Test-Path $json) { Get-Content $json -Raw } else { 'Sin resultado dentro del límite.' }
} finally {
    if (-not $p.HasExited) { $p.CloseMainWindow() | Out-Null; if (-not $p.WaitForExit(5000)) { $p.Kill() } }
}
