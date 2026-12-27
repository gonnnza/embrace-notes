# DEC-03: integración Git y recuperación ante interrupciones

**Estado:** envío, recepción e integración con `git2`, con recuperación confirmada por la persona usuaria. Verificación funcional con remotos locales de prueba. [Issue DEC-03](https://github.com/gonnnza/embrace-notes/issues/3).

## Recomendación

Usar **una biblioteca Git embebida** sobre una copia local dedicada al repositorio de notas para que el binario no necesite el ejecutable `git`. La preparación local usa `git2` con `libgit2` incluida. Se recomienda un repositorio privado en GitHub.

**Autenticación inicial:** la [GitHub App](inicio-de-sesion-github.md) usa el navegador y guarda la sesión en el llavero del sistema. Si la app no está configurada se conserva `gh`, incluida la autorización por código temporal cuando hace falta. La API de GitHub permite comprobar o crear `EmbraceNotes` privado. El adaptador Git usa la credencial HTTPS en memoria para el remoto correspondiente, sin escribirla en la URL ni en la configuración de notas. Los remotos SSH existentes conservan el agente del sistema. Tras vincular la carpeta, el editor y el guardado local siguen funcionando sin red.

| Alternativa | Evaluación |
| --- | --- |
| Git del sistema | Reutiliza credenciales y herramientas conocidas, pero requiere una instalación previa. |
| Biblioteca Git embebida | Permite distribuir el binario sin exigir el ejecutable. La autenticación SSH con agente se validó con `git2`; quedan empaquetado y diagnóstico en un Linux limpio. |
| API de GitHub como integración principal | No sustituye el historial ni la recuperación local y añade gestión de credenciales. No recomendada para el flujo sin conexión. |

**Reglas de URL de Git:** si una regla global `insteadOf` convierte el remoto HTTPS de Embrace en SSH para el mismo propietario y repositorio de GitHub, Embrace usa HTTPS con la configuración local de esa carpeta. No modifica la configuración global. Si cambia el destino o se define otra URL de envío, la vinculación se detiene.

## Flujo normal

1. **Guardar antes de sincronizar.** Solo `Ctrl+G` guarda el borrador en disco. Se confirma el resultado local sin esperar a GitHub. Si Git falla después, la nota guardada queda en disco.
2. **Registrar cambios propios.** Serializar las operaciones Git y preparar solo archivos de operaciones guardadas de Embrace, no todos los archivos del repositorio ni el búfer. Si hay cambios externos o un área de preparación que no puede atribuir a Embrace, no mezclarlos automáticamente en un commit. El reintento manual no guarda borradores.
3. **Enviar sin forzar.** Si el remoto rechaza el envío o no responde, mantener los commits locales y el estado pendiente. Un rechazo por divergencia no implica por sí solo que exista un conflicto de contenido.
4. **Descargar antes de aplicar.** Separar `fetch` de la integración. Si el avance es lineal, preparar el árbol del commit entrante. Si hay divergencia, calcular la integración en un índice en memoria, fuera del índice y los archivos visibles. Si hay conflicto, conservar las revisiones local y remota y registrar las rutas afectadas. Aplicar es un paso separado: antes se debe validar que la rama y los archivos sigan en el estado esperado y que no se pise ningún borrador ni cambio local externo. Una resolución editada se guarda solo con `Ctrl+G`.

La recepción automática se define en [DEC-04](recepcion-de-cambios.md) y el reintento automático de **envíos** pendientes tras fallos transitorios en [DEC-05](reintento-automatico.md).

## Envío implementado (RF-08 y RF-09)

La [configuración inicial](../README.md#envío-a-github) requiere un remoto `embrace` en la raíz de notas. Después de escribir la nota se registra una copia exacta de los bytes guardados y su ruta relativa en `embrace-outgoing/` dentro del directorio de metadatos Git. Si falla el guardado, no se registra un envío. Si falla el registro de la copia, se indica que la nota solo se guardó localmente.

Un trabajador procesa las copias en orden. Crea commits en `refs/embrace/outbox` a partir de la versión anterior o de `refs/remotes/embrace/main` si existe al iniciar el historial. No usa el índice, la rama activa ni el búfer de edición. Cada copia se retira de la cola solo después de registrar su contenido. El envío a `refs/heads/main` no es forzado. Solo tras el éxito del transporte sin rechazo se actualiza `refs/embrace/confirmed`.

Al reabrir, una cola no vacía o una diferencia entre las referencias de envío y confirmación indica pendientes. Si durante el envío se guarda otra versión, la confirmación anterior no marca la nueva como sincronizada. El próximo `Ctrl+G` incluye los pendientes. Ante un fallo transitorio comprobado se registra un marcador para reintentar automáticamente.

## Reintento manual y protección ante conflictos (RF-12 y RF-13)

`F5` en la lista o en el editor vuelve a solicitar el envío pendiente al mismo trabajador. No crea una copia del editor ni lee el borrador. Si el envío está en curso o ya se confirmó, no se inicia otro.

Cuando el remoto rechaza una actualización por divergencia, se descarga `main` en la referencia local `refs/embrace/incoming`. Se compara con `refs/embrace/outbox`, no con la rama activa del usuario. Una divergencia compatible se puede integrar en el siguiente ciclo de recepción. Si hay conflictos, el registro conserva ambas revisiones y las rutas relativas afectadas. `F6` permite consultar esas rutas, incluso después de reiniciar. La cola conserva los guardados posteriores sin sustituir el registro de conflicto.

## Recepción, resolución y diagnóstico (`RF-15`, `RF-17`, `RF-24`)

La descarga no modifica archivos visibles. Antes de aplicar se comprueba si cambia la nota activa y se pospone la integración si tiene un borrador. Se validan las rutas y el contenido anterior de cada archivo Markdown. La comparación interactiva desde la lista (`F6`) permite elegir una versión o combinar y editar las dos. `Ctrl+G` confirma el conjunto y genera una integración con los dos padres sin forzar el envío.

Los fallos de conexión identificados permiten reintentar con espera creciente. Ante errores de autenticación o certificado se indica revisar SSH; ante cambios incompatibles se ofrece la comparación. Los fallos ambiguos se muestran como pendientes sin reproducir mensajes del transporte que puedan incluir datos privados.

## Recuperación

La preparación deja un registro en los metadatos Git locales (`refs/embrace/integration/pending`), no en la rama de notas. La referencia se publica solo cuando el registro está completo y conserva ambas revisiones, el árbol candidato o las rutas conflictivas. Si se interrumpe antes de publicar esa referencia se puede volver a preparar: no se cambió la rama, el índice en disco ni los archivos visibles. Si la referencia ya se publicó, al reabrir se puede recuperar el pendiente sin reemplazarlo por otro.

Aplicar cambios a varios archivos **no es una operación atómica**. Antes de escribir se publica `refs/embrace/integration/applying` con el candidato y la revisión previa, si existía. Si se interrumpe la aplicación, `F4` desde la lista permite confirmar la recuperación. Se vuelve a verificar que cada archivo corresponda a la versión anterior o a la candidata. **Solo se continúa si es seguro y la persona confirma.** Si hay cambios inesperados, se detiene la operación y se conservan ambas revisiones.

| Interrupción | Resultado esperado al volver |
| --- | --- |
| Después de guardar localmente, antes de registrar el cambio | La nota guardada sigue en disco. Se muestra como pendiente si Embrace puede atribuir el cambio a la operación; si no, se informa que necesita revisión, sin incluirlo automáticamente en un envío. |
| Después de crear el commit, antes de confirmar el envío | Se conserva el commit. Al recuperar acceso, se compara con el remoto para saber si llegó antes de volver a intentar. |
| Durante la preparación de una integración | La copia visible no cambia. Se pueden inspeccionar o volver a preparar los cambios desde las revisiones conservadas. |
| Durante la aplicación en la copia visible | Se contrastan las rutas y revisiones con el registro. Si no hay evidencia suficiente para continuar sin pérdida, se conservan las versiones y se informa qué necesita revisión; no se reemplazan archivos automáticamente. |

## Validación antes de cerrar la decisión

Probar con notas ficticias, dos copias y un remoto Git local temporal: guardado seguido de un fallo de envío, commit cuyo envío no pudo confirmarse, divergencia compatible, conflicto real y recuperación en cada fase. Para la autenticación, comprobar el acceso a un remoto SSH de prueba sin el ejecutable `git`, y comprobar también qué ocurre sin agente o con una clave de prueba no autorizada. En la recuperación, verificar que no haya continuación automática y que no se ofrezca continuar si hay archivos modificados que no se pueden preservar. El reintento no debe guardar borradores; la CLI debe distinguir red, acceso y conflicto cuando hay evidencia, sin adivinar en casos ambiguos.

### Resultado de la validación SSH

Se validó el acceso con `git2` 0.21 (características `ssh` y `vendored-libgit2`) y `git` ausente del `PATH`:

- Con una clave autorizada cargada en un `ssh-agent` temporal, `Cred::ssh_key_from_agent("git")` completó un `fetch` de `refs/heads/main` desde el remoto actual del proyecto y la identidad del servidor se verificó contra `known_hosts`. Sin `known_hosts`, falló con error de certificado.
- Sin agente o con una clave de prueba no autorizada, un callback que siempre devuelve `Cred::ssh_key_from_agent` vuelve a pedir credenciales indefinidamente (no terminó en 10 s). El futuro transporte debe limitar los intentos o comprobar la disponibilidad del agente y convertir el fallo en un error de acceso, sin bloquear ni perder los cambios pendientes. Al cortar tras el primer intento fallido, el `fetch` terminó con error controlado.
- El envío se probó con remotos Git locales temporales, incluidos fallos, rechazos y recuperación tras reabrir. No se hizo `push` a GitHub para validar el flujo.
