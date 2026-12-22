# Fase 2: edición

Comprobada el 22 de diciembre de 2026 en Windows 11 (i5-8500, Intel UHD 630). Con el visto bueno del usuario.

![Editor](editor.png)

Más capturas: [paneles](paneles.png), [búsqueda](busqueda.png) y [ajustes](ajustes.png).

## Atajos

Todos se pueden cambiar en Archivo > Ajustes (Ctrl+,). La paleta (Ctrl+Shift+P) contiene todas las acciones.

| Atajo | Acción |
|---|---|
| Ctrl+P / Ctrl+Shift+P / Ctrl+G | Abrir archivo por nombre / paleta de acciones / ir a una línea |
| Ctrl+N / Ctrl+Shift+N / Ctrl+Alt+N | Nuevo archivo / carpeta / paquete de Python |
| F2 / Supr, en el árbol | Renombrar / eliminar (a la Papelera) |
| Ctrl+S / Ctrl+Shift+S / Ctrl+W | Guardar / guardar todo / cerrar archivo |
| Ctrl+F / Ctrl+H / F3 / Shift+F3 | Buscar / reemplazar / siguiente / anterior |
| Ctrl+Shift+F | Buscar y reemplazar en el proyecto |
| Ctrl+Shift+C | Comentar o descomentar |
| Ctrl+D / Ctrl+Alt+Arriba o Abajo | Seleccionar la siguiente aparición / agregar un cursor |
| Ctrl+K / Ctrl+J, con Shift para todo | Plegar / desplegar |
| Ctrl+Shift+D / F6 / Ctrl+Tab | Mover a otro panel / cambiar de panel / siguiente archivo |
| Ctrl+B / Ctrl+Shift+E | Mostrar u ocultar el panel lateral / ir al árbol |

Con un proyecto abierto, Ctrl+N crea un archivo. Para crear un proyecto se usa Archivo > Nuevo proyecto.

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-17 | Prueba: avisa de un cambio externo en menos de 1 s y el árbol lo refleja. |
| RF-18 | Ventana real: arrastrar un archivo a otra carpeta y eliminar otra, que apareció en la Papelera. Pruebas: crear, renombrar y mover sin sobrescribir. |
| RF-19 | Ventana real: rechaza `mi paquete` y crea `modelos` con `__init__.py`. |
| RF-20 | Ventana real: dos paneles. Prueba: cerrar con cambios pregunta. |
| RF-21 | Prueba: la muestra con `match`, f-strings anidadas, genéricos y t-strings se analiza sin errores. |
| RF-22 | Una prueba automática por función. |
| RF-23 | Pruebas: en el archivo y en el proyecto, con expresiones regulares; omite `.venv` y lo ignorado. |
| RF-24 | Prueba: cada acción de los menús está en la paleta y responde. |
| RF-25 | Pruebas: recarga si no hay cambios; si los hay, pregunta y conserva las dos versiones. |
| RF-26 | Prueba: guardar sin editar deja los mismos bytes. |
| RF-43 | Ventana real: transparencia. Pruebas: fuente, tamaño y atajos, sin reiniciar. |
| RF-44 | Ventana real: se cerró y volvió con sus pestañas y paneles. |
| RNF-01 | Mediana de 10 arranques: 327 ms. `herramientas\medir-arranque.ps1` |
| RNF-03 | 46 MB privados (87 MB en uso) con 297 archivos de Python en el proyecto y 10 abiertos. `herramientas\medir-editor.ps1` |
| RNF-04 | 0,47 % de CPU de media en 5 minutos, con esos 10 archivos abiertos. Mismo programa de medición. |
| RNF-05 | El trabajo de disco se hace en otros hilos. Escribir en un archivo de 150 KB cuesta 5,9 ms de CPU por tecla. |
| RNF-09 | Pruebas con rutas de más de 260 caracteres, espacios y acentos. |
| RNF-10, RNF-11 | Foto de la pantalla y prueba de contraste mínimo de 4.5:1. |
| RNF-12 | Ventana real, con el interruptor de Codia. Falta probarlo con el de Windows. |
| RNF-14 | Ventana real y pruebas con teclado. |
| RNF-15 | Pruebas: abrir un proyecto no ejecuta nada, y ninguno es de confianza hasta que se confirma. |
| RNF-20 | Prueba: otro programa que lee mientras se guarda nunca ve un archivo a medias. |
| RNF-21 | Ventana real y prueba: lo escrito vuelve tras un cierre brusco. |
| RNF-19, RNF-25 | `clippy`, `fmt`, `cargo deny` y `cargo audit` sin errores ni vulnerabilidades. |
| RNF-26 | Cobertura de líneas en `dominio` y `aplicacion`: 97,2 %. |

## Fallos que se encontraron probando la ventana

Todos están corregidos.

- Las acciones de los menús Editar y Ver no llegaban al editor.
- Esc no cerraba los menús, y los atajos de Codia tapaban a los del menú abierto.
- Pulsar una carpeta la abría, pero no la dejaba elegida: Supr no hacía nada.
- Los diálogos dejaban ver el código a través.
- El error de una expresión regular salía en inglés.
- Con muchas pestañas, la activa podía quedar fuera de la vista.

## Límites conocidos

- `tree-sitter-python` 0.25 no reconoce valores por defecto en los tipos genéricos (`class Caja[T = int]`, Python 3.13): esa parte se colorea mal.
- Con unas comillas triples mal cerradas, el resto del archivo puede perder los colores hasta que las corrijas.
- Los nombres de algunas teclas salen en inglés en los menús (Up, Down, Delete): los pone la biblioteca gráfica.
- Renombrar y Eliminar no muestran su atajo en el menú Editar, porque solo funcionan en el árbol.

## Sin comprobar

La lista está en [`PENDIENTE_PROBAR.md`](../PENDIENTE_PROBAR.md).
