# Fase 3: ayuda para escribir Python

Comprobada el 22 de diciembre de 2026 en Windows 11 (i5-8500, Intel UHD 630). Con el visto bueno del usuario.

![Sugerencias de un paquete recién instalado](sugerencias.png)

Más capturas: [errores](errores.png), [referencias](referencias.png) y [renombrado](renombrar.png).

## Qué necesita

- **basedpyright**, que sugiere código y encuentra errores, y **ruff**, que da formato. Si faltan, Codia ofrece instalarlos con uv.
- **Que confíes en el proyecto.** Para saber qué paquetes hay, el análisis ejecuta el Python del proyecto. Sin confianza solo se puede ver y editar.

## Atajos

Están en el menú Código y en la paleta (Ctrl+Shift+P). Se cambian en Archivo > Ajustes.

| Atajo | Acción |
|---|---|
| Tab o Intro / Ctrl+Espacio | Aceptar la sugerencia / pedir sugerencias |
| Ctrl+I / Ctrl+Shift+Espacio | Ver documentación / ver parámetros |
| F12 / Shift+F12 | Ir a la definición / buscar referencias |
| Alt+Izquierda / Alt+Derecha | Volver al sitio anterior / ir al siguiente |
| F2, en el código | Renombrar en todo el proyecto |
| Ctrl+Alt+Z | Deshacer el último cambio de nombre en todos los archivos |
| F8 / Shift+F8 / Ctrl+Shift+M | Problema siguiente / anterior / mostrar el panel de problemas |
| Ctrl+. | Corregir el problema, por ejemplo agregando la importación |
| Shift+Alt+F / Shift+Alt+O | Dar formato / ordenar importaciones |
| Ctrl+Alt+R | Reiniciar el análisis |

Alt+Izquierda y Alt+Derecha ya no saltan de palabra en palabra; para eso está Ctrl con las flechas.

Dar formato al guardar está desactivado. Se activa en Archivo > Ajustes.

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-27 | Ventana real: con Codia abierta, `uv add httpx` y `httpx.` ofrece sus miembros sin reiniciar. |
| RF-28 | Ventana real: completar `Pat` escribe `Path` y agrega `from pathlib import Path`. Prueba: se deshace en un paso. |
| RF-29 | Prueba con el analizador real: `import inventado` se marca y el error desaparece al corregirlo. Ventana real: panel de problemas y F8. |
| RF-30 | Ventana real: documentación y parámetros de una función propia. Prueba con el analizador real: `json.dumps`. |
| RF-31 | Ventana real: definición, referencias y renombrado en dos archivos, con la lista de archivos antes de cambiar nada. Ventana real y prueba: se deshace. |
| RF-32 | Ventana real: formato e importaciones. Pruebas: respeta la configuración de ruff del proyecto y, al guardar, un error de sintaxis no impide guardar. |
| RF-33 | Ventana real: se cerró el analizador a la fuerza mientras se escribía. No se perdió nada y volvió solo. |
| RNF-01 | Mediana de 10 arranques: 300 ms. |
| RNF-03 | 33 MB privados (70 MB en uso) con 10 archivos abiertos y el análisis activo, sin contar el analizador. `herramientas\medir-editor.ps1` |
| RNF-04 | 0,54 % de CPU de media en 5 minutos, con esos 10 archivos. Mismo programa de medición. |
| RNF-05 | Las consultas se hacen en otros hilos. Escribir cuesta 7,5 ms de CPU por tecla con el análisis activo, y 6,7 ms en un archivo de 50 000 líneas. |
| RNF-15 | Prueba: el analizador no arranca hasta que se confía en el proyecto y se apaga al retirar la confianza. |
| RNF-17 | Prueba: no se usan programas que estén dentro de un proyecto. |
| RNF-20 | Prueba: otro programa que lee mientras se guarda siempre encuentra el archivo, y completo. |
| RNF-22 | Ventana real: el cierre forzado del analizador no cierra Codia. |
| RNF-19, RNF-25 | `clippy`, `fmt`, `cargo deny` y `cargo audit` sin errores ni vulnerabilidades. |
| RNF-26 | Cobertura de líneas en `dominio` y `aplicacion`: 97,8 %. |

## Fallos que se encontraron probando

Todos están corregidos.

- **Guardar dejaba el archivo sin existir un instante** (venía de la fase 2). Otro programa podía creer que se había borrado. Ahora el cambio es de una sola vez y conserva permisos y atributos.
- Los avisos tapaban los botones de la barra de búsqueda. Ahora salen abajo a la derecha.
- Shift+F8 se quedaba en el mismo problema.
- Los mensajes de error de varias líneas salían pegados y sin los guiones bajos dobles.
- La explicación de un error seguía en pantalla después de cambiar el código.
- El código de las bibliotecas se podía modificar. Ahora es de solo lectura.
- El aviso para deshacer un renombrado seguía visible después de deshacerlo.

## Límites conocidos

- El panel de problemas muestra los de los archivos abiertos, no los de todo el proyecto.
- La primera sugerencia de cada sesión tarda unos 3 segundos; un paquete recién instalado, unos 6.
- Un renombrado no se puede deshacer con Ctrl+Alt+Z si después cambiaste esos archivos: Codia avisa de cuáles no tocó.
- El analizador es un proceso aparte y usa su propia memoria.

Siguen vigentes los [límites de la fase 2](../fase2/RESULTADOS.md#límites-conocidos).
