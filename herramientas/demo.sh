#!/usr/bin/env bash
# Maneja la ventana real de Codia con una lista de órdenes, despacio para poder seguirla.
# Uso: herramientas/demo.sh carpeta_de_proyecto carpeta_de_datos archivo_de_ordenes
# Los datos del usuario no se tocan: la configuración y las sesiones van a carpeta_de_datos.
set -euo pipefail
cd "$(dirname "$0")/.."
proyecto=$(cygpath -w "$1") datos=$(cygpath -aw "$2") ordenes=$3
mkdir -p "$2/Roaming" "$2/Local"
vistas() { cat "$carpeta"/* 2>/dev/null | grep -c 'uv: ' || true; }
carpeta=$2/Local/Codia/registros
antes=$(vistas)
{
    # El primer arranque después de compilar es más lento: Windows analiza el ejecutable.
    until (($(vistas) > antes)); do sleep 0.3; done
    sleep 1.5
    while IFS= read -r orden; do
        [[ -z $orden || $orden == \#* ]] && continue
        echo "$orden"
        sleep "${PAUSA:-0.9}"
    done <"$ordenes"
    echo quit
    sleep 1
} | APPDATA="$datos\\Roaming" LOCALAPPDATA="$datos\\Local" GPUI_KIT_DRIVER=stdin \
    GPUI_KIT_DRIVER_FOREGROUND=1 target/debug/codia.exe "$proyecto"
