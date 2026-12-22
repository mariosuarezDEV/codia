# RNF-01: tiempo desde que se inicia el proceso hasta la primera pantalla. Mediana de N arranques.
# Uso: cargo build --release; .\herramientas\medir-arranque.ps1
param([int]$Veces = 10)
$exe = Resolve-Path (Join-Path $PSScriptRoot '..\target\release\codia.exe')
# Datos aislados, para no tocar los recientes del usuario.
$datos = Join-Path ([IO.Path]::GetTempPath()) "codia-arranque-$PID"
$roaming, $local = $env:APPDATA, $env:LOCALAPPDATA
$registros = Join-Path $datos 'Codia\registros'
$tiempos = try {
    $env:APPDATA = $env:LOCALAPPDATA = $datos
    New-Item -ItemType Directory -Force $datos | Out-Null
    foreach ($n in 1..$Veces) {
        $app = Start-Process $exe -PassThru
        $limite = (Get-Date).AddSeconds(10)
        do {
            Start-Sleep -Milliseconds 100
            $lineas = @(Get-ChildItem $registros -ErrorAction SilentlyContinue | Get-Content | Select-String 'Primera pantalla visible')
        } until ($lineas.Count -ge $n -or (Get-Date) -gt $limite)
        if ($lineas.Count -lt $n) { $app.Kill(); throw "Codia no mostró su ventana en el arranque $n" }
        $visible = [datetime]::Parse(([regex]'\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d+').Match($lineas[-1]).Value)
        [math]::Round(($visible - $app.StartTime).TotalMilliseconds)
        Start-Sleep -Milliseconds 600
        [void]$app.CloseMainWindow()
        if (-not $app.WaitForExit(5000)) { $app.Kill(); Write-Warning 'Codia no se cerró sola' }
    }
} finally {
    $env:APPDATA, $env:LOCALAPPDATA = $roaming, $local
    Remove-Item $datos -Recurse -Force -ErrorAction SilentlyContinue
}
$orden = $tiempos | Sort-Object
"Arranques (ms): $($tiempos -join ', ')"
"Mediana: $(($orden[[math]::Floor(($Veces - 1) / 2)] + $orden[[math]::Floor($Veces / 2)]) / 2) ms (objetivo: menos de 1000)"
