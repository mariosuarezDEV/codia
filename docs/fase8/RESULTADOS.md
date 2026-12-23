# Fase 8: crear el proyecto Backend

Comprobada el 22 de diciembre de 2026 en Windows 11 con uv 0.14.0, Python 3.15.3 y Django 6.1.4.

![Selección de paquetes](paquetes.png)

## Cómo se usa

En «Nuevo proyecto», elige **Backend**. Codia instala los paquetes marcados y ejecuta `django-admin startproject core .`. Puedes desmarcar paquetes o agregar otros, y Codia recuerda tu selección para el próximo proyecto.

El proyecto queda tal cual lo da `django-admin`: Codia no cambia `settings.py` ni agrega aplicaciones, ejemplos o conexiones. También quita el `main.py` de ejemplo que crea uv.

Los paquetes están en `crates/infraestructura/plantillas/backend.toml`. Para cambiarlos sin compilar, copia ese archivo en tu carpeta de plantillas (Ayuda > Abrir carpeta de plantillas).

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-46 | Una prueba crea un proyecto con uv y otro con `django-admin` por separado: `manage.py`, `settings.py`, `urls.py`, `wsgi.py` y `asgi.py` son iguales, salvo la clave secreta, que es al azar. `manage.py check` no encuentra problemas. |
| RF-47 | Una prueba desmarca, marca y agrega paquetes, los guarda y los vuelve a leer. `django-debug-toolbar` queda en el grupo de desarrollo. |

El 22 de diciembre de 2026 se comprobó con uv que los 15 paquetes de la lista tienen versión ya compilada para Windows con Python 3.13, 3.14 y 3.15, cada uno por separado y todos juntos. Con 3.15 además se crea y se usa el proyecto de verdad.

## Límites conocidos

- El paquete principal se llama siempre `core`.
- `django` no se puede desmarcar: sin él no hay `django-admin`.
