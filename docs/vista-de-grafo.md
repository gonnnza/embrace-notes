# DEC-07: ¿Hace falta una vista de grafo?

**Estado:** decisión confirmada.

**Decisión:** la primera versión no incluye una vista de grafo. Se priorizan la navegación por carpetas, la búsqueda y los enlaces entre notas. La inspiración en Obsidian no implica reproducir su vista de grafo.

## Qué resuelve cada opción

| Opción | Utilidad | Coste o límite |
| --- | --- | --- |
| Búsqueda, enlaces salientes y lista de enlaces entrantes | Encontrar una nota, seguir un enlace y ver quién referencia la nota abierta. Las rutas distinguen notas con el mismo título. | Para explorar relaciones indirectas hay que recorrer las notas una por una. |
| Vista local centrada en una nota | Explorar relaciones a más de un salto sin perder de vista la nota de partida. | Requiere decidir cómo mostrar la dirección de los enlaces y seleccionar destinos con el teclado. Para un solo salto, una lista suele bastar. |
| Grafo global | Explorar grupos de notas o detectar notas aisladas en todo el repositorio. | Una terminal pequeña o un conjunto denso de enlaces complican la lectura de etiquetas y la navegación. No hay una tarea de uso diario confirmada que justifique ese coste. |

## Impacto sobre el alcance

No se añade ni modifica ningún [requisito funcional](requisitos-funcionales.md). La navegación y la búsqueda (`RF-02`–`RF-04`), el seguimiento de enlaces y el aviso de destino inexistente (`RF-05`), y la consulta de enlaces entrantes sin conexión (`RF-20`) siguen siendo obligatorios. `RF-22` mantiene la distinción de homónimos por ruta.

## Cuándo reconsiderarla

Reabrir la decisión si en el uso diario aparece una tarea recurrente y concreta que la búsqueda y los enlaces directos no resuelvan bien, por ejemplo, encontrar notas relacionadas a dos saltos durante una revisión. Comparar primero una lista navegable por niveles con una vista local, usando la misma tarea y el mismo conjunto de notas. Medir si la vista reduce el tiempo o los pasos sin aumentar los errores de selección. Considerar un grafo global solo si la tarea requiere una visión de todo el repositorio.

Si se valida alguna vista, debería consultar el [índice local propuesto](arquitectura.md#3-modelo-de-datos-y-enlaces), funcionar sin conexión, distinguir homónimos por ruta y no guardar borradores al abrir otra nota. Esta evaluación no pide implementar un grafo ni preparar infraestructura adicional.
