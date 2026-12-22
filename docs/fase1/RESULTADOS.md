# Fase 1: inicio y proyectos

Comprobada el 22 de diciembre de 2026 en Windows 11 (i5-8500, Intel UHD 630) con uv 0.14.0. Con el visto bueno del usuario.

## Usar Codia

Desde la raíz del proyecto:

```powershell
cargo build --release
.\target\release\codia.exe            # pantalla de inicio
.\target\release\codia.exe C:\ruta    # abre esa carpeta
```

| Atajo | Acción |
|---|---|
| Ctrl+N | Nuevo proyecto |
| Ctrl+O | Abrir carpeta |
| Entrar, en el nombre o la ubicación | Crear |
| Esc, en el asistente | Volver al inicio |

## Dónde guarda los datos

- `%APPDATA%\Codia`: configuración, recientes y plantillas propias.
- `%LOCALAPPDATA%\Codia\registros`: hasta 5 archivos de 1 MB. Contienen rutas de programas y errores, no el contenido de tus archivos.

## Agregar un tipo de proyecto

Crea un archivo `.toml` en la carpeta de plantillas (menú Ayuda) y abre de nuevo el asistente:

```toml
id = "datos"
nombre = "Ciencia de datos"
descripcion = "Análisis con pandas."
orden = 5
icono = "chart-line"              # nombre de un icono de lucide.dev
opciones_uv = ["--app", "--no-package"]
dependencias = ["pandas"]

[[archivos]]
ruta = "analisis/leer.py"
contenido = "import pandas as pd\n"
```

Con el mismo `id` que una plantilla incluida, la reemplaza.

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-01, 02, 03 | Ventana real: crear, reabrir y fijar. Pruebas: orden, persistencia y quitar sin borrar. |
| RF-04 | Ventana real: "No encontrado" con la opción de localizar. Pruebas: reubicar. |
| RF-05, 06 | Ventana real sin uv; se copió `uv.exe` con Codia abierta y lo detectó. |
| RF-07, 08 | Ventana real y prueba con una muestra real de uv. |
| RF-09 | Ventana real: descargar Python 3.13, cancelar sin restos y reintentar. |
| RF-10, 11, 12 | Prueba con uv real: los cuatro tipos, con el nombre `Mi ñ & 'c'; …`. |
| RF-13 | Ventana real: ofrece abrir el proyecto existente. |
| RF-14 | Ventana real sin conexión: causa, respuesta de uv y reintentar. Las causas de permisos y disco lleno solo se probaron con mensajes de ejemplo. |
| RF-15 | Prueba: plantilla nueva desde un archivo. |
| RNF-01 | Mediana de 10 arranques: 312 ms. Se repite con `herramientas\medir-arranque.ps1`. |
| RNF-11 | Capturas con Mica; prueba de contraste mínimo 4.5:1. |
| RNF-13 | Pruebas: no faltan textos ni hay textos escritos en el código. |
| RNF-14 | Ventana real: proyecto creado solo con el teclado. |
| RNF-17 | Prueba: se ignora un `uv.exe` dentro de un proyecto. |
| RNF-19 | `cargo audit` y `cargo deny` sin vulnerabilidades; avisos de paquetes sin mantenimiento explicados en `deny.toml`. |
| RNF-26 | Cobertura de líneas en `dominio` y `aplicacion`: 96,7 %. |

## Decisiones

- **Una opción por versión menor.** El asistente muestra 3.15, 3.14… con su última revisión, o la instalada. La lista de uv incluye más revisiones cuando hay varias instaladas, pero a uv se le pide `3.15`, así que serían equivalentes.
- **Progreso sin porcentaje.** uv no lo informa fuera de una terminal; se muestran los pasos y el tamaño de la descarga.
- **Cerrar durante la creación** cancela, limpia y después cierra.
- **Python descargado se conserva** aunque falle un paso posterior: queda instalado en uv.

## Sin comprobar

- Windows en modo claro y con la transparencia desactivada.
- Un equipo distinto de este, o con otro tamaño de texto o escala.
- Lectores de pantalla.
