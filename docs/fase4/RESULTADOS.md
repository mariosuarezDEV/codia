# Fase 4: ejecución, dependencias y terminal

Comprobada el 22 de diciembre de 2026 en Windows 11 (i5-8500, Intel UHD 630) con uv 0.14.0 y Python 3.15.3. Con el visto bueno del usuario.

![Programa ejecutado desde Codia](ejecutar.png)

Más capturas: [dependencias](dependencias.png), [configuraciones](configuraciones.png), [terminal](terminal.png) y [versión de Python](python.png).

## Atajos

Están en el menú Ejecutar y en la paleta (Ctrl+Shift+P). Se cambian en Archivo > Ajustes.

| Atajo | Acción |
|---|---|
| Ctrl+F5 / Ctrl+Shift+F5 | Ejecutar la configuración elegida / el archivo abierto |
| Shift+F5 | Detener; si el programa no hace caso, se cierra a los 5 segundos o al pulsarlo otra vez |
| Ctrl+Alt+F5 | Configuraciones de ejecución: argumentos, variables y archivo `.env` |
| Ctrl+Shift+X | Dependencias |
| Ctrl+Alt+P | Cambiar la versión de Python |
| Ctrl+Alt+T / Ctrl+Shift+T / Ctrl+Alt+W | Terminal nueva / mostrar u ocultar / cerrar |
| Ctrl+Shift+C / Ctrl+Shift+V / Ctrl+Shift+L | En la terminal: copiar / pegar / limpiar |
| Ctrl y clic | En la terminal: abrir un enlace o el archivo de un error en su línea |

Mientras un programa está en marcha, las teclas como Ctrl+C, Ctrl+P o F2 son suyas. Al terminar vuelven a ser atajos de Codia.

## Cómo trata cada proyecto

- **Con uv:** ejecuta con `uv run` y gestiona las dependencias con `uv add`, `uv remove`, `uv lock` y `uv sync`.
- **Sin uv:** usa el entorno que ya tenga y no crea ni cambia archivos. Para pasarlo a uv hay que pedirlo y confirmarlo.
- **Sin confianza:** no ejecuta nada hasta que confías en el proyecto.

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-34 | Ventana real: dos terminales, Python interactivo con colores y Ctrl+C. Pruebas con programas reales. |
| RF-35 | Ventana real: un servidor con un proceso hijo que ignora Ctrl+C; al detenerlo, y al cerrar Codia, no queda ninguno. Prueba con uv: argumentos con espacios y comillas, variables y código de salida. Ratón real sobre los botones de la barra de título, con un servidor Django: `herramientas\probar-botones.ps1`. |
| RF-36 | Prueba con uv: tras agregar y quitar, `pyproject.toml` y `uv.lock` son idénticos a los que deja uv en la terminal. Tras actualizar un paquete o todos, también `uv.lock`. |
| RF-37 | Prueba con uv: el entorno se vuelve a crear con sus dependencias. Prueba: sin confirmar no se toca nada, y si falla vuelve el anterior. |
| RF-38 | Prueba con uv: un proyecto con `requirements.txt` y `venv` se ejecuta con sus paquetes y su carpeta queda igual. Al aceptar pasarlo a uv, conserva sus dependencias. |
| RNF-01 | Mediana de 10 arranques: 302 ms. |
| RNF-03 | 45 MB privados con 10 archivos abiertos, sin contar el analizador. En la fase 3 eran 33 MB. |
| RNF-04 | 0,57 % de CPU de media en 1 minuto. |
| RNF-05 | 7,6 ms de CPU por tecla. La terminal muestra unas 12 800 líneas por segundo y la ventana sigue respondiendo (versión de desarrollo). |
| RNF-19, RNF-25 | `clippy`, `fmt`, `cargo deny` y `cargo audit` sin errores ni vulnerabilidades. |
| RNF-26 | Cobertura de líneas en `dominio` y `aplicacion`: 96,4 %. |

Las pruebas con uv de verdad se lanzan con `cargo test -p codia-infraestructura -- --ignored`. Necesitan internet.

## Fallos que se encontraron probando

Todos están corregidos.

- Los botones de ejecutar y detener no respondían al ratón (lo encontró el usuario): Windows los trataba como zona para arrastrar la ventana.
- En un proyecto sin uv, abrir Dependencias dejaba el teclado sin responder.
- Ctrl+C no llegaba a los programas si Codia se abría desde ciertas consolas.
- La lista de versiones de Python repetía nombres y marcaba dos como «En uso».
- Con el programa ya terminado, la terminal seguía quedándose con atajos como Ctrl+P.
- Un borrado a medias del entorno anterior podía confundirse después con un entorno válido.

## Límites conocidos

- Solo se reconocen entornos que estén dentro del proyecto; no los de conda ni los que Poetry guarda aparte.
- Al volver a crear el entorno se pierden los paquetes instalados a mano y los extras: solo vuelve lo declarado y lo habitual de uv.
- Con el equipo muy ocupado, una salida enorme va más lenta: compilando a la vez bajó a unas 1 400 líneas por segundo.
- Cada terminal conserva las últimas 5 000 líneas.

Siguen vigentes los [límites de la fase 3](../fase3/RESULTADOS.md#límites-conocidos).
