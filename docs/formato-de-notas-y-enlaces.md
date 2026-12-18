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
| Se consulta un enlace entrante | El índice local resuelve las rutas relativas de los enlaces guardados y agrupa las referencias por el ID de su destino (`RF-20`). |

GitHub y Obsidian pueden usar enlaces Markdown relativos. Notion importa y exporta Markdown, pero no usa archivos `.md` como almacenamiento nativo; no se garantiza que un ciclo de importación y exportación conserve todos los enlaces y metadatos. La importación de archivos externos sin ID queda pendiente de definir; escanear el repositorio no debe reescribir archivos automáticamente.

## Alternativas

- **`[[Ideas]]`:** familiar en Obsidian, pero no es un enlace Markdown estándar y el título solo es ambiguo.
- **`[Ideas](embrace:note/UUID)`:** conserva el destino sin reescribir notas, pero GitHub y otros visores no tienen por qué abrir un enlace con el esquema `embrace:`.

Antes de implementar los movimientos, hay que definir cómo actualizar las referencias como parte de la operación, qué hacer si una nota afectada tiene un borrador y cómo recuperarse si una actualización falla. No se debe guardar, descartar ni sobrescribir un borrador como efecto secundario. El requisito cubre movimientos y renombres desde Embrace; los hechos fuera de la aplicación no tienen la misma garantía.
