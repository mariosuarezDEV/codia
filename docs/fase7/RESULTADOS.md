# Fase 7: entrega de la versión 1.0

Comprobada el 22 de diciembre de 2026 en Windows 11 (i5-8500, Intel UHD 630) con Inno Setup 6.7.3. Con el visto bueno del usuario, que aceptó dejar pendiente la prueba en un Windows 11 recién instalado.

![Última página del instalador](instalador.png)

## Instalar, actualizar y quitar

- **Instalar:** abre `Codia-1.0.0-instalador.exe`. No pide permisos de administrador. Codia queda en `%LOCALAPPDATA%\Programs\Codia` y en el menú Inicio.
- **Opciones:** acceso directo en el escritorio y «Abrir con Codia» al pulsar con el botón derecho en una carpeta. Windows 11 lo muestra dentro de «Mostrar más opciones».
- **Actualizar:** ejecuta el instalador de la versión nueva encima. Si Codia está abierta, pide cerrarla para no perder nada.
- **Quitar:** Configuración > Aplicaciones > Codia. [Pregunta](desinstalador.png) si borrar también tus preferencias; si no contestas que sí, se conservan. Los proyectos no se tocan nunca.

Como el instalador no está firmado, Windows puede mostrar «Windows protegió su PC». Se continúa con «Más información» > «Ejecutar de todas formas».

## Crear el instalador

```powershell
.\herramientas\crear-instalador.ps1
```

Compila Codia, reúne las licencias de terceros y deja el instalador en `target\instalador`. La versión se cambia en `Cargo.toml`.

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-45 | Se recorrió el instalador en pantalla, se instaló encima, con Codia abierta (se niega) y en silencio, y se desinstaló conservando y borrando las preferencias. No quedaron archivos, accesos ni datos en el Registro. **Falta un Windows 11 recién instalado**; aquí se abrió Codia con carpetas de usuario vacías y sin uv, Git ni nada en el `PATH`. |
| RNF-07 | El instalador pide a Windows la tarjeta integrada, sin cambiar lo que ya hubieras elegido. En Archivo > Ajustes se puede pedir la dedicada. Se comprobó que ambas opciones quedan guardadas en Windows, pero este equipo solo tiene una tarjeta. |
| RNF-01 | Mediana de 12 arranques: 279 ms. |
| RNF-03 | 46 MB con 10 archivos abiertos. |
| RNF-04 | 0,54 % de CPU de media en 45 segundos, con esos 10 archivos. |
| RNF-19, RNF-25 | `clippy`, `fmt`, `cargo deny` y `cargo audit` sin errores ni vulnerabilidades. |

En total pasan 263 pruebas automáticas.

## Optimización

La versión del instalador se compila con más optimización que la de trabajo:

| | Normal | Instalador |
|---|---|---|
| Tamaño del programa | 64,5 MB | 58,1 MB |
| CPU por tecla escrita, sumando todos los hilos | 14,4 ms | 9,5 ms |
| Arranque y memoria | Igual | Igual |

La CPU por tecla se midió una vez con cada versión.

## Fallos que se encontraron probando

Todos están corregidos.

- Codia dependía de `VCRUNTIME140.dll`, que un Windows recién instalado puede no tener. Ahora va dentro del programa.
- En Ajustes, un texto largo desplazaba su interruptor.

## Límites conocidos

- El instalador no está firmado: hace falta un certificado de pago.
- Codia no se actualiza sola ni avisa de versiones nuevas.
- uv, Git, basedpyright y ruff no van incluidos. Codia avisa si faltan.

Siguen vigentes los [límites de la fase 6](../fase6/RESULTADOS.md#límites-conocidos).
