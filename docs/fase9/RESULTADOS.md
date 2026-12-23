# Fase 9: archivos .env y 1Password

Comprobada el 22 de diciembre de 2026 en Windows 11, con un 1Password **simulado**. Con el real falta tu permiso; está en [`PENDIENTES.md`](../../PENDIENTES.md).

![Sugerencias con los nombres del .env](sugerencias.png)

## Cómo se usa

| Qué | Cómo |
|---|---|
| Ver los nombres | Abre comillas en `os.getenv(`, `os.environ[`, `env(` o `config(` |
| Ir a su línea | F12 o Ctrl y clic sobre el nombre |
| Crear `.env.example` | Ctrl+Alt+Shift+E |
| Crear una variable desde 1Password | Ctrl+Alt+Shift+P, o el botón «1Password» que sale al abrir un `.env` |
| Órdenes de `op` para la terminal | Ctrl+Alt+Shift+K |

- Codia lee los `.env*` de la carpeta principal. Si un nombre se repite, manda el de `.env`.
- Avisa si usas un nombre que no está en ningún `.env` ni en Windows. No avisa si hay un valor de reserva, como en `os.getenv("X", "y")`, ni si el proyecto no tiene ningún `.env`.
- Avisa si Git va a guardar un `.env` y ofrece ignorarlo.

## 1Password

Es opcional: sin él, los `.env` normales funcionan igual y Codia no lo menciona.

Para crear una variable eliges la bóveda, el elemento y el campo, y le pones nombre. Codia la escribe en el `.env` y lo crea si no existe. Nunca reemplaza un valor sin preguntar.

![Elementos de una bóveda](elegir.png)

El nombre que propone sale del elemento y del campo. Si el cursor está en una variable vacía del `.env`, o en un `os.getenv("NOMBRE")` del código, propone ese nombre.

Las órdenes para la terminal son opcionales: la que elijas queda escrita, sin ejecutarse.

Si un valor es una referencia `op://bóveda/elemento/campo`, Codia ejecuta, depura y prueba con `op run`. 1Password pide permiso y entrega los secretos directamente al programa. Codia no los ve ni los escribe en el disco.

![Referencia insertada](referencia.png)

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-48 | Pruebas de ventana: sugiere al abrir comillas, escribe solo el nombre, avisa del que falta, retira el aviso al agregarlo y F12 va a su línea. |
| RF-49 | Pruebas de `.env.example` y del selector: ningún valor aparece. El lector descarta los valores y solo guarda el nombre, la línea y si es una referencia. |
| RF-50 | Prueba con un `op` simulado: las referencias solo se resuelven para el programa, un `.env` normal no pasa por él y, sin `op`, se explica qué falta. |
| RF-57 | Pruebas de ventana: crear el `.env` desde cero, rellenar una variable vacía, reemplazar con confirmación, crear desde el código, volver a la bóveda y escribir una orden en la terminal. |
| RF-51 | Prueba con un repositorio de Git real. |

## Límites conocidos

- Con 1Password, la salida del programa pasa por `op`, que tapa los secretos si aparecen. Falta comprobar con el real que las consolas interactivas siguen respondiendo bien.
- Solo se miran los `.env` de la carpeta principal.
- Si editas un `.env` y no lo guardas, Codia conserva una copia en su carpeta de datos para recuperarlo tras un cierre inesperado, como con cualquier archivo. Si escribes ahí una contraseña, estará en esa copia; con referencias de 1Password no hay nada que proteger.
