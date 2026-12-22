"""Ayudante de Codia: descubre y ejecuta las pruebas de un proyecto con su propio Python.

Recibe un archivo JSON con el pedido y cuenta lo que pasa en otro, con un suceso JSON por línea.
Así lo que escriban las pruebas nunca se mezcla con lo que lee Codia. Funciona desde Python 3.8.
"""

import importlib.util
import json
import os
import re
import sys
import threading
import time
import traceback
import unittest

AQUI = os.path.dirname(os.path.abspath(__file__))
RAIZ = os.getcwd()
# De mejor a peor: una prueba con varias partes se queda con lo peor que le pasó.
ESTADOS = ["bien", "omitida", "mal", "error"]
MENSAJE_MAXIMO = 4000


class Relato:
    def __init__(self, ruta):
        self.archivo = open(ruta, "a", encoding="utf-8", newline="\n")
        self.turno = threading.Lock()

    def __call__(self, suceso, **datos):
        linea = json.dumps(dict(datos, suceso=suceso), ensure_ascii=True)
        with self.turno:
            self.archivo.write(linea + "\n")
            self.archivo.flush()


def es_propio(ruta):
    """Si un archivo es del proyecto y no de una biblioteca."""
    ruta = os.path.normcase(os.path.abspath(ruta))
    raiz = os.path.normcase(RAIZ) + os.sep
    entorno = os.path.normcase(os.path.abspath(sys.prefix)) + os.sep
    return ruta.startswith(raiz) and not ruta.startswith(entorno) and "site-packages" not in ruta


def ultimo_propio(lugares):
    """El último lugar del proyecto por el que pasó un fallo: ahí está lo que hay que mirar."""
    lugares = [(os.path.abspath(ruta), linea) for ruta, linea in lugares if linea]
    propios = [lugar for lugar in lugares if es_propio(lugar[0])]
    return (propios or lugares or [(None, None)])[-1]


def lugares_en(texto):
    encontrados = re.findall(r'File "([^"]+)", line (\d+)', texto)
    # pytest los escribe a su manera: `carpeta\archivo.py:3: in función`.
    encontrados += re.findall(r"^(\S.*?\.py):(\d+): ", texto, re.MULTILINE)
    return [(ruta, int(linea)) for ruta, linea in encontrados]


def lugares_de(error):
    lugares = [(marco.filename, marco.lineno) for marco in traceback.extract_tb(error.__traceback__)]
    if isinstance(error, SyntaxError) and error.filename:
        lugares.append((error.filename, error.lineno))
    return lugares


def resumir(texto):
    texto = str(texto).strip()
    return texto if len(texto) <= MENSAJE_MAXIMO else texto[:MENSAJE_MAXIMO] + "…"


class Marcador:
    """Junta las partes de cada prueba y cuenta el resultado una sola vez."""

    def __init__(self, relato):
        self.relato = relato
        self.abiertas = {}

    def empezar(self, prueba):
        self.abiertas[prueba] = {"estado": "bien", "inicio": time.perf_counter()}
        self.relato("empieza", id=prueba)

    def anotar(self, prueba, estado, mensaje=None, lugar=(None, None)):
        datos = self.abiertas.setdefault(prueba, {"estado": "bien", "inicio": time.perf_counter()})
        if ESTADOS.index(estado) > ESTADOS.index(datos["estado"]):
            datos.update(estado=estado, mensaje=mensaje, archivo=lugar[0], linea=lugar[1])

    def acabar(self, prueba):
        datos = self.abiertas.pop(prueba, None)
        if datos:
            datos["segundos"] = time.perf_counter() - datos.pop("inicio")
            self.relato("acaba", id=prueba, **datos)


# pytest ----------------------------------------------------------------------------------


class ComplementoPytest:
    def __init__(self, relato):
        self.relato = relato
        self.marcador = Marcador(relato)
        self.carpeta = RAIZ

    def pytest_configure(self, config):
        # Los nombres de pytest parten de su carpeta raíz, que puede no ser la del proyecto.
        self.carpeta = str(getattr(config, "rootpath", None) or config.rootdir)

    def nombre(self, nodo):
        archivo, separador, resto = nodo.partition("::")
        ruta = os.path.join(self.carpeta, archivo)
        try:
            archivo = os.path.relpath(ruta, RAIZ).replace(os.sep, "/")
        except ValueError:  # Está en otra unidad.
            archivo = ruta
        return archivo + separador + resto

    def lugar(self, informe):
        """Lugares de un fallo, según lo que pytest escribió de él."""
        largo = informe.longrepr
        lugares = []
        for cadena in getattr(largo, "chain", None) or [[getattr(largo, "reprtraceback", None)]]:
            for entrada in getattr(cadena[0], "reprentries", []):
                sitio = getattr(entrada, "reprfileloc", None)
                if sitio:
                    lugares.append((os.path.join(RAIZ, sitio.path), sitio.lineno))
                else:
                    lugares += lugares_en("\n".join(getattr(entrada, "lines", [])))
        golpe = getattr(largo, "reprcrash", None)
        if golpe and not any(es_propio(ruta) for ruta, _ in lugares):
            lugares.append((golpe.path, golpe.lineno))
        return ultimo_propio(lugares or lugares_en(str(largo)))

    def mensaje(self, informe):
        golpe = getattr(informe.longrepr, "reprcrash", None)
        if golpe:
            return resumir(golpe.message)
        if isinstance(informe.longrepr, tuple):
            return resumir(informe.longrepr[2])
        # Las últimas líneas marcadas con «E» son el error.
        texto = str(informe.longrepr)
        marcadas = [linea[1:].strip() for linea in texto.splitlines() if linea.startswith("E ")]
        return resumir("\n".join(marcadas) or texto)

    def pytest_collectreport(self, report):
        if report.failed:
            archivo, linea = self.lugar(report)
            if archivo is None and report.nodeid:
                nodo = report.nodeid.partition("::")[0]
                archivo = os.path.normpath(os.path.join(self.carpeta, nodo))
            self.relato("ilegible", archivo=archivo, linea=linea, mensaje=self.mensaje(report))

    def pytest_collection_finish(self, session):
        if not session.config.option.collectonly:
            return
        for item in session.items:
            # Con pytest anterior al 7 la clase va acompañada de una «Instance» sin nombre propio.
            clases = [n.name for n in item.listchain() if type(n).__name__ in CLASES_PYTEST]
            archivo, linea, _ = item.location
            self.relato(
                "prueba",
                id=self.nombre(item.nodeid),
                nombre=item.name,
                clases=clases,
                archivo=os.path.abspath(os.path.join(self.carpeta, archivo)),
                linea=None if linea is None else linea + 1,
            )

    def pytest_runtest_logstart(self, nodeid, location):
        self.marcador.empezar(self.nombre(nodeid))

    def pytest_runtest_logreport(self, report):
        prueba = self.nombre(report.nodeid)
        if report.failed:
            estado = "mal" if report.when == "call" else "error"
            self.marcador.anotar(prueba, estado, self.mensaje(report), self.lugar(report))
        elif report.skipped and not hasattr(report, "wasxfail"):
            motivo = self.mensaje(report).removeprefix("Skipped: ")
            self.marcador.anotar(prueba, "omitida", motivo)

    def pytest_runtest_logfinish(self, nodeid, location):
        self.marcador.acabar(self.nombre(nodeid))


CLASES_PYTEST = ("Class", "UnitTestCase", "DescribeBlock")


def con_pytest(pedido, relato):
    import pytest

    argumentos = []
    descubrir = pedido["accion"] == "descubrir"
    if descubrir:
        argumentos += ["--collect-only", "--quiet"]
    else:
        # Un archivo que no se puede importar no impide probar los demás.
        argumentos.append("--continue-on-collection-errors")
    # Repartir el trabajo entre procesos o medir la cobertura estorba al depurar y al descubrir.
    if (descubrir or pedido.get("depurar")) and importlib.util.find_spec("xdist"):
        argumentos.append("-n0")
    if (descubrir or pedido.get("depurar")) and importlib.util.find_spec("pytest_cov"):
        argumentos.append("--no-cov")
    argumentos += pedido.get("pruebas") or []
    codigo = pytest.main(argumentos, plugins=[ComplementoPytest(relato)])
    # Que no haya pruebas no es un fallo.
    return 0 if codigo == 5 else int(codigo)


# unittest y Django -----------------------------------------------------------------------


def pruebas_de(conjunto):
    for prueba in conjunto:
        if isinstance(prueba, unittest.TestSuite):
            yield from pruebas_de(prueba)
        elif prueba is not None:
            yield prueba


def es_fallida(prueba):
    """unittest pone una prueba falsa en el lugar de cada módulo que no pudo importar."""
    return type(prueba).__name__ == "_FailedTest"


def describir(prueba):
    metodo = getattr(prueba, getattr(prueba, "_testMethodName", ""), None)
    while hasattr(metodo, "__wrapped__"):
        metodo = metodo.__wrapped__
    codigo = getattr(getattr(metodo, "__func__", metodo), "__code__", None)
    clase = type(prueba)
    modulo = sys.modules.get(clase.__module__)
    archivo = getattr(modulo, "__file__", None)
    linea = None
    # Un método heredado está en otro archivo: la prueba se muestra en el de su clase.
    if codigo and archivo and os.path.normcase(codigo.co_filename) == os.path.normcase(archivo):
        linea = codigo.co_firstlineno
    archivo = archivo or (codigo and codigo.co_filename)
    return {
        "id": prueba.id(),
        "nombre": getattr(prueba, "_testMethodName", prueba.id()),
        "clases": [clase.__qualname__],
        "archivo": os.path.abspath(archivo) if archivo else None,
        "linea": linea,
    }


def contar_descubiertas(conjunto, relato):
    for prueba in pruebas_de(conjunto):
        if es_fallida(prueba):
            texto = str(getattr(prueba, "_exception", prueba.id())).strip()
            archivo, linea = ultimo_propio(lugares_en(texto))
            if archivo is None:
                archivo = os.path.join(RAIZ, *prueba.id().split(".")[3:]) + ".py"
            mensaje = resumir(texto.splitlines()[-1])
            relato("ilegible", archivo=archivo, linea=linea, mensaje=mensaje)
        else:
            relato("prueba", **describir(prueba))


def resultado_para(marcador, pendientes, base=unittest.TextTestResult):
    """Clase de resultado que, además de escribir como siempre, lo cuenta a Codia."""

    def anotar(prueba, estado, error):
        mensaje = resumir(f"{error[0].__name__}: {error[1]}")
        lugar = ultimo_propio(lugares_de(error[1]))
        identificador = prueba.id()
        if hasattr(prueba, "_testMethodName"):
            return marcador.anotar(identificador, estado, mensaje, lugar)
        # Falló la preparación de una clase o de un módulo: ninguna de sus pruebas se ejecuta.
        grupo = re.search(r"\(([\w.]+)\)", identificador)
        for otra in pendientes:
            if grupo and otra.startswith(grupo.group(1) + "."):
                marcador.anotar(otra, "error", mensaje, lugar)
                marcador.acabar(otra)

    class Resultado(base):
        def startTest(self, test):
            marcador.empezar(test.id())
            super().startTest(test)

        def stopTest(self, test):
            super().stopTest(test)
            marcador.acabar(test.id())

        def addFailure(self, test, err):
            super().addFailure(test, err)
            anotar(test, "mal", err)

        def addError(self, test, err):
            super().addError(test, err)
            anotar(test, "error", err)

        def addSkip(self, test, reason):
            super().addSkip(test, reason)
            if hasattr(test, "_testMethodName"):
                marcador.anotar(test.id(), "omitida", reason)

        def addUnexpectedSuccess(self, test):
            super().addUnexpectedSuccess(test)
            marcador.anotar(test.id(), "mal", "Se esperaba que fallara y no falló")

        def addSubTest(self, test, subtest, err):
            super().addSubTest(test, subtest, err)
            if err is not None:
                fallo = issubclass(err[0], test.failureException)
                anotar(test, "mal" if fallo else "error", err)

    return Resultado


def con_unittest(pedido, relato):
    cargador = unittest.TestLoader()
    conjunto = cargador.discover(".")
    if not any(True for _ in pruebas_de(conjunto)):
        # Una carpeta de pruebas sin `__init__.py` solo se encuentra empezando en ella.
        for carpeta in ("tests", "test"):
            if os.path.isdir(carpeta) and not os.path.exists(os.path.join(carpeta, "__init__.py")):
                conjunto.addTests(cargador.discover(carpeta))
    if pedido["accion"] == "descubrir":
        contar_descubiertas(conjunto, relato)
        return 0
    elegidas = set(pedido.get("pruebas") or [])
    if elegidas:
        conjunto = unittest.TestSuite(p for p in pruebas_de(conjunto) if p.id() in elegidas)
    pendientes = [p.id() for p in pruebas_de(conjunto)]
    clase = resultado_para(Marcador(relato), pendientes)
    resultado = unittest.TextTestRunner(verbosity=2, resultclass=clase).run(conjunto)
    return 0 if resultado.wasSuccessful() else 1


def ajustes_de_django():
    """Módulo de ajustes que usa `manage.py`."""
    try:
        with open("manage.py", encoding="utf-8") as archivo:
            texto = archivo.read()
    except OSError:
        return None
    patron = r"""DJANGO_SETTINGS_MODULE["']\s*(?:,|\]\s*=)\s*["']([\w.]+)["']"""
    encontrado = re.search(patron, texto)
    return encontrado and encontrado.group(1)


def con_django(pedido, relato):
    ajustes = ajustes_de_django()
    if ajustes:
        os.environ.setdefault("DJANGO_SETTINGS_MODULE", ajustes)
    import django
    from django.conf import settings
    from django.test.utils import get_runner

    django.setup()
    base = get_runner(settings)
    if pedido["accion"] == "descubrir":
        contar_descubiertas(base(verbosity=0, interactive=False).build_suite([]), relato)
        return 0
    marcador, pendientes = Marcador(relato), []

    class Corredor(base):
        def build_suite(self, *args, **kwargs):
            conjunto = super().build_suite(*args, **kwargs)
            pendientes.extend(p.id() for p in pruebas_de(conjunto))
            return conjunto

        def get_resultclass(self):
            propia = super().get_resultclass() or unittest.TextTestResult
            return resultado_para(marcador, pendientes, propia)

    fallos = Corredor(verbosity=2).run_tests(pedido.get("pruebas") or [])
    return 1 if fallos else 0


# Principal -------------------------------------------------------------------------------

MARCOS = {"pytest": con_pytest, "unittest": con_unittest, "django": con_django}


def disponibles():
    presentes = [m for m in ("pytest", "django") if importlib.util.find_spec(m)]
    if not os.path.exists("manage.py") and "django" in presentes:
        presentes.remove("django")
    return presentes + ["unittest"]


def elegir(presentes):
    # Las pruebas de Django necesitan su base de datos: pytest solo la prepara con pytest-django.
    if "django" in presentes and not importlib.util.find_spec("pytest_django"):
        return "django"
    return "pytest" if "pytest" in presentes else "unittest"


def main():
    with open(sys.argv[1], encoding="utf-8") as archivo:
        pedido = json.load(archivo)
    # Como con `python -m`: se importa desde el proyecto y no desde esta carpeta.
    sys.path[:] = [RAIZ] + [p for p in sys.path if os.path.abspath(p or RAIZ) not in (AQUI, RAIZ)]
    relato = Relato(pedido["relato"])
    presentes = disponibles()
    marco = pedido.get("marco") or elegir(presentes)
    relato("marco", nombre=marco, disponibles=presentes)
    if marco not in presentes:
        relato("fin", codigo=1)
        return 1
    sys.argv = [marco]
    try:
        codigo = MARCOS[marco](pedido, relato)
    except (Exception, SystemExit) as error:
        archivo, linea = ultimo_propio(lugares_de(error))
        mensaje = resumir(f"{type(error).__name__}: {error}")
        relato("ilegible", archivo=archivo, linea=linea, mensaje=mensaje)
        traceback.print_exc()
        codigo = 1
    relato("fin", codigo=codigo)
    return codigo


if __name__ == "__main__":
    sys.exit(main())
