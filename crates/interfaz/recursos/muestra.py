"""Muestra de sintaxis reciente de Python para comprobar el resaltado."""

import asyncio
from dataclasses import dataclass
from string.templatelib import Template

type Pares[T] = list[tuple[str, T]]


@dataclass(slots=True)
class Caja[T: (int, str)]:
    valor: T

    def abrir[**P](self, *args: P.args, **kwargs: P.kwargs) -> T:
        return self.valor


def describir(dato: object) -> str:
    match dato:
        case {"nombre": str(nombre), **resto} if resto:
            return f"{nombre!r:>{10}} {f'{len(resto)} {"más"}'}"
        case [primero, *_] | (primero, _):
            return f"{primero=}"
        case Caja(valor=int() | str() as v):
            return rf"\d{v}"
        case _:
            return "año ñ €"


def plantilla(nombre: str) -> Template:
    return t"Hola {nombre!s} {1 + 1:.2f}"


async def principal() -> None:
    try:
        async with asyncio.TaskGroup() as grupo:
            tareas = [grupo.create_task(asyncio.sleep(i)) for i in range(0x1F)]
    except* (ValueError, TypeError) as errores:
        print(errores.exceptions)
    except* OSError:
        raise
    if (n := len(tareas)) > 1_000:
        print(n, sep="", end="\n")
    lambda x, /, y, *, z: x @ y**z
