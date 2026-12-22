# Logo de Codia

Una serpiente (Python) que forma la «C» de Codia y, a la vez, el signo `<`. Con el `>` amarillo se lee `< >`: código. La inclinación y las estelas dan la velocidad.

| Archivo | Uso |
|---|---|
| `codia.svg` | Original, con fondo. |
| `codia-simbolo.svg`, `codia-simbolo-512.png` | Sin fondo, para documentos y web. |
| `codia-pequeno.svg` | Simplificado, para 32 px o menos. |
| `codia-*.png` | Generados. Codia usa el de 32 en la barra de título y el de 128 en el inicio. |
| `codia-instalador.png` | Generado. Franja izquierda del instalador. |
| `codia.ico` | Generado. Icono del ejecutable y de la ventana, de 16 a 256 px. |

Colores: azul `#8CCBFF` a `#2F7FE0`, amarillo `#FFE27A` a `#FFB92E`, fondo `#22324F` a `#0B111E`.

Tras cambiar un SVG, regenera el resto desde la raíz del proyecto:

```powershell
cargo run -p codia-interfaz --example generar_logo
```
