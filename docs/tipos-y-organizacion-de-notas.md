# DEC-06: tipos de notas y formas de organizarlas

**Estado:** se acordó admitir los cuatro patrones de organización como opciones combinables en la primera versión, con las funciones ya previstas. La frecuencia de cada tipo de nota queda por validar con el uso real. [Issue DEC-06](https://github.com/gonnnza/embrace-notes/issues/31).

## Tipos de uso probables

Los ejemplos son ficticios y representan usos cotidianos, no frecuencias observadas. Un «tipo» describe para qué sirve la nota: todos los ejemplos son archivos Markdown corrientes, sin campos ni plantillas obligatorios. Una nota puede servir para más de un propósito.

| Uso | Ejemplo | Cómo volver a encontrarla |
| --- | --- | --- |
| Captura rápida: ideas, recordatorios o preguntas | `entrada/Ideas para el huerto.md` | Buscar por título o por una frase recordada; moverla a un tema si la idea prospera. |
| Diario o bitácora: qué pasó y qué se decidió ese día | `diario/2026-12-18.md` | Navegar por fecha o buscar una palabra del día si no se recuerda cuándo fue. |
| Proyecto o seguimiento: próximos pasos y decisiones | `proyectos/huerto/Plan de siembra.md` | Abrir la carpeta del proyecto o seguir un enlace desde otra nota. Una lista de tareas puede ser texto Markdown, sin gestor de tareas. |
| Referencia: instrucciones, apuntes o recursos reutilizables | `referencias/Calendario de siembra.md` | Buscar en el contenido o abrirla desde el plan que la cita. |

## Patrones de organización

Embrace admite notas en la raíz con búsqueda, carpetas por tema o proyecto, diario con títulos por fecha y notas índice con enlaces. No hay que elegir un modo: se pueden combinar libremente en el mismo repositorio. El diario y las notas índice se crean a mano como cualquier otra nota Markdown.

| Patrón | Cuándo conviene | Qué ya cubre la primera versión |
| --- | --- | --- |
| Pocas carpetas o notas en la raíz | Si hay pocas notas o se prefiere capturar sin decidir dónde va cada una. `entrada/` es opcional; no se crea automáticamente. | Crear notas y encontrarlas por título o contenido, incluso sin conexión (`RF-01`, `RF-03`, `RF-04`, `RF-07`). |
| Carpetas por tema o proyecto | Si se suelen consultar juntas las notas de un mismo contexto. Pueden coexistir `trabajo/Ideas.md` y `personal/Ideas.md`. | Navegar y renombrar carpetas, mover notas sin romper enlaces y distinguir homónimos por su ruta (`RF-02`, `RF-14`, `RF-18`, `RF-22`). |
| Títulos con fecha | Si el día es el dato que mejor ayuda a recuperar una nota. `AAAA-MM-DD` es una convención manual, no un formato exigido. | Navegar y buscar por título; no hace falta una vista de calendario (`RF-02`, `RF-03`). |
| Enlaces y notas índice hechas a mano | Si una nota sirve a varios temas y conviene mantener una sola copia. Por ejemplo, en el plan: `[Calendario de siembra](../../referencias/Calendario%20de%20siembra.md)`. | Seguir enlaces Markdown relativos y consultar los enlaces entrantes desde la referencia, incluso sin conexión (`RF-05`, `RF-07`, `RF-20`; ver [DEC-02](formato-de-notas-y-enlaces.md)). |

Los patrones se pueden combinar. Una idea capturada en `entrada/` puede terminar en `proyectos/huerto/` y seguir enlazada desde el diario. Si se mueve desde Embrace, los enlaces existentes deben seguir funcionando y el movimiento no debe guardar la edición pendiente (`RF-14`, `RF-06`).

## Recomendación y validación

No pedir que se elija un tipo al crear una nota. En una semana de uso personal, observar qué se escribe más y cómo se recupera después: ¿se recuerda la fecha, el tema o una frase? ¿Qué notas se usan desde más de un tema? ¿Cuáles cuestan encontrar con carpetas, búsqueda y enlaces?

Si el uso muestra una dificultad repetida, evaluar por separado **plantillas o creación rápida de la nota del día** para estructuras que se repiten, o **etiquetas y filtros** si buscar y enlazar no basta para agrupar notas de varias carpetas. Son ideas para validar, no requisitos nuevos. Tampoco se necesitan una taxonomía obligatoria, carpetas predefinidas ni una vista de grafo para estos ejemplos.
