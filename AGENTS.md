# Instrucciones del proyecto Embrace Notes

Embrace Notes es una aplicación interactiva de terminal en Rust para tomar notas personales a diario, trabajar sin conexión y sincronizar con GitHub.

## Fuentes de verdad

- [`docs/requisitos-funcionales.md`](docs/requisitos-funcionales.md): alcance y criterios de aceptación, identificados por RF.
- [`docs/requisitos-y-decisiones.md`](docs/requisitos-y-decisiones.md): decisiones confirmadas, propuestas y preguntas abiertas.
- [`docs/arquitectura.md`](docs/arquitectura.md): arquitectura propuesta. Las bibliotecas, el formato de los enlaces y la estrategia Git no se consideran cerrados por aparecer allí.

## Cómo trabajar

- No iniciar la implementación si la tarea es de análisis, documentación o diseño. Antes de implementar un cambio, identificar los RF afectados y respetar sus criterios de aceptación.
- Si una decisión cambia el alcance o el comportamiento visible, acordarla primero y registrarla en `docs`. Mantener los identificadores RF existentes.
- Separar la interfaz de terminal, los casos de uso, las reglas de notas y enlaces, el almacenamiento y la integración con Git. Evitar dependencias o abstracciones que no resuelvan una necesidad concreta.
- Escribir todo el código en inglés: identificadores, nombres de módulos y pruebas, comentarios y documentación de API. Esto no define el idioma de la interfaz ni de la documentación del proyecto en `docs`.
- No hacer commits, pushes ni cambios destructivos en el repositorio de desarrollo sin pedido explícito.
- Cuando se autorice publicar cambios, hacer el push por funcionalidad: completar y verificar una funcionalidad por vez, y no mezclar cambios ajenos en el mismo envío.

## Comportamientos que no se deben romper

- Solo `Ctrl+G` guarda el texto de una nota. Cambiar de nota, salir, usar `Ctrl+S` o sincronizar no guarda la edición pendiente.
- El guardado local ocurre primero. Si GitHub no responde o rechaza el envío, los cambios guardados quedan pendientes. Un conflicto no debe sobrescribir ninguna versión en silencio.
- Para distinguir títulos repetidos, mostrar la ruta relativa al repositorio y usarla para elegir el destino del enlace. Mover o renombrar notas y carpetas no debe romper enlaces existentes.
- Para trabajar sobre requisitos, guardado, enlaces o sincronización, usar la skill `embrace-notes` cuando aporte una lista de verificación.

## Verificación

Cuando exista un proyecto Cargo y se modifique código Rust, verificar formato, análisis estático y pruebas:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Para cambios solo de documentación, revisar los enlaces, la coherencia entre archivos y los criterios de aceptación. Informar qué se comprobó y qué quedó sin verificar.
