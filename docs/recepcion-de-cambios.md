# DEC-04: cuándo recibir cambios de GitHub

**Estado:** recepción automática confirmada. La frecuencia de consulta queda por definir. [Issue DEC-04](https://github.com/gonnnza/embrace-notes/issues/4).

## Decisión

Embrace busca cambios de GitHub **en segundo plano al abrirse y periódicamente mientras esté abierto**. Al recuperar la conexión, vuelve a intentar la recepción sin intervención de la persona usuaria. Si no hay un aviso de reconexión disponible, la siguiente consulta periódica retoma el flujo. La descarga y la preparación de la integración siguen [DEC-03](integracion-git-y-recuperacion.md). Las consultas no bloquean el editor y no se solapan con otras operaciones Git.

Recibir cambios no guarda borradores ni sustituye a `Ctrl+G`. Esta decisión automatiza la **recepción**. [DEC-05](reintento-automatico.md) define, por separado, cuándo reintentar automáticamente los **envíos** pendientes.

| Situación | Comportamiento propuesto |
| --- | --- |
| La revisión remota no afecta una nota con edición pendiente | Si la integración es segura, aplicar los cambios descargados e informar el resultado. Mantener el editor disponible durante la descarga. |
| La revisión remota afecta una nota abierta con un borrador | Mostrar la ruta de la nota, conservar el texto en edición y dejar la integración pendiente, sin aplicar solo una parte ni guardar el borrador. Para continuar, la persona usuaria puede volver a editar y decidir si guarda con `Ctrl+G` o descarta explícitamente. Antes de aplicar hay que verificar el estado actual otra vez. |
| Las revisiones guardadas son incompatibles | Conservar ambas versiones, indicar las notas afectadas y pasar al flujo de resolución. La resolución solo se guarda con `Ctrl+G`. |
| No hay conexión o falla la recepción | Mantener intactos la copia visible y el borrador. Informar que la recepción no está al día sin interrumpir la edición. Retomar los intentos automáticos cuando corresponda. |
| El envío se rechaza porque el remoto avanzó | Mantener el envío local pendiente. La recepción automática puede descargar la revisión más reciente, pero no sobrescribe los cambios locales ni fuerza el envío. |

## Alcance y verificación

Se descartó depender de una acción manual para recibir. La copia puede quedar temporalmente atrasada mientras no haya red, mientras la aplicación esté cerrada o mientras exista una integración bloqueada por un borrador o conflicto. La interfaz no debe dar por aplicada una revisión que solo ha descargado.

La implementación y sus pruebas corresponden a `RF-15`: comprobar recepción al abrir y durante una sesión, recuperación de la recepción tras perder la conexión, ausencia de operaciones Git solapadas y protección del borrador cuando cambia la nota activa. El intervalo de consulta y la espera entre fallos se definirán al implementar.
