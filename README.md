# Embrace Notes

Proyecto de una aplicación de terminal en Rust para tomar notas personales sin conexión y sincronizarlas con GitHub.

El proyecto está en etapa de definición de requisitos y arquitectura. El primer prototipo permite probar la [terminal y el editor](docs/terminal-y-editor.md).

En una terminal interactiva de Linux, ejecutá `cargo run --locked`. El prototipo permite editar y pegar texto. `Ctrl+G` toma una copia en memoria para comprobar el atajo; `Ctrl+S` no guarda. `Esc` sale o, si hay un borrador modificado, ofrece volver al editor o descartarlo. No escribe archivos ni sincroniza con GitHub.
