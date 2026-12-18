# DEC-02: formato de notas e identidad de enlaces

**Estado:** formato `.md` y enlaces Markdown estándar con rutas relativas confirmados. La representación del ID y la estrategia para actualizar enlaces siguen en evaluación. [Issue DEC-02](https://github.com/gonnnza/embrace-notes/issues/2).

## Formato y enlaces de la primera versión

- **Archivo:** una nota por archivo Markdown (`.md`) en UTF-8, sin formato propietario. Se propone usar el nombre del archivo sin extensión como título. La ruta relativa a la raíz del repositorio distingue notas con el mismo título.
- **Enlace:** usar enlaces Markdown estándar con rutas relativas, `[etiqueta](ruta/a/nota.md)`. La ruta se calcula desde la carpeta de la nota de origen.
- **Identidad propuesta:** asignar un UUID v4 en el campo `id` de los metadatos YAML al guardar una nota por primera vez. El UUID no aparece en el enlace ni cambia al mover o renombrar la nota. Embrace puede usarlo internamente para reconocer la misma nota durante un movimiento.

Ejemplo de nota en `trabajo/Ideas.md`:

```markdown
---
id: 9f1429ac-a9db-4a1a-8169-fdc17757503f
---

Ideas para el próximo proyecto.
```

En `Inicio.md`: `[Ideas del trabajo](trabajo/Ideas.md)`.

## Casos que debe cubrir el diseño

| Caso | Comportamiento propuesto |
| --- | --- |
| Existen `trabajo/Ideas.md` y `personal/Ideas.md` | Al crear un enlace, Embrace muestra ambas rutas relativas para que la persona elija. Cada archivo tiene un ID distinto. No hay selección automática (`RF-22`). |
| `trabajo/Ideas.md` pasa a `proyectos/Borrador.md` | Embrace actualizaría el destino del enlace en `Inicio.md` a `proyectos/Borrador.md`; la etiqueta y el ID no cambian. La misma regla aplica al renombrar una carpeta. Si se mueve la nota de origen, también hay que recalcular sus enlaces salientes. La operación no guarda el texto que sigue en edición (`RF-14`, `RF-18`). |
| El destino no está disponible | Se indica que el destino no está disponible. No se busca un sustituto por título ni se crea otra nota automáticamente (`RF-05`). |
| Dos archivos declaran el mismo ID | Se informa la ambigüedad y no se abre ninguno por ese enlace hasta resolverla. No se reasignan IDs automáticamente. |
| Se consultan enlaces entrantes | La consulta local resuelve los enlaces Markdown guardados desde la carpeta de cada nota de origen y compara la ruta resultante con la de la nota abierta. No depende de IDs ni confunde títulos iguales (`RF-20`). |

GitHub y Obsidian pueden usar enlaces Markdown relativos. Notion importa y exporta Markdown, pero no usa archivos `.md` como almacenamiento nativo; no se garantiza que un ciclo de importación y exportación conserve todos los enlaces y metadatos. La importación de archivos externos sin ID queda pendiente de definir; escanear el repositorio no debe reescribir archivos automáticamente.

## Alternativas

- **`[[Ideas]]`:** familiar en Obsidian, pero no es un enlace Markdown estándar y el título solo es ambiguo.
- **`[Ideas](embrace:note/UUID)`:** conserva el destino sin reescribir notas, pero GitHub y otros visores no tienen por qué abrir un enlace con el esquema `embrace:`.

### Traslado de notas y renombrado local (`RF-14`, `RF-18`)

- El navegador opera sobre carpetas hijas de la carpeta visible. El renombrado recalcula las rutas relativas de enlaces Markdown tanto hacia las notas de la carpeta como desde ellas, sin asignar IDs ni cambiar los enlaces que ya resuelven al destino correcto.
- La operación trabaja sobre archivos guardados y solo está disponible en el navegador; no lee ni guarda borradores. Tampoco encola cambios en GitHub: el envío de renombres, que necesita registrar tanto altas como bajas, queda fuera de este flujo local.
- Se preparan las reescrituras y sus copias de respaldo antes de cambiar los archivos. Si falla una escritura o el renombrado, se restauran las reescrituras ya aplicadas. Si la restauración falla, se informa dónde quedó cada copia que no se pudo restaurar. No hay recuperación automática tras terminar el proceso de forma abrupta.

Con `r` se cambia el nombre de la nota y con `m` se indica una ruta relativa a la raíz en una carpeta existente. La operación recalcula también los enlaces salientes y las autorreferencias. No se garantiza la actualización de enlaces cuando el movimiento se realiza fuera de Embrace.
