# Fase 6: Git

Comprobada el 22 de diciembre de 2026 en Windows 11 (i5-8500, Intel UHD 630) con Git 2.56.1. Con el visto bueno del usuario.

![Panel de Git con los cambios de un archivo](cambios.png)

Más capturas: [lado a lado](lado-a-lado.png), [un conflicto](conflicto.png) y [las ramas](ramas.png). La del conflicto y la de lado a lado se tomaron sobre un fondo liso.

## Atajos

Están en el menú Git y en la paleta (Ctrl+Shift+P). Se cambian en Archivo > Ajustes.

| Atajo | Acción |
|---|---|
| Ctrl+Shift+G | Panel de Git |
| Ctrl+Alt+V | Ver los cambios del archivo abierto |
| Ctrl+Alt+K, o Ctrl+Intro en el mensaje | Confirmar |
| Ctrl+Alt+B / Ctrl+Alt+Shift+B | Cambiar de rama / crear una |
| Ctrl+Alt+G | Consultar el servidor, sin tocar tus archivos |
| Ctrl+Alt+L / Ctrl+Alt+S | Recibir / enviar |

En la lista: Intro muestra el cambio, Espacio lo prepara o deja de prepararlo, y Supr lo descarta.

## Cómo funciona

- **Usa tu Git:** Codia llama al Git instalado, con tu configuración, tus credenciales y tus programas automáticos. No pide ni guarda contraseñas, y rechaza las direcciones que llevan una.
- **Confirmar:** si no preparaste nada, confirma todos los cambios. Antes guarda los archivos abiertos.
- **Descartar:** pregunta primero, y lo que había va a la Papelera de reciclaje.
- **Conflictos:** se elige una versión de cada uno, o se edita el archivo. Una fusión a medias se puede continuar o abandonar.
- **Cambios hechos fuera:** lo que hagas en una terminal aparece solo en el panel, en el árbol y en la barra inferior.
- **Sin confianza:** no usa Git hasta que confías en el proyecto, porque un repositorio puede traer programas que Git ejecuta.

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-41 | Ventana real: ver, preparar, confirmar, descartar y elegir rama, también con ratón real sobre el panel, el menú y la barra inferior. Una prueba compara lo que lee Codia con `git status`. Más pruebas con repositorios de verdad: nombres con espacios y tildes, archivos nuevos, eliminados y con otro nombre, y conflictos. |
| RF-42 | Ventana real: enviar, rechazo del servidor, recibir, resolver el conflicto y volver a enviar, con un servidor en una carpeta local. Con un servidor de internet falta probarlo. |
| RNF-01 | Mediana de 10 arranques: 280 ms. |
| RNF-19, RNF-25 | `clippy`, `fmt`, `cargo deny` y `cargo audit` sin errores ni vulnerabilidades. |
| RNF-26 | Cobertura de líneas en `dominio` y `aplicacion`: 96,3 %. |

Con 20.000 archivos y 5.000 cambios, el panel los muestra todos, preparar uno funciona y Codia usa 36 MB de memoria.

En total pasan 262 pruebas automáticas.

## Fallos que se encontraron probando

Todos están corregidos.

- Al pedir los cambios de un archivo recién editado, Codia decía que no tenía ninguno.
- En listas largas, la barra de desplazamiento tapaba los botones de la derecha. El arreglo vale para todas las listas de los paneles.
- En un conflicto, la tercera opción quedaba fuera de la ventana.

## Límites conocidos

- No muestra el historial de confirmaciones ni permite preparar solo unas líneas de un archivo.
- No consulta el servidor por su cuenta: hay que pulsar el botón.
- Una clave SSH con frase de paso necesita el agente de SSH de Windows, porque Codia no la pide.
- Los submódulos aparecen en la lista, pero sus cambios se gestionan abriéndolos como proyecto.

Siguen vigentes los [límites de la fase 5](../fase5/RESULTADOS.md#límites-conocidos).
