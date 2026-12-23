# Decisiones pendientes

Nada de esto impide usar la versión 1.2.

1. **Visto bueno de la 1.1 y la 1.2.** Son las fases 8 a 11 (Django, `.env` y Celery) y la 12 (Claude Code). Pruébalas y dime si las das por buenas.
2. **Instalar la 1.2 en este equipo.** Incluye la 1.1. El instalador está creado, pero no lo ejecuté porque sustituye a la 1.0. Lleva la optimización normal: con la máxima faltaba memoria. Si la quieres, hay que cerrar programas y repetir la compilación, que tarda un cuarto de hora.
3. **Probar con tu 1Password real.** Necesito tu permiso y un elemento de prueba sin datos importantes. Hasta ahora solo se usó un 1Password simulado. Lo principal que falta por ver es si las órdenes interactivas, como `shell`, responden bien cuando el `.env` tiene referencias.
4. **Unir la rama `claude-code` a `main`.** Tiene la 1.1 y la 1.2, ya subidas a GitHub. Conviene hacerlo después de tu visto bueno.
5. **Publicar el instalador en GitHub.** Se puede agregar como versión descargable (Releases). Hoy el repositorio solo tiene el código.
6. **Probar con tu Claude Code real.** Solo se usó uno simulado. Serían un par de mensajes cortos en un proyecto de prueba, que gastan algo de tu cuota.
7. **Licencia.** El repositorio es público, pero `Cargo.toml` todavía dice que el código es propietario, así que nadie puede reutilizarlo legalmente.
   - **MIT (recomendada):** cualquiera puede usarlo y mejorarlo casi sin condiciones.
   - **GPL-3.0:** quien distribuya una versión modificada debe publicar también su código.

   Al elegirla agregaría además una guía breve para colaborar.
