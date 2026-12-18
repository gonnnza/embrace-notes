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

La recepción automática y la clasificación completa de errores de sincronización quedan fuera de esta verificación.

## Verificación adicional: carpetas (`RF-18`)

En una pseudoterminal se comprobó la creación con `c`, el renombrado con `r` y la apertura mediante `Ctrl+O` de una nota enlazada después del renombrado. Las pruebas automatizadas cubren subcarpetas, destinos relativos, nombres ocupados y restauración de enlaces cuando falla el renombrado. No se usó GitHub.

## Verificación adicional: sincronización, papelera y enlaces entrantes

- `RF-12`: con un borrador activo, `F5` reintenta el envío sin volver a guardar. Al recuperar el remoto, la versión guardada llega y el borrador sigue intacto.
- `RF-13`: dos copias con cambios incompatibles conservan las dos versiones sin sobrescribirlas. `F6` muestra la ruta en conflicto y el aviso persiste al reabrir.
- `RF-16`: se comprobó cancelar y confirmar el envío a la papelera, reiniciar y restaurar sin red. Si la ruta original ya está ocupada, la nota que la ocupa queda intacta y la eliminada sigue en la papelera.
- `RF-20`: `F7` muestra solo notas con enlaces reales al destino, no menciones ni enlaces a homónimos de otra carpeta. Se comprobó la apertura del resultado y el estado sin enlaces.
