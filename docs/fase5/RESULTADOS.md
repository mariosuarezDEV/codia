# Fase 5: pruebas y depuración

Comprobada el 22 de diciembre de 2026 en Windows 11 (i5-8500, Intel UHD 630) con uv 0.14.0, Python 3.15.3 y pytest 9.2.0. Con el visto bueno del usuario.

![Programa detenido en una línea](depurar.png)

Más capturas: [pruebas](pruebas.png), [una prueba depurada](depurar-prueba.png) y [un servidor web con hilos](depurar-servidor.png).

## Atajos

Están en los menús Depurar y Pruebas y en la paleta (Ctrl+Shift+P). Se cambian en Archivo > Ajustes.

| Atajo | Acción |
|---|---|
| F5 | Depurar la configuración elegida o el archivo abierto; si está detenido, continuar |
| F9 / Shift+F9 | Poner o quitar un punto de interrupción / ponerle una condición |
| F10 / F11 / Shift+F11 | Siguiente línea / entrar en la función / salir de ella |
| Ctrl+Alt+F8 | Pausar |
| Shift+F5 | Detener |
| Ctrl+Alt+D | Panel de depuración |
| Ctrl+Shift+U | Panel de pruebas |
| Ctrl+Shift+Y / Ctrl+Alt+I | Ejecutar todas las pruebas / repetir las que fallaron |
| Ctrl+Alt+U / Ctrl+Alt+Y | Ejecutar / depurar la prueba donde está el cursor |

Con el ratón: un clic a la izquierda del número de línea pone o quita un punto, y el botón derecho pide su condición. En el panel de pruebas, Intro va al código o al fallo, Espacio ejecuta y Shift+Espacio depura. En el de depuración, F2 o doble clic cambia un valor y Supr quita un punto o una inspección.

## Cómo funciona

- **Pruebas:** usa pytest si el proyecto lo tiene, las de Django si hay `manage.py`, y si no unittest. Se puede elegir otro. La salida se ve en una terminal, como si las lanzaras tú.
- **Depurador:** es debugpy. Se descarga una sola vez por versión de Python, con tu permiso, y se guarda aparte: no aparece en tu proyecto ni en sus dependencias.
- **Dónde se detiene:** en tus puntos y en los errores no controlados. En las opciones del panel se puede pedir que pare en todas las excepciones o que entre en las bibliotecas.
- **Se recuerda:** los puntos, sus condiciones y las inspecciones se guardan por proyecto. Al editar o cambiar el nombre de un archivo, los puntos siguen a su línea.
- **Sin confianza:** no busca pruebas ni depura hasta que confías en el proyecto, porque ambas cosas ejecutan su código.

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-39 | Ventana real: se ejecutan todas y una sola, y desde el fallo se llega a su línea. Pruebas con pytest, unittest y Django reales. |
| RF-40 | Ventana real: un programa, una prueba y un servidor Django con hilos. Con ratón y teclado reales, la petición web espera en el punto y responde al pulsar F5: `herramientas\probar-botones.ps1` con `-depurar`. Pruebas con debugpy real: condiciones, excepciones, cambiar un valor, pausar, recarga automática de Django, procesos hijos, Flask y programas con dependencias dentro del archivo. |
| RNF-01 | Mediana de 10 arranques: 276 ms. |
| RNF-19, RNF-25 | `clippy`, `fmt`, `cargo deny` y `cargo audit` sin errores ni vulnerabilidades. |
| RNF-26 | Cobertura de líneas en `dominio` y `aplicacion`: 96,6 %. |

En total pasan 241 pruebas automáticas y las 8 con debugpy, pytest y Django de verdad, que se lanzan con `cargo test -p codia-infraestructura --test depuracion_real -- --ignored` y necesitan internet.

## Fallos que se encontraron probando

Todos están corregidos.

- La sesión se guardaba dos veces en cada cambio, aunque los puntos no hubieran cambiado, y retrasaba las copias de lo no guardado.
- Un programa cerrado desde Codia aparecía con «✓», como si hubiera terminado bien.
- El motivo de una prueba omitida se veía en rojo, como un fallo.
- Un archivo de pruebas que llamaba a `sys.exit` al importarse podía cortar la búsqueda.

## Límites conocidos

- Solo se depura un programa a la vez; al empezar otro, pregunta.
- La primera vez que se usa el depurador con cada versión de Python hace falta internet.
- Si editas un archivo mientras se depura, el programa sigue con el código anterior hasta que lo reinicies.
- Un programa que no sea de Python se ejecuta, pero no se depura.
- Los puntos solo se ponen en archivos `.py`.

Siguen vigentes los [límites de la fase 4](../fase4/RESULTADOS.md#límites-conocidos).
