# Fase 11: Celery y entrega de la versión 1.1

Comprobada el 22 de diciembre de 2026 en Windows 11 (i5-8500, Intel UHD 630) con Django 6.1.4 y Celery 5.7.0.

![Servidor, worker y beat en marcha](servicios.png)

## Cómo se usa

| Qué | Atajo |
|---|---|
| Iniciar servidor, worker y beat | Ctrl+Alt+Shift+I |
| Iniciar solo el worker | Ctrl+Alt+Shift+W |
| Iniciar solo beat | Ctrl+Alt+Shift+T |
| Detener el que se ve | Shift+F5 |

Cada uno va en su pestaña. En el panel se detiene uno con su cuadrado rojo, o todos a la vez.

El worker usa `--pool=solo` porque Celery no admite Windows de forma oficial. Hace las tareas de una en una.

Si falta `core/celery.py`, Codia enseña el que pide la documentación de Celery y lo crea solo si aceptas. **La conexión con Redis y PostgreSQL la pones tú:** Codia no los instala, configura ni comprueba.

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-56 | Con Celery real, los tres arrancan desde la ventana, escriben en su pestaña y se detienen. También se comprobó que detener uno no toca a los demás. |
| RNF-01 | Mediana de 12 arranques: 279 ms. Con el equipo escaso de memoria, el programa del instalador dio 359 ms. |
| RNF-03 | 48 MB con 10 archivos abiertos. |
| RNF-04 | 0,72 % de CPU de media en 45 segundos. |
| RNF-19, RNF-25 | `clippy` y `fmt` sin avisos; `cargo deny` y `cargo audit` sin errores. |

Pasan 301 pruebas automáticas, más 11 que usan internet y se lanzan aparte.

Memoria, reposo y teclas se midieron con el programa del instalador y el equipo escaso de memoria. Cada tecla costó 12,9 ms de CPU; en la 1.0 fueron 9,5, con la optimización máxima.

## Instalador

`entregas/Codia-1.1.0-instalador.exe`, de 13,3 MB. Lleva la optimización normal, no la máxima que llevó la 1.0: Windows se quedaba sin memoria al compilarla. El programa ocupa 65,7 MB en lugar de 58,1. Para crear el de máxima optimización, cierra otros programas y ejecuta `.\herramientas\crear-instalador.ps1`.

Se comprobó que se crea y lleva la versión correcta. **No se ha instalado**, porque sustituiría la 1.0 de este equipo.

## Fallos que se encontraron probando

Todos están corregidos.

- Al iniciar los tres a la vez, la terminal del servidor quitaba el teclado a la pregunta sobre `celery.py`.
- Al crear una aplicación, el archivo que se abría hacía lo mismo con la pregunta de `INSTALLED_APPS`.
- En el panel, los nombres largos de paquetes quedaban cortados.

## Límites conocidos

- No se probaron tareas con Redis ni datos en PostgreSQL: aquí no hay servidores.
- Sin Redis en marcha o sin configurar, el worker arranca y reintenta la conexión; lo dice en su pestaña.
- beat crea `celerybeat-schedule` en la carpeta del proyecto. Conviene ignorarlo en Git.
- El instalador sigue sin estar firmado.
