# Verificación de edición, navegación y envío

Esta revisión corresponde a los flujos de la primera versión definidos en los [requisitos funcionales](requisitos-funcionales.md). Se usaron notas ficticias, carpetas temporales y un remoto Git de prueba. No se probó el envío de notas a GitHub ni se usaron credenciales personales.

| Requisitos | Comprobaciones |
| --- | --- |
| `RF-01`–`RF-04` | Crear, editar y reabrir notas; recorrer carpetas y subcarpetas; buscar por título y por contenido, abrir la coincidencia elegida y mostrar un aviso si no hay resultados. |
| `RF-05`, `RF-22` | Seleccionar el destino de un enlace entre notas homónimas por su ruta relativa, cancelar sin insertar nada, seguir el enlace y avisar si el destino no existe. |
| `RF-06`, `RF-11` | Guardar solo con `Ctrl+G`. Al salir o cambiar de nota con un borrador, volver conserva el texto y descartar no lo escribe. Ante un error de escritura, el texto sigue disponible para reintentar. |
| `RF-07` | Crear, buscar, navegar, editar y guardar sin red. Reabrir la nota guardada con el remoto inaccesible. |
| `RF-08`, `RF-09` | Guardar primero en disco, enviar solo los bytes guardados y no intentar el envío si falla la escritura. Conservar y mostrar pendientes al reabrir; mostrar el estado sincronizado solo tras la confirmación del remoto. |
| `RF-10` | Mostrar el asistente en una carpeta nueva y permitir omitirlo sin red. Detectar una configuración inválida y volver a mostrar una vinculación persistida, sin pedir credenciales ni escribir en las notas. |

Pasaron `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings` y las 32 pruebas de `cargo test --locked`. Los recorridos de enlaces, guardado, envío y configuración se comprobaron también en una terminal con la red aislada. El agente SSH y el acceso a un repositorio de notas real no formaron parte de esa prueba.

La recepción automática y la clasificación de errores se comprobaron en la verificación posterior.

## Verificación adicional: carpetas (`RF-18`)

En una pseudoterminal se comprobó la creación con `c`, el renombrado con `r` y la apertura mediante `Ctrl+O` de una nota enlazada después del renombrado. Las pruebas automatizadas cubren subcarpetas, destinos relativos, nombres ocupados y restauración de enlaces cuando falla el renombrado. No se usó GitHub.

## Verificación adicional: sincronización, papelera y enlaces entrantes

- `RF-12`: con un borrador activo, `F5` reintenta el envío sin volver a guardar. Al recuperar el remoto, la versión guardada llega y el borrador sigue intacto.
- `RF-13`: dos copias con cambios incompatibles conservan las dos versiones sin sobrescribirlas. `F6` muestra la ruta en conflicto y el aviso persiste al reabrir.
- `RF-16`: se comprobó cancelar y confirmar el envío a la papelera, reiniciar y restaurar sin red. Si la ruta original ya está ocupada, la nota que la ocupa queda intacta y la eliminada sigue en la papelera.
- `RF-20`: `F7` muestra solo notas con enlaces reales al destino, no menciones ni enlaces a homónimos de otra carpeta. Se comprobó la apertura del resultado y el estado sin enlaces.

## Verificación de movimientos, recepción, resolución e historial

- `RF-14`: cambios de nombre y carpeta, enlaces entrantes y salientes, autorreferencias, espacios y destinos ocupados.
- `RF-15`: dos copias y un remoto temporal, recepción inicial y durante la edición, divergencia compatible, borrador protegido y recuperación de una integración interrumpida con cambios externos.
- `RF-17`: comparación, cancelación, elecciones diferentes por nota e integración combinada confirmada con `Ctrl+G`. Se comprobó que el commit resultante conserva los dos padres.
- `RF-19`: consulta de revisiones de Git y copias anteriores sin Git. En pseudoterminal se comprobó que cargar una versión no reemplaza el archivo antes de `Ctrl+G`.
- `RF-24`: errores simulados de red, acceso, certificado y causa desconocida, y conflictos reales entre copias Git locales. No se utilizaron credenciales ni repositorios personales.

## Resultado de la regresión (QA-01)

Los flujos de la matriz y las verificaciones adicionales pasaron. `cargo fmt --all -- --check`, `cargo clippy --locked --offline --all-targets -- -D warnings` y `cargo test --locked --offline` terminaron sin errores. Las 59 pruebas automatizadas pasaron también con la red aislada. Los recorridos de traslado, historial, recepción con un borrador activo y resolución de conflictos se probaron además en pseudoterminal.

No se probó un envío a un repositorio real de GitHub ni el acceso con credenciales personales. En la regresión `QA-01`, el índice local compartido de `TEC-02` seguía pendiente: la búsqueda y los enlaces entrantes consultaban los archivos guardados.

## Índice local compartido (TEC-02)

La búsqueda y los enlaces entrantes usan un índice en memoria reconstruible a partir de los `.md` guardados. El índice conserva títulos, contenido y destinos de enlaces ya resueltos, se actualiza al guardar, mover, renombrar, eliminar y recibir cambios, y reconcilia modificaciones externas en disco antes de consultar. No modifica la fuente de verdad ni requiere red.

Las pruebas `tests/local_index.rs` cubren la actualización tras guardar, editar en disco, mover y eliminar notas, la recuperación de una nota ilegible y la exclusión de `.git`, `.embrace-history`, `.embrace-trash` y enlaces simbólicos. Se verificaron con `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings` y `cargo test --locked`.
