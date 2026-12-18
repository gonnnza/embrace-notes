# DEC-05: reintento de envío al volver la conexión

**Estado:** implementado para fallos de conexión identificados. El primer reintento se realiza tras 15 segundos y la espera se duplica hasta 5 minutos. Al reabrir, se comprueba el marcador local de fallo transitorio. [Issue DEC-05](https://github.com/gonnnza/embrace-notes/issues/5).

## Decisión

Reintentar automáticamente el envío de **cambios ya guardados** cuando vuelva la conexión, mientras Embrace esté abierto. Si se abre la aplicación con envíos pendientes por un fallo transitorio, incluirlos en el primer ciclo de sincronización en segundo plano. Esta política complementa la [recepción automática de DEC-04](recepcion-de-cambios.md), sin exigir conexión para editar o guardar.

| Situación | Comportamiento propuesto |
| --- | --- |
| Hay pendientes por falta de conexión o fallo transitorio confirmado | Reintentar al detectar la reconexión. Si no hay un aviso fiable de reconexión, volver a intentar con espera creciente (por ejemplo, 15, 30 y 60 segundos, hasta un máximo de 5 minutos entre intentos). |
| Hay problemas de acceso, divergencia o conflicto | Pausar los reintentos automáticos e informar qué revisar. No forzar el envío. |
| No se puede identificar la causa del fallo | Informar un error sin atribuirlo a la red, conservar los pendientes y permitir el reintento manual. |
| No hay pendientes o ya hay una operación Git en curso | Si no hay nada que enviar, no iniciar un envío. Si hay otra operación en curso, esperar su resultado y reevaluar antes de actuar. |

El reintento manual sigue disponible (`RF-12`). Tanto el manual como el automático usan los cambios guardados; ninguno escribe el texto del editor ni reemplaza a `Ctrl+G`. Un envío solo se muestra como sincronizado después de confirmarse (`RF-09`).

## Alternativas consideradas

- **Automático con confirmación:** pedir permiso para enviar cada vez que vuelva la conexión. Da más control, pero interrumpe el flujo y retrasa el envío hasta que la persona responda.
- **Solo manual:** evita envíos en segundo plano y simplifica el flujo, pero deja la copia remota desactualizada hasta que la persona actúe.

Se eligió el reintento automático tras fallos transitorios porque evita esos pasos extra sin enviar borradores ni insistir ante errores que requieren intervención.

## Validación al implementar

Con un remoto Git local de prueba, simular pérdida de conexión, reconexión y reapertura con pendientes. Verificar que se envía solo la versión guardada, que no se solapan operaciones Git y que un problema de acceso o conflicto no crea un bucle de reintentos. El intervalo exacto puede ajustarse durante la implementación sin cambiar esta política.
