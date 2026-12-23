# Fase 10: atajos de Django

Comprobada el 22 de diciembre de 2026 en Windows 11 con Django 6.1.4.

![Menú y panel de Django](menu.png)

## Cómo se usa

El panel y el menú Django aparecen si hay un `manage.py` en la carpeta principal.

| Qué | Atajo |
|---|---|
| Ver el panel | Ctrl+Alt+J |
| Nueva aplicación | Ctrl+Alt+Shift+A |
| `runserver` | Ctrl+Alt+Shift+R |
| `makemigrations` | Ctrl+Alt+Shift+M |
| `migrate` | Ctrl+Alt+Shift+G |
| `createsuperuser` | Ctrl+Alt+Shift+U |
| `shell` | Ctrl+Alt+Shift+S |
| `check` | Ctrl+Alt+Shift+C |
| Otra orden, incluidas las tuyas | Ctrl+Alt+Shift+O |

- **Nueva aplicación:** ejecuta `startapp`, enseña lo que se agregaría a `INSTALLED_APPS` y lo escribe solo si aceptas.
- **Depurar una orden:** el botón del insecto aparece al pasar por encima.
- **Paquetes sin configurar:** llevan un triángulo ámbar. Al pulsarlos se ve el fragmento de su documentación; se inserta solo si aceptas. Lo que va en `urls.py` se copia, para que lo pongas donde prefieras.

![Fragmento de un paquete](paquete.png)

## Requisitos comprobados

| Requisito | Cómo se comprobó |
|---|---|
| RF-52 | Pruebas con ajustes en un archivo y repartidos en una carpeta, con aplicaciones agregadas y sin agregar. Sin `manage.py` no aparece nada. |
| RF-53 | Prueba con Django real: crea `blog`, la agrega y Codia la reconoce. Cancelar no cambia los ajustes. |
| RF-54 | Pruebas con una orden propia y argumentos entre comillas. `check` y `runserver`, con Django real. |
| RF-55 | Con Django real se configuran uno tras otro los paquetes iniciales que lo necesitan y `check` no encuentra problemas. |

## Límites conocidos

- Codia reconoce la configuración de `djangorestframework`, `djangorestframework-simplejwt`, `drf-spectacular`, `django-debug-toolbar`, `django-silk`, `django-cors-headers` y `django-filter`. Los demás solo se listan.
- Lee los ajustes sin ejecutarlos. Si `INSTALLED_APPS` se construye con código, puede no entenderla.
- `manage.py` tiene que estar en la carpeta principal.
