# Compila Codia y crea su instalador en target\instalador. Necesita Inno Setup 6.6 o posterior.
# Uso: .\herramientas\crear-instalador.ps1 [-SinCompilar]
param([switch]$SinCompilar)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$raiz = Split-Path $PSScriptRoot
$iscc = "$env:LOCALAPPDATA\Programs", ${env:ProgramFiles(x86)}, $env:ProgramFiles |
    ForEach-Object { "$_\Inno Setup 6\ISCC.exe" } | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Falta Inno Setup: winget install --id JRSoftware.InnoSetup -e' }
if (-not $SinCompilar) { cargo build --profile entrega -p codia-interfaz --manifest-path "$raiz\Cargo.toml" }
$version = (Get-Item "$raiz\target\entrega\codia.exe").VersionInfo.ProductVersion
$destino = New-Item -ItemType Directory -Force "$raiz\target\instalador"
& "$PSScriptRoot\reunir-licencias.ps1" "$destino\licencias.txt"
& $iscc /Q "/DVersion=$version" "$raiz\instalador\codia.iss"
$instalador = Get-Item "$destino\Codia-$version-instalador.exe"
'{0}: {1:N1} MB' -f $instalador.FullName, ($instalador.Length / 1MB)
"SHA-256: $((Get-FileHash $instalador).Hash)"
