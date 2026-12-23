# Codia 1.1: entorno Backend con Django

Trabajo en la rama nueva `version-1.1-django`; `main` no se toca. Son cuatro fases y ninguna empieza sin tu visto bueno a la anterior. Primero escribo sus requisitos en `requerimientos.md`.

## Fase 8: crear el proyecto Backend
- [x] Al elegir Backend, Codia instala tus paquetes y ejecuta `django-admin startproject core .`. El proyecto queda tal cual lo da `django-admin`: Codia no cambia `settings.py` ni añade apps, ejemplos o conexiones.
- [x] **Siempre, marcados:** `django`, `djangorestframework`, `djangorestframework-simplejwt`, `psycopg[binary]` (PostgreSQL), `celery[redis]`, `django-redis` (caché) y `python-dotenv`, que ya usas.
- [x] **También marcados:** `drf-spectacular` (documentación de API) y `django-debug-toolbar` (rendimiento). Este va en el grupo de desarrollo.
- [x] **Opcionales, sin marcar:** `django-silk`, `django-cors-headers`, `django-filter`, `flower` y los tipos `django-stubs` y `djangorestframework-stubs`.
- [x] Puedes desmarcar o añadir paquetes antes de crear, y Codia recuerda tu selección. Ya comprobé que todos tienen versión para Windows con Python 3.13, 3.14 y 3.15.

## Fase 9: archivos .env y 1Password
- [x] Al escribir `os.getenv("`, `os.environ["`, `env("` o `config("`, el editor propone los nombres de tus `.env`. También avisa si usas uno que no existe y permite ir a su línea.
- [x] **Nunca muestra los valores** en las sugerencias, los registros ni los errores.
- [x] **1Password es opcional.** Sin él, los `.env` normales funcionan igual y Codia no pide instalarlo ni muestra avisos.
- [x] Si lo usas, los secretos son elementos de una bóveda y el `.env` guarda referencias `op://bóveda/elemento/campo`. Al ejecutar, depurar, probar o usar `manage.py`, Codia lanza `op run`, y 1Password te pide permiso. Los secretos no se escriben en el disco.
- [x] Un selector inserta esas referencias mostrando solo nombres.
- [x] Crea `.env.example` solo con los nombres y avisa si Git va a guardar un `.env`.

## Fase 10: atajos de Django
- [x] Codia reconoce el proyecto por `manage.py` y muestra un panel Django con sus apps y los paquetes instalados.
- [x] **Nueva app:** pide el nombre, ejecuta `startapp` en la raíz del proyecto y ofrece añadirla a `INSTALLED_APPS`, enseñando antes el cambio.
- [x] Botones y atajos para `runserver`, `makemigrations`, `migrate`, `createsuperuser`, `shell`, `check` y cualquier otro comando de `manage.py`, incluidos los tuyos.
- [x] Si un paquete está instalado pero sin configurar, lo indica y ofrece el fragmento de su documentación. Solo lo inserta si aceptas.

## Fase 11: Celery y entrega
- [x] Arrancar y parar el worker y beat junto a `runserver`, cada uno en su pestaña. Celery no da soporte oficial a Windows, así que usaré `--pool=solo` por defecto.
- [x] La conexión con Redis y PostgreSQL la configura quien usa Codia. Codia no los instala, configura ni comprueba.
- [x] Pruebas completas, medición de rendimiento, instalador 1.1.0 y documentación.

## Cómo se comprueba
- [x] Pruebas automáticas con Django real y un `op` simulado; las visibles las verás en pantalla. Tus proyectos no se tocan.
- [x] *(Sin permiso todavía, así que no se tocó tu 1Password; está en `PENDIENTES.md`.)* Con tu 1Password real solo probaré si me das permiso y un elemento de prueba. Comprobaré que Celery arranca y se detiene, pero no tareas con Redis ni datos en PostgreSQL, porque aquí no hay servidores.
