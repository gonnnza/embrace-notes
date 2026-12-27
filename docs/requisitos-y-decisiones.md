# Requisitos y decisiones de Embrace

Este documento separa las decisiones confirmadas de las propuestas y las preguntas abiertas.

Los requisitos funcionales numerados y sus criterios de aceptación se listan en [Requisitos funcionales](requisitos-funcionales.md).

La [arquitectura propuesta](arquitectura.md) describe cómo se implementarían esos requisitos y qué decisiones técnicas quedan abiertas.

## Decisiones confirmadas

- **Uso:** personal y diario. No se requiere colaboración para la primera versión.
- **Interfaz:** aplicación gráfica de escritorio en Rust inspirada en Notion. La ventana reemplaza la terminal e integra barra lateral, páginas, edición y vista previa Markdown. Se mantiene el guardado manual. Ver [DEC-01](terminal-y-editor.md).
- **Repositorio central:** GitHub. La aplicación debe permitir trabajar sin conexión y enviar los cambios guardados al repositorio.
- **Autenticación y recuperación:** las compilaciones configuradas usan una [GitHub App con autorización en el navegador](inicio-de-sesion-github.md) y HTTPS. Se conservan GitHub CLI para las compilaciones no configuradas y las vinculaciones previas, y la compatibilidad con SSH. Tras una interrupción al aplicar cambios, solo se continúa después de verificar que es seguro y recibir confirmación; ver [DEC-03](integracion-git-y-recuperacion.md).
- **Formato de notas y enlaces:** un archivo Markdown (`.md`) por nota. Los enlaces usan Markdown estándar con rutas relativas a la carpeta de la nota de origen, por ejemplo `[Ideas](trabajo/Ideas.md)`. La identidad interna y la actualización de rutas se tratan en [DEC-02](formato-de-notas-y-enlaces.md).
- **Estructura del código:** un solo proyecto Cargo, organizado por capas en `src/` y por funcionalidad dentro de cada capa. El [árbol de referencia](arquitectura.md#21-estructura-de-carpetas-confirmada) no obliga a crear módulos vacíos.
- **Vista de grafo:** no se incluye en la primera versión. [DEC-07](vista-de-grafo.md) describe cuándo reconsiderarla.

## Navegación: alcance de la primera versión

Las cuatro funciones son obligatorias:

| Requisito | Criterio de aceptación |
| --- | --- |
| Carpetas | Se pueden recorrer carpetas y subcarpetas y abrir una nota desde la barra lateral. |
| Búsqueda por título | Se puede encontrar una nota por parte de su título sin saber en qué carpeta está. |
| Búsqueda en el contenido | Se puede buscar texto en todas las notas y abrir una coincidencia desde los resultados, incluso sin conexión. |
| Enlaces entre notas | Se puede crear y seguir un enlace desde una nota a otra. Si el destino no existe, la aplicación lo indica. |

## Guardado y sincronización

- **Carpeta local predeterminada:** al iniciar sin argumentos, Embrace crea `~/Documentos/EmbraceNotes` si hace falta y abre esa carpeta. Se puede indicar otra carpeta existente al iniciar. Abrir el editor no crea archivos de notas.
- **`Ctrl+G` es la única forma de guardar una nota.** No se guarda automáticamente al cambiar de nota ni al salir. `Ctrl+S` no guarda.
- Al presionar `Ctrl+G`, primero se guarda la nota en el equipo. Si hay conexión, se intenta subir a GitHub los cambios guardados pendientes.
- Si no hay conexión o falla el envío, el guardado local se conserva y los cambios quedan pendientes. La interfaz distingue entre guardado local pendiente de sincronización y sincronización exitosa.
- Si el guardado local falla, se informa el error sin perder el texto en edición.
- Navegar, leer, buscar, editar y guardar localmente no requieren conexión a Internet.
- Si se intenta cambiar de nota o salir con cambios sin guardar, la aplicación ofrece volver a la edición o descartarlos explícitamente.
- La configuración del repositorio se conserva entre sesiones. Se puede reintentar el envío manualmente sin volver a guardar una nota.
- **Primer inicio (`RF-10`):** la vinculación es obligatoria. «Iniciar sesión con GitHub» abre el navegador para autorizar a Embrace en la compilación configurada. Para una carpeta sin remoto `embrace`, se crea o reutiliza automáticamente el repositorio privado `EmbraceNotes` de la cuenta. La configuración Git local recuerda el usuario y el remoto, sin incluir credenciales en las notas. Se puede reabrir la carpeta sin conexión.
- Si un envío queda pendiente por falta de conexión u otro fallo transitorio comprobado, Embrace lo reintenta automáticamente en segundo plano al reconectar. No insiste ante errores de acceso, divergencia, conflictos o fallos sin causa identificada. Ningún reintento guarda el borrador; ver [DEC-05](reintento-automatico.md).
- La aplicación puede recibir cambios desde GitHub sin perder el texto que se está editando. Si hay un conflicto, conserva ambas versiones e indica qué notas están afectadas.
- La recepción desde GitHub es automática al abrir Embrace y periódicamente mientras está abierto, sin bloquear el editor. Si el cambio afecta un borrador, se conserva el texto y se pospone la aplicación; ver [DEC-04](recepcion-de-cambios.md).
- Los conflictos se pueden resolver desde la ventana comparando las versiones local y remota, eligiendo una o combinándolas. La resolución solo se guarda con `Ctrl+G`.
- Si falla la sincronización, la aplicación distingue entre falta de conexión, problemas de acceso al repositorio y conflictos. Indica cómo seguir y conserva los cambios guardados localmente.

### Decisiones reemplazadas

Se había planteado guardar automáticamente al cambiar de nota y luego usar `Ctrl+S` como atajo. La decisión final reemplaza ambas: solo se guarda con `Ctrl+G`.

## Organización de notas

- La primera versión admite cuatro formas de organización combinables: notas sueltas con búsqueda, carpetas por tema o proyecto, diario con títulos por fecha y notas índice con enlaces. El diario y los índices se crean manualmente en Markdown, sin tipos ni estructuras obligatorias; ver [DEC-06](tipos-y-organizacion-de-notas.md).
- Se pueden renombrar y mover notas sin romper los enlaces existentes ni guardar automáticamente cambios de edición pendientes.
- Se pueden crear y renombrar carpetas sin romper los enlaces a las notas que contienen.
- Las notas se eliminan directamente del disco, incluso sin conexión, tras una confirmación explícita (`RF-16`). No hay papelera ni opción de deshacer. No se purgan automáticamente los archivos de la papelera anterior ni se modifican las copias de GitHub o el historial de Git.
- Se pueden consultar versiones anteriores disponibles en el historial local y cargarlas en el editor. La versión actual solo se reemplaza con `Ctrl+G`.
- Desde una nota se pueden consultar y abrir las notas que la enlazan, incluso sin conexión.
- La búsqueda muestra la ruta de cada nota relativa a la raíz del repositorio. Al enlazar un título repetido, se elige el destino por su ruta; la aplicación no selecciona una nota automáticamente.

## Estándares de desarrollo confirmados

- Todo el código se escribe en inglés, incluidos los identificadores, nombres de módulos y pruebas, comentarios y documentación de API.
- Los pushes se hacen por funcionalidad: cada envío autorizado publica una funcionalidad completa y verificada, sin mezclar cambios ajenos.

## Propuestas por validar

- **Identidad de notas:** evaluar un identificador interno estable y cómo usarlo para actualizar los enlaces al mover notas o carpetas; ver [DEC-02](formato-de-notas-y-enlaces.md).
- **Estándares de desarrollo:** usar `rustfmt` y `clippy`, probar los flujos principales y mostrar errores que indiquen qué pasó y cómo seguir.

## Preguntas abiertas

- ¿Qué tipos de notas serán los más frecuentes en el uso real? [DEC-06](tipos-y-organizacion-de-notas.md) propone ejemplos y preguntas para validarlo.
