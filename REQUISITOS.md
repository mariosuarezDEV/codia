# Requisitos para construir el IDE de Python (nombre provisional: "Editor")

> El alcance, los requisitos y las fases vigentes están en `requerimientos.md`. Si algo se contradice, manda ese documento.
>
> Documento de preparación. Todavía no hay código: aquí está **qué tecnologías usaremos, qué tienes que instalar tú en Windows** y en qué orden lo construiremos.

---

## 1. Stack elegido y por qué

| Pieza | Elección | Motivo |
|---|---|---|
| Núcleo | **Rust** | Arranque < 1 s, poca RAM, sin recolector de basura, ejecutable nativo. |
| Interfaz | **GPUI + `gpui-kit`** (motor del editor Zed) | Interfaz nativa, sin Electron ni WebView. Incluye editor de código con tree-sitter y LSP. **Usa GPU; basta una integrada**. |
| Efecto "liquid glass" | Mica de Windows 11 (incluido en GPUI) | Lo pinta el propio Windows (DWM), cuesta casi nada en rendimiento. Encima: paneles translúcidos, desenfoque suave y bordes redondeados. |
| Lenguaje objetivo | **Python** (tus proyectos, Jupyter, Django, IA) | El IDE no está escrito en Python, pero todo gira alrededor de Python. |

**Alternativas evaluadas:**

| Opción | Arranque | RAM | GPU | Comentario |
|---|---|---|---|---|
| Rust + GPUI ✅ | Por medir | Por medir | Integrada | Trae editor de código; su API aún puede cambiar. Se valida en la fase 0. |
| Rust + Slint | Muy rápido | Muy baja | No necesaria | Descartado: su editor de texto no resalta sintaxis y habría que crear el widget de código. |
| C++ + Qt 6 (plan B) | Rápido | Baja | No necesaria | Muy maduro (QScintilla), pero C++ es más lento de desarrollar y la licencia LGPL obliga a enlazado dinámico. |
| Python + PySide6 | 1–2 s | Media | No necesaria | El más fácil de extender, pero más lento de abrir; descartado porque la prioridad es velocidad. |
| Electron / VS Code fork | Lento | Alta | Sí | Justo lo que quieres evitar. |

---

## 2. Lo que TÚ tienes que instalar

Abre **PowerShell** (no hace falta que sea administrador salvo donde se indica) y ejecuta cada bloque.

### 2.1 Obligatorio

**1) Visual Studio Build Tools 2022 (compilador C++ / MSVC)** — Rust lo necesita en Windows para enlazar, y también compila tree-sitter y libgit2. *(Requiere administrador; ~5 GB)*
```powershell
winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended --passive --wait"
```

**2) Rust (rustup, canal estable)**
```powershell
winget install --id Rustlang.Rustup -e
```
Cierra y vuelve a abrir PowerShell, y luego:
```powershell
rustup default stable
rustup component add rustfmt clippy rust-analyzer
```

**3) Git for Windows**
```powershell
winget install --id Git.Git -e
```

**4) Python 3.13** (para probar el IDE con proyectos reales, Jupyter y Django)
```powershell
winget install --id Python.Python.3.13 -e
```

**5) uv** (gestor de paquetes y entornos de Python, muy rápido)
```powershell
winget install --id astral-sh.uv -e
```

**6) 1Password (app de escritorio) + 1Password CLI (`op`)**
```powershell
winget install --id AgileBits.1Password -e
winget install --id AgileBits.1Password.CLI -e
```
Después, en la app de 1Password: **Configuración → Desarrollador → activar "Integrar con 1Password CLI"**. Así `op` se desbloquea con Windows Hello y no hace falta escribir la contraseña.

**7) Claude Code** (instalador oficial)
```powershell
irm https://claude.ai/install.ps1 | iex
```
Luego ejecuta `claude` una vez para iniciar sesión.

### 2.2 Recomendado

**8) Fuentes de programación**: Cascadia Code (viene con Windows Terminal) y/o JetBrains Mono.
```powershell
winget install --id Microsoft.WindowsTerminal -e
winget install --id DEVCOM.JetBrainsMonoNerdFont -e
```

**9) LLVM / Clang**: solo si al compilar aparece un error de `libclang` (normalmente no hace falta).
```powershell
winget install --id LLVM.LLVM -e
```

**10) Inno Setup**: para generar el instalador `.exe` al final del proyecto.
```powershell
winget install --id JRSoftware.InnoSetup -e
```

> Si algún `--id` no aparece, búscalo con `winget search <nombre>`. Los identificadores de winget cambian de vez en cuando.

### 2.3 Herramientas Python globales que el IDE usará
Se instalan con `uv tool`, aisladas de tus proyectos:
```powershell
uv tool install basedpyright   # autocompletado, tipos, ir a definición (LSP)
uv tool install ruff           # lint + formateo ultrarrápido (LSP)
uv tool install jupyterlab     # utilidades de Jupyter / validar .ipynb
```
**En cada proyecto** (no global), el IDE instalará lo que haga falta, por ejemplo:
```powershell
uv add --dev ipykernel django-stubs   # kernel para notebooks + tipos de Django
```

### 2.4 Herramientas de Rust opcionales
```powershell
cargo install cargo-dist     # empaquetado/publicación de versiones
```

---

## 3. Comprobación de que todo quedó bien

Abre una **nueva** ventana de PowerShell y ejecuta:
```powershell
rustc -V
cargo -V
git --version
python --version
uv --version
op --version
claude --version
basedpyright --version
ruff --version
```
Todos deben responder con una versión. Si alguno falla, casi siempre es porque falta reabrir la terminal (PATH) o porque la instalación no terminó.

Cuando todo funcione, **pásame la salida** de esos comandos y empezamos.

---

## 4. Librerías que usará el proyecto (las instalo yo con `cargo`)

No tienes que instalar esto; queda para referencia.

| Área | Crates de Rust |
|---|---|
| Interfaz | `gpui`, `gpui-kit` |
| Texto y edición | `ropey` (texto), `tree-sitter` + `tree-sitter-python`, `-html`, `-json`, `-toml`, `-markdown`, `-sql` |
| LSP (autocompletado, Error Lens) | `lsp-types`, `tokio`, `serde_json` |
| Terminal integrada | `portable-pty` (ConPTY), `alacritty_terminal` |
| Git | `git2` (libgit2 incluido) + CLI `git` para push/pull |
| SSH / SFTP | `russh`, `russh-sftp` |
| Jupyter | `zeromq` (protocolo de kernel), `nbformat`-compatible vía `serde` |
| Proyectos | `toml_edit` (pyproject.toml), `notify` (vigilar archivos), `ignore` + `grep-searcher` (búsqueda rápida tipo ripgrep) |
| Idioma español | `fluent` / `fluent-templates` |
| Modo terminal (TUI) | `ratatui`, `crossterm` |
| Configuración | `serde`, `directories` |

---

## 5. Funciones del IDE y cómo se resolverán

- **Editor rápido**: editor de `gpui-kit` con tree-sitter (resaltado, plegado, selección múltiple, minimapa).
- **Autocompletado e inteligencia**: basedpyright + ruff por LSP, más `django-stubs` en proyectos Django.
- **Error Lens**: los diagnósticos del LSP se pintan en la misma línea, con color según la gravedad.
- **Gestión de proyectos**: abrir carpetas, recordar proyectos recientes y detectar el tipo (Django, data, paquete, Tkinter).
- **Paquetes y entornos**: panel gráfico sobre **uv, pip, venv y poetry**, para instalar, quitar o actualizar paquetes, elegir el intérprete y ver `pyproject.toml`/`requirements.txt`.
- **Terminal integrada**: PowerShell, CMD o Git Bash en pestañas.
- **Git**: estado, diff lado a lado, stage por líneas, commit, ramas, blame en línea, push/pull.
- **Jupyter**: abrir y editar `.ipynb`, ejecutar celdas con ipykernel, ver tablas pandas/polars, gráficas de matplotlib/plotly (como imagen) y un explorador de variables.
- **Django**: panel de `manage.py` (runserver, migrate, makemigrations, shell, createsuperuser), resaltado de plantillas y saltar de una URL a su vista.
- **IA / datos**: visor de DataFrames, ejecución de scripts por celdas (`# %%`) y la integración con Claude Code.
- **SSH remoto**: conectarse a un servidor, explorar y editar archivos por SFTP y abrir una terminal remota.
- **1Password**: botón **"Ejecutar con 1Password"**, que lanza `op run --env-file .env.op -- <comando>`. Los secretos (`op://bóveda/elemento/campo`) nunca se guardan en disco en texto plano.
- **Claude Code**: botón **"Abrir Claude Code"**, que abre `claude` en la terminal integrada con el proyecto actual como carpeta de trabajo.
- **Diseñador de GUI (fase posterior)**: lienzo de arrastrar y soltar al estilo NetBeans/Matisse, con paleta de widgets, panel de propiedades y vista previa real. Genera código **Tkinter/ttk** (y como opción CustomTkinter o PySide6).
- **Editor por bloques (idea opcional, después del diseñador)**.
- **Modo terminal básico**: ejecutable aparte (`editor-tui`) para editar archivos pequeños dentro de la consola.
- **Idioma**: toda la interfaz en español desde el inicio.
- **Plataforma**: solo Windows 10/11 por ahora. Mica requiere Windows 11; en Windows 10 se usará un fondo oscuro translúcido.

---

## 6. Hoja de ruta por fases

1. **Base**: ventana GPUI con Mica, tema oscuro, árbol de archivos, pestañas y editor con resaltado.
2. **Inteligencia**: cliente LSP (basedpyright + ruff), autocompletado, ir a definición, Error Lens.
3. **Terminal + Git**.
4. **Proyectos y paquetes**: uv, pip, venv, poetry y selector de intérprete.
5. **Ejecutar y depurar**: botón ejecutar y configuraciones de ejecución (depurador vía `debugpy`/DAP).
6. **Jupyter**.
7. **Django**.
8. **SSH remoto**.
9. **1Password + Claude Code**.
10. **Modo terminal (TUI)**.
11. **Diseñador de GUI Tkinter** (arrastrar y soltar).
12. **Instalador** (Inno Setup / cargo-dist) y arranque optimizado.

---

## 7. Riesgos y decisiones abiertas

- **El editor de `gpui-kit` debe validarse en la fase 0.** Si no cumple, se presentan alternativas antes de seguir; una es C++ con Qt 6 y QScintilla.
- **Licencia de GPUI y `gpui-kit`**: Apache 2.0.
- **GPU**: GPUI la necesita; la referencia mínima es una Intel UHD 630 integrada.
- **Jupyter**: las salidas interactivas (widgets de ipywidgets, plotly interactivo) necesitan un motor HTML; al principio se mostrarán como imagen estática.
- **Depurador**: no lo pediste explícitamente, pero lo incluí (fase 5) porque un IDE "tipo PyCharm" lo necesita. Dime si lo quitamos.
