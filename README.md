# Codia

IDE de escritorio para Python en Windows 11, en español, que gestiona los proyectos con uv.

**Versión 1.2.0**, hecha el 22 de diciembre de 2026 y pendiente de visto bueno, igual que la 1.1. Instalador: `entregas/Codia-1.2.0-instalador.exe`.

- `requerimientos.md`: qué debe hacer y en qué fase.
- `PENDIENTES.md`: decisiones que faltan.
- `docs/fase12/RESULTADOS.md`: Claude Code.
- `docs/fase11/RESULTADOS.md`: Celery y cifras de la versión 1.1.
- `docs/fase10/RESULTADOS.md`: Django: atajos, qué está comprobado y límites.
- `docs/fase9/RESULTADOS.md`: archivos `.env` y 1Password.
- `docs/fase8/RESULTADOS.md`: crear proyectos Backend y cambiar sus paquetes.
- `docs/fase7/RESULTADOS.md`: instalar, actualizar y quitar Codia, y crear el instalador.
- `docs/fase6/RESULTADOS.md`: Git: atajos, qué está comprobado y límites.
- `docs/fase5/RESULTADOS.md`: pruebas y depuración: atajos, qué está comprobado y límites.
- `docs/fase4/RESULTADOS.md`: ejecutar, dependencias y terminal: atajos, qué está comprobado y límites.
- `docs/fase3/RESULTADOS.md`: ayuda para escribir Python: atajos, qué está comprobado y límites.
- `docs/fase2/RESULTADOS.md`: edición: atajos, qué está comprobado y límites conocidos.
- `docs/fase1/RESULTADOS.md`: dónde guarda los datos y cómo agregar tipos de proyecto.
- `docs/PENDIENTE_PROBAR.md`: lo que falta probar.
- `REQUISITOS.md`: qué instalar para desarrollarlo.
- `CLAUDE.md`: cómo trabajar en él con Claude Code.
- `crates/interfaz/recursos/logo/LEEME.md`: el logo, sus archivos y cómo regenerarlos.

```powershell
cargo build --release              # compilar
.\target\release\codia.exe         # abrir
cargo test --workspace             # pruebas
cargo clippy --workspace --all-targets -- -D warnings
.\herramientas\crear-instalador.ps1  # instalador, en target\instalador
cargo deny check                   # vulnerabilidades y licencias
```
