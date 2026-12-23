# Pendiente por probar

Lo que está hecho pero no se ha podido comprobar. Se actualiza al cerrar cada fase.

## Puedes probarlo tú en este equipo

| Qué | Cómo | Qué debe pasar | Fase |
|---|---|---|---|
| Windows en modo claro | Configuración > Personalización > Colores > Claro, y abrir Codia | Codia sigue oscura, también el borde y el fondo | 1 |
| Windows sin transparencia | Configuración > Personalización > Colores > desactivar "Efectos de transparencia" | Fondo sólido y oscuro, texto legible | 1 y 2 |
| Escalas de 150 y 200 % | Configuración > Pantalla > Escala | Nada cortado ni borroso | 2 |
| Lector de pantalla | Ctrl+Windows+Entrar abre el Narrador; recorrer el inicio, el asistente, el árbol, el editor, los problemas, las dependencias, la terminal, las pruebas, la depuración y Git | Lee cada botón, campo, archivo, pestaña y problema | 1 a 6 |
| Uso real | Trabajar un rato con un proyecto tuyo | Nada raro al escribir, guardar, buscar o cambiar de archivo | 2 |
| Cerrar la ventana con cambios | Editar sin guardar y pulsar la X | Pregunta si guardar; Cancelar no cierra. Solo se probó de forma automática | 2 |
| Arrastrar pestañas | Mover una pestaña con el ratón | Cambia de orden | 2 |
| Teclado y métodos de escritura | Escribir ñ, tildes, @, # y emojis (Windows+punto) | Aparecen igual que en otros programas | 2 |
| Escribir código tuyo con el análisis activo | Abrir un proyecto tuyo, confiar en él y programar un rato | Las sugerencias ayudan y no estorban; los errores que marca son ciertos | 3 |
| Ir a la definición con el ratón | Ctrl y clic sobre una función | Abre su definición | 3 |
| Instalar basedpyright o ruff desde Codia | En un equipo sin ellos, abrir un proyecto y pulsar "Instalar con uv" | Se instalan y el análisis empieza solo | 3 |
| Proyecto grande | Abrir uno con miles de archivos | Codia sigue fluida; anotar cuánto tarda el análisis | 3 |
| Ejecutar un proyecto tuyo | Abrirlo, confiar en él y pulsar Ctrl+F5; con Django, una configuración de tipo Archivo: `manage.py`, argumentos `runserver` | Funciona igual que en tu terminal y Shift+F5 lo detiene | 4 |
| Cambiar a otra versión de Python | Ctrl+Alt+P y elegir una que se tenga que descargar | La descarga y vuelve a crear el entorno. Aquí solo se probó con la 3.15.3, ya instalada | 4 |
| Programas de pantalla completa | En la terminal, `vim`, `less` o una aplicación hecha con Textual | Se ven y responden bien, también al cambiar el tamaño y con el ratón | 4 |
| Git Bash y CMD | Flecha junto a «Terminal» | Se abren en la carpeta del proyecto | 4 |
| Abrir un error desde la terminal | Ctrl y clic sobre `archivo.py:5` o sobre un error de Python | Se abre el archivo en esa línea | 4 |
| Depurar un proyecto tuyo | Clic a la izquierda del número de una línea y F5 | Se detiene ahí y muestra las variables. La primera vez pide permiso para descargar debugpy | 5 |
| Pruebas de un proyecto tuyo | Ctrl+Shift+U y Ctrl+Shift+Y | Salen las mismas que con `uv run pytest` y con el mismo resultado | 5 |
| Enviar y recibir con tu servidor | En un proyecto tuyo de GitHub u otro servidor: Ctrl+Alt+G, Ctrl+Alt+L y Ctrl+Alt+S | Entra con las credenciales que ya usas. Si Git abre su propia ventana para entrar, es la suya, no de Codia. Aquí solo se probó con un servidor en una carpeta | 6 |
| Comparar con Git | En un proyecto tuyo, abrir el panel (Ctrl+Shift+G) y escribir `git status` en la terminal | Salen los mismos archivos | 6 |
| «Abrir con Codia» | En el Explorador, botón derecho en una carpeta > Mostrar más opciones | Se abre esa carpeta en Codia | 7 |
| Enlace a la documentación de uv | Menú Ayuda > Documentación de uv | Se abre en tu navegador | 1 |
| Carpetas del menú Ayuda | Ayuda > Abrir registros, y Abrir carpeta de plantillas | Se abren en el Explorador | 1 |
| Elegir `uv.exe` a mano | Ayuda > Elegir uv.exe… | Acepta el bueno; con otro programa, avisa | 1 |
| Localizar un proyecto movido | Mover una carpeta reciente y usar "Localizar" | El reciente apunta a la carpeta nueva | 1 |
| Actualizar a la 1.2 | Ejecutar `entregas/Codia-1.2.0-instalador.exe` sobre la 1.0 | Conserva tus recientes y ajustes | 11 |
| Crear tu próximo Backend | Nuevo proyecto > Backend, con tus paquetes de siempre | Queda como con `django-admin startproject core .` | 8 |
| Tus proyectos de Django | Abrir uno, confiar en él y pulsar Ctrl+Alt+J | Salen tus aplicaciones y paquetes. No cambia nada hasta que aceptes algo | 10 |
| Claude Code real | Ctrl+Alt+C, escribir dos líneas con Mayús+Entrar, y Ctrl+Alt+Shift+L con código seleccionado | Se ve bien, reconoce la referencia y no envía nada hasta pulsar Entrar. Solo se probó con uno simulado | 12 |
| 1Password real | Crear una variable con Ctrl+Alt+Shift+P y después Ctrl+Alt+Shift+R | Pide permiso y el servidor arranca. Prueba también `shell`, que es interactiva | 9 |

## Necesita otro equipo o condiciones especiales

| Qué | Por qué falta | Fase |
|---|---|---|
| Monitor de 60 Hz | El de aquí es de 164 Hz | 0 |
| Equipo con dos tarjetas gráficas | Este solo tiene la Intel UHD 630. Hay que ver que usa la integrada y que el ajuste cambia a la dedicada | 0 y 7 |
| Windows 11 recién instalado | Instalar, abrir un proyecto y desinstalar. Sirve una máquina virtual o Windows Sandbox, que aquí no está activado | 7 |
| Otro equipo con Windows 11 | Todo se ha comprobado solo en este | 1 |
| Varios monitores con escalas distintas | Hace falta un segundo monitor | 2 |
| Disco lleno al crear un proyecto | Solo se probó que se reconoce el mensaje | 1 |
| Carpeta sin permisos al crear un proyecto | Solo se probó que se reconoce el mensaje | 1 |
| Proyecto en una carpeta de red | No hay ninguna disponible; tampoco se sabe si avisa de los cambios externos | 1 y 2 |
| Eliminar en una unidad sin Papelera | Hace falta una memoria USB o una carpeta de red | 2 |
| Tareas de Celery con Redis y datos en PostgreSQL | Aquí no hay servidores. Se comprobó que el worker y beat arrancan y se detienen | 11 |
