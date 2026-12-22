"""Ayudante de Codia: ejecuta un programa instalado en el entorno, como `uvicorn` o `flask`, dentro
de este mismo Python. Hace falta para depurarlo: su `.exe` abriría otro proceso.
"""

import importlib.metadata
import importlib.util
import os
import runpy
import sys

AQUI = os.path.dirname(os.path.abspath(__file__))


def entradas():
    todas = importlib.metadata.entry_points()
    if hasattr(todas, "select"):
        return [*todas.select(group="console_scripts"), *todas.select(group="gui_scripts")]
    # Antes de Python 3.10 era un diccionario.
    return [*todas.get("console_scripts", []), *todas.get("gui_scripts", [])]


def main():
    nombre, argumentos = sys.argv[1], sys.argv[2:]
    sys.path[:] = [p for p in sys.path if os.path.abspath(p or ".") != AQUI]
    if nombre.lower().endswith(".exe"):
        nombre = nombre[:-4]
    programa = os.path.join(sys.prefix, "Scripts", nombre)
    for entrada in entradas():
        if entrada.name.lower() != nombre.lower():
            continue
        paquete = entrada.value.partition(":")[0].partition(".")[0]
        # Con `python -m`, los servidores que se recargan solos saben volver a iniciarse.
        if paquete == nombre and importlib.util.find_spec(f"{paquete}.__main__"):
            sys.path.insert(0, os.getcwd())
            sys.argv = [nombre, *argumentos]
            runpy.run_module(paquete, run_name="__main__", alter_sys=True)
            return
        sys.argv = [programa, *argumentos]
        sys.exit(entrada.load()())
    for ruta in (programa, programa + ".py"):
        if os.path.isfile(ruta):
            sys.argv = [ruta, *argumentos]
            runpy.run_path(ruta, run_name="__main__")
            return
    sys.exit(f"Codia: «{nombre}» no es un programa de Python de este proyecto y no se puede depurar.")


if __name__ == "__main__":
    main()
