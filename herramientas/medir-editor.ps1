# RNF-03 y RNF-04: memoria con un proyecto abierto y CPU en reposo; además, CPU por tecla.
# Uso: .\herramientas\medir-editor.ps1 carpeta_de_proyecto carpeta_de_datos [segundos_de_reposo]
# Abre los archivos de la sesión guardada en carpeta_de_datos, que se prepara con demo.sh.
param([Parameter(Mandatory)][string]$Proyecto, [Parameter(Mandatory)][string]$Datos, [int]$Reposo = 300)
Add-Type 'using System; using System.Runtime.InteropServices; public class Teclado {
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l); }'
$exe = Resolve-Path (Join-Path $PSScriptRoot '..\target\release\codia.exe')
$Datos = (Resolve-Path $Datos).Path
$roaming, $local = $env:APPDATA, $env:LOCALAPPDATA
$env:APPDATA, $env:LOCALAPPDATA = "$Datos\Roaming", "$Datos\Local"
try { $app = Start-Process $exe -ArgumentList "`"$((Resolve-Path $Proyecto).Path)`"" -PassThru }
finally { $env:APPDATA, $env:LOCALAPPDATA = $roaming, $local }
function Read-Cpu { $app.Refresh(); $app.TotalProcessorTime.TotalMilliseconds }
try {
    Start-Sleep -Seconds 12
    $app.Refresh()
    'Memoria: {0:N0} MB privados, {1:N0} MB en uso (objetivo: menos de 300)' -f ($app.PrivateMemorySize64 / 1MB), ($app.WorkingSet64 / 1MB)
    $antes = Read-Cpu
    Start-Sleep -Seconds $Reposo
    'Reposo: {0:N2} % de CPU en {1} s (objetivo: menos de 1)' -f ((Read-Cpu) - $antes | ForEach-Object { $_ / ($Reposo * 10) / [Environment]::ProcessorCount }), $Reposo
    # Las teclas van directas a la ventana de Codia: nunca llegan a otro programa.
    $antes = Read-Cpu
    foreach ($n in 1..200) {
        [void][Teclado]::PostMessage($app.MainWindowHandle, 0x100, [IntPtr]0x41, [IntPtr]0x1E0001)
        [void][Teclado]::PostMessage($app.MainWindowHandle, 0x101, [IntPtr]0x41, [IntPtr]0xC01E0001)
        Start-Sleep -Milliseconds 50
    }
    'Escritura: {0:N1} ms de CPU por tecla, sumando todos los hilos' -f (((Read-Cpu) - $antes) / 200)
    $app.Refresh()
    'Memoria tras escribir: {0:N0} MB privados' -f ($app.PrivateMemorySize64 / 1MB)
}
finally { if (-not $app.HasExited) { $app.Kill() } }
