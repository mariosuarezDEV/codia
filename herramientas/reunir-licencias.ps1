# Reúne en un archivo las licencias de todo lo que va dentro de Codia.
# Uso: .\herramientas\reunir-licencias.ps1 archivo_de_salida
param([Parameter(Mandatory)][string]$Salida)
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
# Solo lo que se incluye en el programa para Windows: ni pruebas ni herramientas de compilación.
$incluidos = cargo tree --manifest-path "$raiz\Cargo.toml" -p codia-interfaz -e normal --target x86_64-pc-windows-msvc --prefix none --format '{p}' |
    ForEach-Object { ($_ -split ' ')[0, 1] -join ' ' } | Sort-Object -Unique
$paquetes = (cargo metadata --manifest-path "$raiz\Cargo.toml" --format-version 1 | ConvertFrom-Json -AsHashtable).packages |
    Where-Object { $_.source -and $incluidos -contains "$($_.name) v$($_.version)" }
$textos = [ordered]@{}
$sin_texto = @()
foreach ($p in $paquetes | Sort-Object { $_.name }, { $_.version }) {
    $nombre = "$($p.name) $($p.version) ($($p.license))"
    $archivos = @(Get-ChildItem (Split-Path $p.manifest_path) -File |
        Where-Object Name -Match '^(licen[cs]e|copying|notice|unlicense|copyright)')
    if (-not $archivos) { $sin_texto += "$nombre $($p.repository)"; continue }
    foreach ($a in $archivos) {
        $texto = (Get-Content $a -Raw).Replace("`r", '').Trim()
        if (-not $textos.Contains($texto)) { $textos[$texto] = [Collections.Generic.List[string]]::new() }
        $textos[$texto].Add($nombre)
    }
}
$linea = '=' * 80
$partes = @("Codia incluye estos componentes de terceros, cada uno con su licencia.`n")
$partes += foreach ($t in $textos.GetEnumerator()) { "$linea`n$($t.Value -join "`n")`n$linea`n`n$($t.Key)`n" }
if ($sin_texto) {
    $partes += "$linea`nEstos componentes indican su licencia, pero no incluyen el texto:`n`n$($sin_texto -join "`n")`n"
}
Set-Content $Salida ($partes -join "`n") -Encoding utf8BOM
"$($paquetes.Count) componentes, $($textos.Count) textos; sin texto: $($sin_texto.Count)"
