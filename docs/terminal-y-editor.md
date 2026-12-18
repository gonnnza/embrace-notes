# DEC-01: terminal, editor y plataformas

**Estado:** Ratatui, Crossterm y `ratatui-textarea` adoptados; prototipo validado en una pseudoterminal de Linux. La plataforma inicial es Linux x86_64; macOS, Windows, WSL y sesiones con SSH o tmux quedan sin validar. [Issue DEC-01](https://github.com/gonnnza/embrace-notes/issues/1).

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

El primer prototipo comprobó los atajos con una copia en memoria. En una pseudoterminal de Linux (`TERM=xterm-256color`) se verificaron ambos atajos, `Ctrl+S` sin bloqueo por control de flujo, pegado multilínea UTF-8, redimensionado a 44×9 y 100×30 con el texto intacto, descarte y restauración de la terminal.

El [editor local](../README.md#editor-local) ya permite crear, guardar y reabrir notas Markdown (`RF-01`). Solo `Ctrl+G` escribe en disco (`RF-06`); para volver a la lista con cambios pendientes se debe descartar explícitamente o volver al editor (`RF-11`). Queda pendiente la comprobación visual en una terminal gráfica de escritorio.
