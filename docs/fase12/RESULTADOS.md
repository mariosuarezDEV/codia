# Fase 12: Claude Code

Comprobada el 22 de diciembre de 2026 en Windows 11 con un Claude Code simulado. **Falta probarla con el real.**

![Claude abierto desde su botón](claude.png)

## Cómo se usa

| Qué | Atajo |
|---|---|
| Abrir Claude, o ir a él si ya está abierto. Desde él, volver al editor | Ctrl+Alt+C o el botón «Claude» |
| Señalarle el archivo abierto o las líneas elegidas | Ctrl+Alt+Shift+L |
| Continuar la última conversación | Ctrl+Alt+Shift+H |
| Elegir una conversación anterior | Ctrl+Alt+Shift+J |
| Otra línea sin enviar | Mayús+Entrar |

Al señalar código, Codia guarda el archivo y escribe una referencia como `@core/urls.py#L3-8`. No la envía: tú añades la pregunta. Si Claude no estaba abierto, primero lo abre, y hay que repetir el atajo cuando esté listo. Así, una referencia no puede responder por error a una pregunta inicial suya.

![Referencia escrita en Claude](referencia.png)

## Qué hace y qué no hace Codia

- Abre el programa `claude` instalado. La cuenta, los permisos y las conversaciones son de Claude Code.
- Solo lo abre en proyectos de confianza, y nunca con opciones que salten sus permisos.
- No le entrega los secretos de 1Password. Claude sí podría leer un `.env` con valores escritos, como desde cualquier terminal.
- Si no está instalado, enseña la orden oficial y no la ejecuta.
- El botón de detener no lo cierra. Al cerrar el proyecto con Claude abierto, Codia pregunta antes.
- Busca `claude.exe`. No reconoce instalaciones que solo tengan `claude.cmd`.

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-58 | Prueba de ventana con el atajo y recorrido visible con el botón. Pedirlo dos veces seguidas no abre dos. |
| RF-59 | Prueba con cambios sin guardar, una ruta con espacios y dos líneas elegidas. Lo que cambia en el disco se ve después en el editor. |
| RF-60 | Se comprobaron los argumentos con los que se abre. |
| RF-61 | Pruebas sin Claude instalado y con un proyecto que no es de confianza. |

El formato de las referencias se contrastó con el patrón que lleva dentro la versión 2.1.356 instalada. Acepta `#10-25` y `#L10-25`.
