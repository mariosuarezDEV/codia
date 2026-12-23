# Requerimientos de Codia

Codia es un IDE de escritorio para Python, con interfaz en español y modo oscuro, que gestiona los proyectos con [uv](https://docs.astral.sh/uv/).

- **Versión del documento:** 1.2, 22 de diciembre de 2026. Los requisitos de la 1.1 salen del plan aprobado por el usuario.
- **Estado:** versión 1.0 cerrada el 22 de diciembre de 2026, con las fases 0 a 7 aprobadas. Queda pendiente probar RF-45 en un Windows 11 recién instalado. La versión 1.1 (fases 8 a 11) está hecha y espera el visto bueno.
- **Documento relacionado:** `REQUISITOS.md` explica qué instalar para desarrollar Codia. Si ambos se contradicen, manda este.

## 1. Alcance

**Versión 1.0 (fases 0 a 7):** crear, abrir, editar, ejecutar, probar y depurar proyectos de Python, con Git e instalador.

**Versión 1.1 (fases 8 a 11):** crear y trabajar con proyectos de Django, archivos `.env`, 1Password y Celery.

**Versión 1.2 (fase 12):** abrir Claude Code y señalarle código.

**Más adelante:** Jupyter, SSH, modo terminal y diseñador de interfaces. No tienen requisitos aquí todavía; se detallarán al planificarlos.

**Fuera de alcance:** Windows 10, macOS, Linux, tema claro, otros idiomas y soporte avanzado de otros lenguajes. HTML, JSON, TOML y Markdown solo tendrán resaltado.

### Qué significa "100% compatible con Python"

Si un proyecto funciona con uv en una terminal de Windows, debe funcionar igual desde Codia. Codia usa el Python real del proyecto y no modifica ni limita su comportamiento. El autocompletado es distinto: en código muy dinámico, ningún analizador puede deducirlo todo.

### Cómo leer los requisitos

- **Prioridad:** *Alta* es imprescindible para cerrar su fase. *Media* puede pasar a otra fase solo si tú lo apruebas.
- **Fase:** momento en que se entrega (ver sección 5).
- **Criterio:** prueba concreta que decide si está terminado.

## 2. Requisitos funcionales

### 2.1 Inicio y detección de uv

| ID | Requisito | Prioridad | Fase | Criterio de aceptación |
|---|---|---|---|---|
| RF-01 | Mostrar al abrir una pantalla con proyectos recientes y las opciones "Nuevo proyecto" y "Abrir carpeta". | Alta | 1 | Al iniciar sin argumentos aparece esa pantalla. |
| RF-02 | Recordar los proyectos recientes, con nombre, ruta y última apertura. | Alta | 1 | La lista se conserva al reiniciar, del más reciente al más antiguo. |
| RF-03 | Fijar proyectos y quitarlos de la lista sin borrar sus archivos. | Media | 1 | Tras quitar uno, su carpeta sigue intacta. |
| RF-04 | Señalar los proyectos cuya carpeta ya no existe. | Media | 1 | Aparece como "No encontrado" y se puede localizar o quitar. |
| RF-05 | Detectar uv y mostrar su versión. Buscar en el `PATH`, en `%USERPROFILE%\.local\bin` y en una ruta configurable. | Alta | 1 | Detecta uv aunque no esté en el `PATH` pero sí en la carpeta del usuario. |
| RF-06 | Si falta uv, avisar y ofrecer "Ver documentación" y "Volver a comprobar". | Alta | 1 | Sin uv no se puede crear un proyecto, pero sí abrir y editar carpetas. Tras instalarlo se detecta sin reiniciar Codia. |

### 2.2 Asistente de nuevo proyecto

| ID | Requisito | Prioridad | Fase | Criterio de aceptación |
|---|---|---|---|---|
| RF-07 | Elegir la versión de Python entre las que informa uv, distinguiendo instaladas y descargables. | Alta | 1 | La lista coincide con `uv python list --output-format json`. |
| RF-08 | Preseleccionar la versión estable más reciente ya instalada. Las preliminares y *freethreaded* van en "Avanzadas". | Alta | 1 | Una versión alfa nunca aparece preseleccionada. |
| RF-09 | Descargar con uv la versión elegida si no está instalada, mostrando progreso y permitiendo cancelar. | Alta | 1 | Al cancelar, no queda un proyecto a medias. |
| RF-10 | Elegir el tipo de proyecto: Backend, Paquete o librería, Script, Vacío. | Alta | 1 | Cada tipo crea la estructura de la sección 2.3. |
| RF-11 | Elegir nombre y carpeta, validándolos mientras se escribe. | Alta | 1 | "Mi proyecto ñ" es válido como carpeta y se propone un nombre de paquete compatible, pasado con `--name`. |
| RF-12 | Crear el proyecto y su entorno: `uv init` y después `uv sync`, porque `uv init` no crea `.venv`. | Alta | 1 | Al terminar existen `pyproject.toml` y `.venv`, y el proyecto queda abierto. |
| RF-13 | No sobrescribir proyectos existentes. | Alta | 1 | Si ya hay `pyproject.toml`, se ofrece abrirlo y no se cambia nada. |
| RF-14 | Explicar los fallos en español, con la salida original de uv disponible. | Alta | 1 | Sin conexión o sin permisos, se indica la causa y se puede reintentar. |

### 2.3 Plantillas de proyecto

| ID | Requisito | Prioridad | Fase | Criterio de aceptación |
|---|---|---|---|---|
| RF-15 | Definir los tipos como archivos de datos (opciones de uv, dependencias y archivos iniciales). | Alta | 1 | Se agrega un tipo nuevo sin modificar código de Rust. |
| RF-16 | Instalar las dependencias de la plantilla con `uv add`, permitiendo desmarcarlas antes. | Media | 4 | Una plantilla de prueba con dos dependencias las deja en `pyproject.toml` y `uv.lock`. |

| Tipo | Base | Dependencias iniciales |
|---|---|---|
| Backend | `uv init --app --no-package` | Django, API, JWT, PostgreSQL, Celery y las demás de `backend.toml` (RF-46) |
| Paquete o librería | `uv init --lib` | Ninguna |
| Script | `uv init --app --no-package` | Ninguna |
| Vacío | `uv init --bare` más `uv python pin`, porque `--bare` no fija la versión | Ninguna |

Codia usará `--no-workspace` para que una carpeta superior no altere el proyecto nuevo.

### 2.4 Archivos y edición

| ID | Requisito | Prioridad | Fase | Criterio de aceptación |
|---|---|---|---|---|
| RF-17 | Mostrar el árbol del proyecto y reflejar los cambios hechos desde fuera. | Alta | 2 | Un archivo creado en el Explorador aparece en menos de 1 s. |
| RF-18 | Crear, renombrar, mover y eliminar archivos y carpetas. | Alta | 2 | Eliminar envía a la Papelera de reciclaje. |
| RF-19 | Crear paquetes de Python. | Alta | 2 | "Nuevo paquete" crea la carpeta con `__init__.py` y rechaza nombres que no se puedan importar. |
| RF-20 | Editar varios archivos en pestañas y en paneles divididos. | Alta | 2 | Se ven dos archivos a la vez y se avisa antes de cerrar uno sin guardar. |
| RF-21 | Resaltar la sintaxis con tree-sitter, incluida la de las versiones recientes de Python. | Alta | 2 | Un archivo de muestra con `match`, f-strings anidadas, genéricos y t-strings se resalta sin errores. |
| RF-22 | Ofrecer deshacer, sangría inteligente, comentar líneas, cierre de paréntesis, plegado y varios cursores. | Alta | 2 | Cada función tiene atajo y prueba automática. |
| RF-23 | Buscar y reemplazar en el archivo y en todo el proyecto, con expresiones regulares. | Alta | 2 | La búsqueda global omite `.venv` y lo indicado en `.gitignore`. |
| RF-24 | Abrir archivos por nombre y ejecutar acciones desde una paleta de comandos. | Media | 2 | Todas las acciones del menú están en la paleta. |
| RF-25 | Detectar si otro programa cambió un archivo abierto. | Alta | 2 | Con cambios sin guardar, pregunta y nunca descarta ninguna versión en silencio. |
| RF-26 | Conservar la codificación y los saltos de línea. | Alta | 2 | Guardar sin editar deja el archivo idéntico, byte por byte. |

### 2.5 Inteligencia de Python

| ID | Requisito | Prioridad | Fase | Criterio de aceptación |
|---|---|---|---|---|
| RF-27 | Autocompletar código, módulos y paquetes instalados en el entorno del proyecto. | Alta | 3 | Tras `uv add httpx`, `httpx.` ofrece sus miembros sin reiniciar. |
| RF-28 | Proponer y agregar importaciones que faltan. | Alta | 3 | Al completar `Path` se agrega `from pathlib import Path`. |
| RF-29 | Señalar errores en la línea y en un panel de problemas. | Alta | 3 | Una importación inexistente se marca y desaparece al corregirla. |
| RF-30 | Mostrar documentación, firma y tipos. | Alta | 3 | Funciona con la biblioteca estándar y con paquetes instalados. |
| RF-31 | Ir a la definición, buscar referencias y renombrar en todo el proyecto. | Alta | 3 | Renombrar muestra los archivos afectados y se puede deshacer. |
| RF-32 | Formatear y ordenar importaciones con ruff, a petición o al guardar. | Alta | 3 | Se respeta la configuración de ruff del proyecto. |
| RF-33 | Reiniciar el servidor de lenguaje si falla. | Alta | 3 | Al forzar su cierre, la edición continúa y el servicio vuelve solo. |

### 2.6 Ejecución, dependencias y terminal

| ID | Requisito | Prioridad | Fase | Criterio de aceptación |
|---|---|---|---|---|
| RF-34 | Abrir varias terminales integradas en la carpeta del proyecto. | Alta | 4 | Funcionan programas interactivos, colores y `Ctrl+C`. |
| RF-35 | Ejecutar el archivo actual o una configuración guardada con `uv run`. | Alta | 4 | Admite argumentos y variables de entorno; se puede detener junto con sus procesos hijos. |
| RF-36 | Ver, agregar, quitar y actualizar dependencias. | Alta | 4 | El resultado coincide con `uv add`, `uv remove` y `uv lock`. |
| RF-37 | Cambiar la versión de Python y recrear el entorno. | Alta | 4 | Pide confirmación antes de reemplazar `.venv`. |
| RF-38 | Abrir proyectos sin uv, con `requirements.txt` o un entorno existente. | Alta | 4 | Usa ese entorno y no modifica nada sin permiso. |

### 2.7 Pruebas, depuración y Git

| ID | Requisito | Prioridad | Fase | Criterio de aceptación |
|---|---|---|---|---|
| RF-39 | Descubrir y ejecutar pruebas de pytest y unittest. | Alta | 5 | Se ejecuta una sola prueba y un fallo lleva a su línea. |
| RF-40 | Depurar con debugpy: puntos de interrupción, avance paso a paso, variables y pila. | Alta | 5 | Funciona con un script, una prueba y un servidor web con hilos. |
| RF-41 | Ver cambios y diferencias, preparar, confirmar y cambiar de rama. | Alta | 6 | Codia muestra el mismo estado que `git status`. |
| RF-42 | Enviar y recibir cambios con las credenciales ya configuradas en Git. | Media | 6 | Codia no pide ni guarda contraseñas de Git. |

### 2.8 Configuración e instalación

| ID | Requisito | Prioridad | Fase | Criterio de aceptación |
|---|---|---|---|---|
| RF-43 | Configurar fuente, tamaño, atajos y transparencia. | Media | 2 | Los cambios se aplican sin reiniciar. |
| RF-44 | Restaurar pestañas, paneles y posición al reabrir un proyecto. | Media | 2 | El proyecto vuelve como estaba. |
| RF-45 | Instalar y desinstalar Codia sin permisos de administrador. | Alta | 7 | Funciona en un Windows 11 limpio y al desinstalar no toca los proyectos. |

### 2.9 Django, archivos .env y Celery (versión 1.1)

| ID | Requisito | Prioridad | Fase | Criterio de aceptación |
|---|---|---|---|---|
| RF-46 | Crear el proyecto Backend con los paquetes elegidos y `django-admin startproject core .`. | Alta | 8 | Los archivos son iguales a los que da `django-admin`, sin nada agregado por Codia. |
| RF-47 | Desmarcar y agregar paquetes antes de crear, y recordar la selección. | Alta | 8 | El siguiente proyecto aparece con la misma selección. |
| RF-48 | Proponer los nombres de los `.env` al escribir, avisar de los que no existen e ir a su línea. | Alta | 9 | Funciona con `os.getenv`, `os.environ`, `env` y `config`. |
| RF-49 | No mostrar nunca los valores en sugerencias, registros ni errores, y crear `.env.example` solo con nombres. | Alta | 9 | Ningún valor aparece fuera del propio `.env`. |
| RF-50 | Usar referencias de 1Password de forma opcional, sin escribir secretos en el disco. | Alta | 9 | Sin 1Password todo funciona igual y no hay avisos. Con él, el programa recibe los secretos. |
| RF-51 | Avisar si Git va a guardar un `.env`. | Alta | 9 | Aparece el aviso y se puede ignorar el archivo. |
| RF-52 | Reconocer un proyecto de Django y mostrar sus aplicaciones y paquetes. | Alta | 10 | El panel aparece solo si hay `manage.py`. |
| RF-53 | Crear una aplicación y ofrecer agregarla a `INSTALLED_APPS`. | Alta | 10 | Se enseña el cambio y sin aceptar no se escribe nada. |
| RF-54 | Ejecutar cualquier orden de `manage.py` con botones y atajos. | Alta | 10 | También salen las órdenes propias del proyecto. |
| RF-55 | Señalar los paquetes sin configurar y ofrecer el fragmento de su documentación. | Media | 10 | Se inserta solo si se acepta y `check` no encuentra problemas. |
| RF-57 | Crear una variable eligiendo bóveda, elemento y campo de 1Password, sin usar la terminal. | Alta | 9 | En el `.env` queda `NOMBRE="op://…"` y nunca se reemplaza un valor sin preguntar. |
| RF-56 | Iniciar y detener el servidor, el worker y beat, cada uno en su pestaña. | Alta | 11 | Se inician juntos o por separado, con `--pool=solo`. |

Codia no instala, configura ni comprueba Redis ni PostgreSQL.

### 2.10 Claude Code (versión 1.2)

| ID | Requisito | Prioridad | Fase | Se cumple cuando |
|---|---|---|---|---|
| RF-58 | Abrir Claude Code en la carpeta del proyecto con un botón o un atajo. | Alta | 12 | Repetirlo lleva a la misma pestaña y, desde ella, al editor. |
| RF-59 | Señalarle el archivo o las líneas elegidas. | Alta | 12 | Se guarda antes, se escribe la referencia y no se envía sola. |
| RF-60 | Continuar o elegir una conversación anterior. | Media | 12 | Se abre con `--continue` o `--resume`. |
| RF-61 | Que sea opcional y respete los permisos de Claude Code. | Alta | 12 | Sin él no cambia nada. Solo se abre en proyectos de confianza y sin opciones que salten permisos. |

## 3. Requisitos no funcionales

Equipo de referencia: **Intel Core i5-8500, gráficos Intel UHD 630, 16 GB de RAM, Windows 11**. Las cifras son metas; la fase 0 dirá si son realistas, y cualquier ajuste se te consultará.

### 3.1 Rendimiento

| ID | Requisito | Fase | Cómo se mide |
|---|---|---|---|
| RNF-01 | Pantalla de inicio visible en menos de 1 s. | 1 | Mediana de 10 arranques con la aplicación compilada en modo *release*. |
| RNF-02 | De tecla a fotograma listo en menos de 16 ms en el percentil 95. Cuenta el trabajo de Codia, no la espera al refresco del monitor. | 0 | Escritura simulada en un archivo de 50 000 líneas. |
| RNF-03 | Menos de 300 MB de RAM, sin contar servidores de lenguaje ni procesos del usuario. | 2 | Proyecto mediano con 10 archivos abiertos. |
| RNF-04 | Uso de CPU cercano a 0 % en reposo. | 2 | Menos del 1 % de media durante 5 minutos sin actividad. |
| RNF-05 | Ninguna operación de disco, red o proceso bloquea la interfaz. | Todas | La interfaz responde mientras uv descarga Python. |

### 3.2 Gráficos y compatibilidad

| ID | Requisito | Fase | Cómo se mide |
|---|---|---|---|
| RNF-06 | Funcionar con fluidez en gráficos integrados. No se exige tarjeta dedicada. | 0 | RNF-02 se cumple en la UHD 630. |
| RNF-07 | Con dos GPU, preferir la integrada para ahorrar energía y permitir elegir la dedicada. | 7 | Sujeto a que GPUI o Windows lo permitan; se comprueba en la fase 0. |
| RNF-08 | Funcionar en Windows 11 de 64 bits, con escalas de 100 a 200 % y varios monitores. | 2 | Revisión visual a 100, 150 y 200 %. |
| RNF-09 | Admitir rutas con espacios, acentos y más de 260 caracteres. | 2 | Pruebas automáticas con esas rutas. |

### 3.3 Apariencia y uso

| ID | Requisito | Fase | Cómo se mide |
|---|---|---|---|
| RNF-10 | Interfaz siempre oscura. | Todas | Ninguna pantalla ni diálogo propio aparece en claro. |
| RNF-11 | Aspecto *liquid glass*: fondo Mica y paneles translúcidos, con el código sobre un fondo casi opaco. | 1 | El texto cumple un contraste mínimo de 4.5:1. |
| RNF-12 | Ofrecer un modo sin transparencia y respetar el ajuste de Windows. | 2 | Al desactivar la transparencia en Windows, Codia usa fondos sólidos. |
| RNF-13 | Todos los textos en español, en archivos de idioma separados. | Todas | Una prueba detecta textos sin traducir. La salida de uv, Python y otras herramientas se muestra en su idioma original. |
| RNF-14 | Todas las acciones principales se pueden usar con el teclado. | Todas | Se crea, edita y ejecuta un proyecto sin ratón. |

### 3.4 Seguridad y privacidad

| ID | Requisito | Fase | Cómo se mide |
|---|---|---|---|
| RNF-15 | No ejecutar código de un proyecto abierto hasta que confirmes que confías en él. | 2 | Un proyecto malicioso de prueba no ejecuta nada al abrirse. |
| RNF-16 | Pasar los argumentos de los procesos por separado, sin construir comandos de texto. | Todas | Nombres con `&`, `;` o comillas no ejecutan nada adicional. |
| RNF-17 | Buscar los ejecutables en rutas confiables, nunca en la carpeta del proyecto. | 1 | Un `uv.exe` falso en el proyecto se ignora. |
| RNF-18 | No enviar telemetría ni código a ningún servidor. | Todas | Solo hay conexiones de herramientas que tú inicias. |
| RNF-19 | Revisar vulnerabilidades y licencias de las dependencias. | Todas | `cargo audit` y `cargo deny` sin hallazgos graves sin resolver. |

### 3.5 Estabilidad

| ID | Requisito | Fase | Cómo se mide |
|---|---|---|---|
| RNF-20 | Guardar de forma atómica. | 2 | Interrumpir un guardado deja la versión anterior o la nueva, nunca una mezcla. |
| RNF-21 | Recuperar los cambios sin guardar tras un cierre inesperado. | 2 | Se pierden como máximo los últimos 5 s. |
| RNF-22 | Aislar los fallos de las herramientas externas. | Todas | Cerrar a la fuerza uv, basedpyright o ruff no cierra Codia. |
| RNF-23 | Guardar registros locales con rotación y sin contenido de los archivos. | 1 | Se abren desde el menú de ayuda. |

### 3.6 Calidad del código

| ID | Requisito | Fase | Cómo se mide |
|---|---|---|---|
| RNF-24 | Mantener el núcleo independiente de la interfaz. | Todas | `dominio` y `aplicacion` compilan sin GPUI. |
| RNF-25 | Código limpio, sin duplicación innecesaria. | Todas | `cargo fmt` y `cargo clippy` sin avisos. |
| RNF-26 | Probar la lógica automáticamente. | Todas | Al menos 80 % de cobertura en `dominio` y `aplicacion`. |

## 4. Arquitectura

**Tecnologías:** Rust, GPUI y `gpui-kit` para la interfaz, tree-sitter para el resaltado, basedpyright y ruff mediante LSP, debugpy mediante DAP y uv para Python.

Se usa arquitectura hexagonal: la lógica define qué necesita y los adaptadores lo resuelven.

```text
interfaz ──────────► aplicacion ──────────► dominio
                         ▲
infraestructura ─────────┘
(uv, LSP, archivos, terminal, Git)
```

- **`dominio`:** proyecto, versión de Python, plantilla y documento. No conoce archivos, procesos ni ventanas.
- **`aplicacion`:** casos de uso, como "crear proyecto", y las interfaces (*traits*) que necesitan.
- **`infraestructura`:** implementa esas interfaces con herramientas reales.
- **`interfaz`:** pantallas, componentes, tema y textos. También une las piezas al arrancar.

Los patrones se aplican solo cuando resuelven un problema real. De entrada: *Adapter* para herramientas externas, *Command* para la paleta y los atajos, y *Observer* para avisar de cambios. No habrá sistema de extensiones en la 1.0.

**Riesgos conocidos**

- **La API de GPUI puede cambiar.** Se fijan versiones exactas y se actualiza solo entre fases.
- **El editor de `gpui-kit` puede quedarse corto.** Su documentación no confirma plegado ni varios cursores (RF-22). La fase 0 lo comprueba.
- **La salida JSON de uv puede cambiar.** Un único adaptador la interpreta, con pruebas sobre muestras reales.

## 5. Fases y forma de trabajo

Se usa Kanban con una sola fase activa. Cada fase se divide en entregas pequeñas que funcionan por sí mismas.

| Fase | Resultado que podrás probar |
|---|---|
| 0. Prueba técnica | Ventana Mica con un archivo de 50 000 líneas y autocompletado real en tu equipo. |
| 1. Inicio y proyectos | Crear un proyecto con la versión de Python elegida y reabrirlo desde recientes. |
| 2. Edición | Trabajar con los archivos de un proyecto de principio a fin. |
| 3. Inteligencia de Python | Autocompletado, importaciones, errores y renombrado. |
| 4. Ejecución | Terminal, `uv run` y gestión de dependencias. |
| 5. Pruebas y depuración | Ejecutar pruebas y depurar paso a paso. |
| 6. Git | Revisar, confirmar y enviar cambios. |
| 7. Entrega | Instalador y optimización final: versión 1.0. |
| 8. Proyecto Backend | Crear un proyecto de Django con tus paquetes. |
| 9. Archivos .env | Nombres en el editor y secretos en 1Password. |
| 10. Django | Panel, aplicaciones nuevas y órdenes de `manage.py`. |
| 11. Celery y entrega | Worker y beat junto al servidor: versión 1.1. |
| 12. Claude Code | Abrirlo y señalarle código: versión 1.2. |

**La fase 0 decide si se continúa con GPUI.** Debe cumplir RNF-02 y RNF-06, mostrar Mica, autocompletar con basedpyright y aclarar el plegado, los varios cursores y la elección de GPU. Si falla, se detiene el trabajo y se te presentan alternativas.

**Una fase termina cuando:**

1. Se cumplen todos sus requisitos de prioridad alta, y los de prioridad media que no hayas aplazado.
2. Las pruebas pasan, también las de fases anteriores.
3. `fmt`, `clippy` y las revisiones de seguridad no muestran problemas.
4. Se midió el rendimiento y se anotaron los resultados.
5. La probaste y diste tu visto bueno. Hasta entonces no empieza la siguiente.

## 6. Pendiente de tu parte

Las decisiones que faltan están en [`PENDIENTES.md`](PENDIENTES.md).
