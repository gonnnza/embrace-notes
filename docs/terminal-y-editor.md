# DEC-01: terminal, editor y plataformas

**Estado:** Ratatui, Crossterm y `ratatui-textarea` integrados en un prototipo; queda la validación en la terminal habitual. [Issue DEC-01](https://github.com/gonnnza/embrace-notes/issues/1).

## Bibliotecas candidatas

| Biblioteca | Función | Evaluación |
| --- | --- | --- |
| [Ratatui](https://docs.rs/ratatui/) | Dibuja el editor, el navegador, los diálogos y el estado. | Recomendada. Permite combinar las vistas sin acoplarlas a las reglas de notas. |
| [Crossterm](https://docs.rs/crossterm/) | Lee teclas y eventos de redimensionado, y gestiona el modo crudo de la terminal. | Recomendado como backend. Embrace controla los atajos antes de pasar las teclas al editor. |
| [`ratatui-textarea`](https://docs.rs/ratatui-textarea/) | Editor multilínea con cursor, selección, ajuste visual de líneas y deshacer/rehacer. | Recomendado. Resuelve la edición básica sin imponer modos ni tomar decisiones sobre archivos. |
| [`edtui`](https://docs.rs/edtui/) | Editor integrado con atajos al estilo Vim o Emacs. | Alternativa si interesa ese estilo. No aporta una ventaja decisiva para la edición sin modos y sus atajos por defecto deben revisarse: en modo Emacs `Ctrl+G` cancela la búsqueda. |

## Plataforma y capacidades mínimas propuestas

- **Primera plataforma:** Linux x86_64 en una terminal interactiva local. Validar primero en la terminal habitual del proyecto. macOS, Windows, WSL y sesiones con SSH o tmux quedan sin garantía hasta probarlos.
- **Editor:** texto plano multilínea en UTF-8, desplazamiento y movimiento del cursor, inserción y borrado, selección, pegado multilínea y deshacer/rehacer. La vista se redimensiona sin cambiar el texto. No se requieren modos Vim, vista previa Markdown ni resaltado de sintaxis.
- **Guardado:** `Ctrl+G` se intercepta antes del widget y es el único atajo que guarda. `Ctrl+S` no guarda; cambiar de nota o salir con un borrador ofrece volver o descartar (`RF-06`, `RF-11`). El widget no escribe archivos ni sincroniza.

## Validación antes de cerrar la decisión

El prototipo (`cargo run --locked`) comprueba los atajos con una copia en memoria. No abre ni guarda archivos y no implementa la sincronización. Las pruebas unitarias cubren los atajos y volver o descartar desde el aviso de salida. En una pseudoterminal de Linux se verificaron ambos atajos, `Ctrl+S` sin bloqueo por control de flujo, pegado multilínea UTF-8, descarte y restauración de la terminal.

Antes de cerrar la decisión, repetir el recorrido en la terminal habitual y comprobar visualmente el redimensionado. El guardado real de `RF-06`, la creación y reapertura de notas de `RF-01` y el aviso al cambiar de nota de `RF-11` quedan para sus propias tareas.
