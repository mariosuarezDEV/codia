# Resultados de la fase 0

Medido el 22 de diciembre de 2026 en el equipo de referencia: i5-8500, Intel UHD 630, 16 GB, monitor a 164 Hz, Windows 11. Versiones: `gpui` 0.3.0, `gpui-kit` 1.1.0, `tree-sitter-python` 0.25, basedpyright 1.40.2.

**Conclusión:** GPUI sirve para Codia. Queda por decidir cómo se mide RNF-02 en monitores de 60 Hz.

## Edición con 50 005 líneas, con basedpyright activo

| Comprobación | Resultado | Meta |
|---|---|---|
| Tecla a pantalla, p95 | 9,5 ms en comentarios; 10,2 ms en código | < 16 ms |
| Tecla a pantalla, máximo de 600 teclas | 11,1 ms | |
| Primer fotograma, archivo ya cargado | 0,31 s | < 1 s |
| Memoria privada de la aplicación | 112 MB | < 300 MB |
| CPU en reposo | 0,3 a 0,8 % | < 1 % |
| Desplazamiento continuo | unos 80 fotogramas por segundo; dibujo p95 de 5,8 ms | |
| Varios cursores | Correcto | Que exista |
| Plegado | Correcto; plegar 24 075 bloques a la vez tarda 0,43 s | Que exista |

"Tecla a pantalla" va desde que GPUI recibe la tecla simulada hasta que se envía el fotograma. No incluye teclado, Windows ni monitor.

## Autocompletado con basedpyright

Tiempo desde escribir el punto en `json.` hasta que se abre el menú, 10 repeticiones:

| Líneas del archivo | Mediana | Primera vez |
|---|---|---|
| 487 | 0,07 s | 1,3 s |
| 5 023 | 0,3 s | 3 s |
| 50 005 | Sin respuesta en 55 s | |

- `json.` ofrece `dumps` en 10 de 10 intentos y la importación automática funciona.
- Con 50 000 líneas el límite es basedpyright, no el editor, que sigue fluido.

## Lo aprendido, para las fases siguientes

- **Fondo:** `gpui-kit` pinta el color del tema sobre toda la ventana y tapa Mica. Hay que volverlo transparente. La columna de números tiene su propio color.
- **Orden de los mensajes:** el editor pide completar antes de emitir la edición. La petición debe salir después de sincronizar.
- **Cancelación:** hay que cancelar las peticiones viejas; sin eso, 5 000 líneas tardaban hasta 3,3 s de mediana.
- **Rango:** basedpyright no indica qué texto reemplazar; lo calcula Codia.
- **Columnas:** LSP cuenta en UTF-16 y el editor en caracteres.
- **Gramática:** la de Python que incluye `gpui-kit` es la 0.23; se registra la 0.25, que resalta t-strings. La palabra `type` se añade a mano.
- **Python:** basedpyright busca `python` en el `PATH`; en este equipo encuentra el acceso directo de Microsoft Store. Codia debe indicarle el del proyecto.

## Sin comprobar

- **Monitor de 60 Hz.** Cada fotograma puede esperar hasta 16,7 ms al monitor, así que el p95 probablemente supere 16 ms aunque Codia trabaje igual de rápido.
- **Elección de GPU.** GPUI no la ofrece: usa el primer adaptador que le da Windows. La vía prevista es la preferencia gráfica por aplicación de Windows. Este equipo solo tiene una GPU, así que no se pudo probar.
- **Pruebas automáticas.** Este código se descarta y solo tiene la medición; pasa `fmt` y `clippy`.

## Revisión de seguridad

Hecha el 22 de diciembre de 2026, ya sobre las dependencias de la fase 1, que usa la misma versión de GPUI y `gpui-kit`.

- **`cargo audit`:** ninguna vulnerabilidad conocida. Avisa de cinco paquetes sin mantenimiento: `paste` y `ttf-parser`, que llegan por GPUI, y tres de `zbus`/`zvariant`, que solo se usan en Linux.
- **`cargo deny`:** vulnerabilidades, licencias y orígenes correctos, con las dos excepciones razonadas en `deny.toml`.

## Repetir la prueba

El prototipo ya no forma parte del *workspace* de Codia, así que se compila aparte. Desde la raíz del proyecto:

```powershell
cargo build --release --manifest-path prototipos\fase0\Cargo.toml --target-dir target
uv run --no-project prototipos\fase0\generar.py $env:TEMP\grande.py 1852
.\prototipos\fase0\medir.ps1 -Archivo $env:TEMP\grande.py -Salida $env:TEMP\fase0
.\prototipos\fase0\medir.ps1 -Archivo prototipos\fase0\generar.py -Salida $env:TEMP\fase0b -Autocompletado
```

Los resultados y capturas de esta medición están en `evidencia`.
