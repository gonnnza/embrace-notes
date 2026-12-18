# Arquitectura propuesta de Embrace

**Estado:** estructura de carpetas confirmada; las demás propuestas siguen sujetas a revisión antes de implementar.

**Alcance:** [requisitos funcionales](requisitos-funcionales.md) y [decisiones del proyecto](requisitos-y-decisiones.md).

## 1. Enfoque

Embrace será una aplicación interactiva de terminal en Rust. Las operaciones diarias leen y escriben en una copia local; GitHub es el repositorio central, no un requisito para abrir o editar notas. La interfaz separa tres estados: **edición sin guardar**, **guardado local con sincronización pendiente** y **sincronizado**.

```text
Interfaz de terminal: navegador, editor, búsqueda y estado
                          │
                 Casos de uso y sesión
                          │
       ┌──────────────────┼──────────────────┐
       │                  │                  │
 Reglas de notas      Archivos locales   Adaptador Git
 y enlaces            e índice local          │
                                           GitHub
```

## 2. Componentes

| Componente | Responsabilidad |
| --- | --- |
| Interfaz de terminal | Mostrar el árbol de carpetas, el editor, la búsqueda, los enlaces entrantes, la papelera, el historial y el estado de sincronización. Traducir teclas a acciones. |
| Aplicación | Coordinar los casos de uso: abrir, editar, guardar, navegar, organizar, recuperar y sincronizar. Decidir qué hacer al cambiar de nota con una edición pendiente. |
| Dominio | Representar notas, rutas, enlaces y estados de edición y sincronización. Resolver reglas como títulos duplicados y destinos inexistentes, sin depender de la terminal ni de Git. |
| Almacenamiento e índice | Leer y escribir notas en disco, gestionar carpetas y papelera y mantener un índice local de títulos, contenido y enlaces. El índice es reconstruible y no es una fuente de verdad. |
| Adaptador Git | Registrar versiones locales, consultar el historial, recibir y enviar cambios, detectar conflictos y clasificar errores de sincronización. |

### 2.1. Estructura de carpetas confirmada

La primera versión usa un solo proyecto Cargo. El primer nivel de `src/` separa las capas; dentro de cada capa se agrupa el código por funcionalidad. Este árbol es orientativo: solo se crean los módulos que un flujo necesita.

```text
src/
├── main.rs
├── ui/
│   ├── editor.rs
│   ├── browser.rs
│   ├── search.rs
│   └── sync_status.rs
├── application/
│   ├── editing.rs
│   ├── search.rs
│   ├── organization.rs
│   └── sync.rs
├── domain/
│   ├── notes.rs
│   ├── drafts.rs
│   └── links.rs
└── infrastructure/
    ├── filesystem.rs
    ├── index.rs
    └── git.rs
tests/
docs/
```

`main.rs` conecta las capas. La interfaz traduce acciones, la aplicación coordina los casos de uso, el dominio define las reglas sin depender de la terminal ni de Git, y la infraestructura implementa los accesos al sistema de archivos, el índice y Git.

La base actual de Cargo separa la interfaz (`ui/editor.rs`), la sesión de edición (`application/editing.rs`), la comparación con la última copia (`domain/drafts.rs`) y el almacenamiento Markdown local (`infrastructure/filesystem.rs`). La sesión solo actualiza la referencia del borrador si la escritura termina correctamente. Las pruebas pueden usar un adaptador en memoria.

Por ejemplo, para `RF-06` y `RF-08`, la interfaz detecta `Ctrl+G`, la aplicación coordina el guardado y la infraestructura escribe en disco. Solo después de una escritura local exitosa se solicita el envío; ni la terminal ni Git guardan el borrador por su cuenta.

La interfaz usa `ratatui`, `crossterm` y `ratatui-textarea`. El envío en segundo plano utiliza `git2` con `libgit2` incluida y SSH con agente; ver [integración y recuperación](integracion-git-y-recuperacion.md).

## 3. Modelo de datos y enlaces

- **Formato confirmado:** un archivo Markdown (`.md`) por nota. Se propone un identificador estable en sus metadatos. La ruta relativa a la raíz del repositorio distingue notas con el mismo título, tanto en la búsqueda como al elegir el destino de un enlace.
- **Enlaces confirmados:** usar Markdown estándar con rutas relativas a la carpeta de la nota de origen. El renombrado local de carpetas y el traslado o renombrado de notas recalculan los enlaces afectados en notas guardadas, sin usar identificadores internos ni tocar borradores; ver [DEC-02](formato-de-notas-y-enlaces.md).
- **Búsqueda local:** empezar con un índice en memoria, construido a partir de los archivos guardados. Actualizarlo al guardar, mover, eliminar o recibir cambios. Usar los enlaces indexados para calcular qué notas apuntan a la nota actual, sin necesitar conexión.
- **Papelera (`RF-16`):** después de confirmar, se mueve el archivo local a una entrada independiente de `.embrace-trash/` con su ruta original. La restauración recrea las carpetas necesarias sin seguir enlaces simbólicos ni sobrescribir una ruta ocupada. La papelera se excluye de la navegación y de las consultas.
- **Enlaces entrantes (`RF-20`):** al consultar una nota se recorren los Markdown locales guardados y se resuelven los enlaces desde la carpeta de cada origen. Cada nota que apunta al destino aparece una vez, por su ruta relativa. La consulta no requiere red ni un índice persistente.
- **Historial (`RF-19`):** se consultan revisiones por ruta en el Git local y las copias previas de `.embrace-history/`, directorio reservado y excluido de la navegación. Cargar una versión en el editor no modifica el archivo hasta que se presiona `Ctrl+G`.
- **Configuración y borradores:** guardar la configuración específica del equipo fuera del repositorio. El texto sin guardar vive en memoria y nunca se incluye en un envío a GitHub.

## 4. Edición y guardado

1. Al abrir una nota, la sesión retiene el contenido leído y la revisión que se está editando.
2. Los cambios de texto afectan únicamente al búfer del editor. Si se intenta cambiar de nota o salir, la interfaz ofrece volver o descartar; ninguna opción guarda.
3. **`Ctrl+G` es la única acción que guarda el texto.** El almacenamiento verifica que el archivo no haya cambiado desde que se abrió, escribe la nueva versión y actualiza el índice. Se propone usar un archivo temporal en el mismo directorio y reemplazar el original solo cuando la escritura haya terminado correctamente.
4. Si falla la escritura o se detecta un cambio concurrente, se conserva el búfer y se informa el problema. Si la escritura local tiene éxito, la interfaz no espera a la red para confirmarlo.
5. Solo después del guardado local se solicita la sincronización. Si Git no puede registrar o enviar ese cambio, el archivo queda localmente y el trabajo pendiente se vuelve a identificar al reabrir la aplicación a partir de los cambios de trabajo y del estado de las versiones locales en Git.

La interfaz no permite que acciones como renombrar, mover, recibir cambios o reintentar un envío guarden el texto que aún está en edición.

## 5. Sincronización y conflictos

- **Una operación Git por vez, fuera del ciclo de interfaz.** Un trabajo en segundo plano coordina Git y comunica resultados a la interfaz sin bloquear el editor.
- **Envío:** después de `Ctrl+G`, se registran los cambios guardados de la aplicación y se intenta enviarlos. Ante fallos transitorios se reintenta automáticamente al reconectar, según [DEC-05](reintento-automatico.md). Ni el reintento automático ni el manual incluyen el búfer del editor. Un fallo de red o acceso no deshace el guardado local.
- **Recepción:** se consultan cambios automáticamente en segundo plano al abrir Embrace y durante la sesión ([DEC-04](recepcion-de-cambios.md)). Descargar y comparar versiones no implica reemplazar de inmediato la copia visible. Si un cambio remoto afecta una nota con edición local sin guardar, se conserva el búfer y se pospone la aplicación de ese cambio hasta resolver la situación.
- **Conflictos:** conservar las versiones local y remota para poder compararlas. La interfaz permite elegir una o combinar ambas; la resolución se guarda únicamente con `Ctrl+G`. No se usa envío forzado para resolver divergencias.
- **Diagnóstico:** distinguir falta de conexión, problemas de acceso y conflictos cuando la causa pueda identificarse. Si Git no da información suficiente, mostrar un error de sincronización sin atribuirle una causa no comprobada. En todos los casos, indicar el próximo paso y conservar los cambios locales.

## 6. Verificación

| Nivel | Casos prioritarios |
| --- | --- |
| Pruebas unitarias | Cambiar de nota con texto sin guardar; distinguir títulos duplicados por ruta; conservar enlaces al mover notas; no guardar una restauración ni una resolución sin `Ctrl+G`. |
| Pruebas de integración | Trabajar sin conexión; reabrir la aplicación con cambios pendientes; enviar y recibir usando un repositorio Git local de prueba; proteger un búfer al recibir cambios remotos; resolver un conflicto sin perder ninguna versión. |
| Pruebas de interfaz | Verificar el atajo `Ctrl+G`, que `Ctrl+S` no guarde y que la interfaz diferencie guardado local, envío pendiente y fallo de sincronización. |

## 7. Decisiones técnicas abiertas

- Frecuencia de consulta para la recepción automática ([DEC-04](recepcion-de-cambios.md)) y tiempos de espera del reintento automático de envíos ([DEC-05](reintento-automatico.md)).
- Identidad estable de las notas al mover archivos fuera de Embrace: [DEC-02](formato-de-notas-y-enlaces.md).
- Estrategia Git exacta para preparar, aplicar y recuperar una integración interrumpida: [propuesta de DEC-03](integracion-git-y-recuperacion.md).
- Bibliotecas de terminal, requisitos del editor y plataformas soportadas: [evaluación y recomendación de DEC-01](terminal-y-editor.md).
