import sys
out, bloques = sys.argv[1], int(sys.argv[2])
base = '''
@dataclass(frozen=True)
class Pedido{n}[T]:
    """Pedido número {n}: ñandú, acción."""
    total: float = {n}.5
    notas: list[str] = field(default_factory=list)

    def calcular(self, extra: T | None = None) -> float:
        resultado = self.total * 2
        for indice, nota in enumerate(self.notas):
            if nota.startswith("a"):
                resultado += indice
            else:
                resultado -= 1
        return resultado

    async def describir(self, orden: dict[str, int]) -> str:
        match orden:
            case {{"tipo": 1, **resto}}:
                return f"{{self.total:.2f}} {{f'{{len(resto)}}'}}"
            case _:
                return "vacío"


def crear_{n}(cantidad: int) -> list[Pedido{n}[int]]:
    # Crea varios pedidos de ejemplo
    return [Pedido{n}(total=i) for i in range(cantidad)]
'''
with open(out, 'w', encoding='utf-8', newline='\n') as f:
    f.write('from dataclasses import dataclass, field\n')
    for n in range(bloques): f.write(base.format(n=n))
