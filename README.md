# Embrace Notes

Embrace Notes es un editor de notas Markdown para la terminal, escrito en Rust. Trabajás directamente sobre archivos `.md` de una carpeta local, sin conexión y sin necesidad de configurar una cuenta de GitHub.

**Solo `Ctrl+G` guarda el texto del editor.** Podés escribir, pegar texto y deshacer cambios sin modificar el archivo original hasta que decidas guardar.

## Primeros pasos

La plataforma inicial es **Linux x86_64**. Para compilar necesitás [Rust estable y Cargo](https://www.rust-lang.org/tools/install), un compilador de C y `make`. La primera compilación puede necesitar conexión para descargar dependencias.

Desde la raíz del proyecto, iniciá el editor:

```bash
cargo run --locked
```

Sin argumentos, Embrace abre `~/Documentos/EmbraceNotes` y crea la carpeta si no existe. Para trabajar en otra carpeta existente, usá `cargo run --locked -- /ruta/a/tus/notas`.

### Primera vinculación con GitHub

La primera vez que abras una carpeta sin configurar, Embrace te pedirá vincular tu cuenta y el repositorio de notas. Pulsá `Esc` para trabajar solo en local. Si omitís la vinculación, el asistente vuelve a aparecer en el próximo inicio.

1. Cargá en el agente SSH una clave autorizada en GitHub. La identidad de `github.com` debe estar verificada en `~/.ssh/known_hosts`.
2. Pulsá `Enter` para identificar tu cuenta por SSH. Comprobá el usuario que muestra el asistente.
3. Escribí el nombre de un repositorio de GitHub existente, por ejemplo `mis-notas`, o `propietario/repositorio`. Pulsá `Enter` para verificar el acceso y vincularlo. Para una carpeta nueva usá un repositorio vacío, sin README inicial.

Embrace guarda el nombre de usuario y el remoto `embrace` en la configuración Git local de esa carpeta. Al volver a abrirla muestra la vinculación sin pedir acceso a la red. No solicita contraseñas ni tokens. Vincular no envía las notas existentes.

## Editor local

Para crear tu primera nota, pulsá `n`, escribí `Ideas` y confirmá con `Enter`. Escribí unas líneas y pulsá `Ctrl+G`. Con la configuración predeterminada, el archivo queda en `~/Documentos/EmbraceNotes/Ideas.md`. Volvé a la lista con `Esc` y pulsá `Enter` para abrirlo de nuevo.

| Pantalla | Tecla | Acción |
| --- | --- | --- |
| Lista | `n` | Empezar una nota nueva |
| Lista | `Supr` | Pedir confirmación para enviar la nota seleccionada a la papelera |
| Lista | `F8` | Abrir la papelera y restaurar con `Enter` |
| Lista | `c` | Crear una carpeta en la carpeta actual |
| Lista | `r` | Renombrar una nota o carpeta |
| Lista | `m` | Mover la nota a una ruta relativa a la raíz |
| Lista | `↑` / `↓` y `Enter` | Elegir y abrir una nota |
| Lista | `Enter` o `→` sobre una carpeta | Entrar en la carpeta |
| Lista | `←` o `Retroceso` | Subir un nivel sin salir de la carpeta raíz |
| Lista | `/` | Buscar por título |
| Lista | `Ctrl+F` | Buscar texto en las notas guardadas |
| Lista | `Esc` | Salir de Embrace |
| Nombre de nota o carpeta | `Enter` / `Esc` | Confirmar el nombre o cancelar |
| Editor | `Ctrl+G` | Guardar la nota en disco |
| Editor | `Ctrl+L` | Buscar una nota para insertar un enlace |
| Editor | `Ctrl+O` | Seguir el enlace bajo el cursor |
| Editor | `F7` | Consultar y abrir las notas que enlazan a la nota actual |
| Editor | `F9` | Consultar el historial y cargar una versión anterior |
| Editor | `Ctrl+S` | Mostrar un recordatorio del atajo de guardado |
| Editor | `Esc` | Volver a la lista o mostrar el aviso de cambios sin guardar |
| Lista o editor | `F5` | Reintentar el envío de cambios guardados pendientes, sin guardar el borrador |
| Lista o editor | `F4` | Consultar el remoto ahora |
| Lista o editor | `F6` | Resolver conflictos desde la lista o ver las rutas afectadas desde el editor |
| Aviso de cambios | `Esc` / `d` | Seguir editando o descartar y continuar (volver a la lista o abrir la nota enlazada). Ninguna opción guarda. |

La lista muestra las carpetas primero, con `/` al final del nombre. La cabecera indica la ruta desde la carpeta raíz. Para abrir `trabajo/reuniones/Ideas.md`, entrá en `trabajo/`, después en `reuniones/` y elegí `Ideas.md`. Al volver desde el editor seguís en la misma carpeta.

Para mover una nota, seleccionala, pulsá `m` y escribí el destino completo, por ejemplo `trabajo/Ideas.md`. La carpeta debe existir y la ruta no puede estar ocupada. Al mover o renombrar, Embrace actualiza los enlaces Markdown relativos hacia y desde las notas afectadas. Son operaciones locales que no guardan borradores ni se envían automáticamente a GitHub.

Las notas nuevas se crean en la carpeta actual al guardar por primera vez. La extensión `.md` se agrega si falta. Si el nombre ya está ocupado, Embrace te pide que elijas otro. Si falla la escritura o detecta que el archivo cambió en disco desde que lo abriste, muestra un error y conserva el borrador en el editor.

### Historial

En una nota sin cambios pendientes, pulsá `F9`. Elegí una versión y pulsá `Enter` para cargarla en el editor. Podés leerla y modificarla sin reemplazar el archivo. Solo `Ctrl+G` confirma la restauración. Para cancelarla, pulsá `Esc` y descartá el borrador.

El historial se consulta por ruta. Incluye las versiones de Git disponibles localmente y copias anteriores del archivo que Embrace conserva en `.embrace-history/` al guardar, incluso sin Git.

## Búsqueda local

Desde la lista, pulsá `/` para buscar por parte del título (nombre sin `.md`) o `Ctrl+F` para buscar en el contenido. Escribí el texto y pulsá `Enter`. La búsqueda ignora mayúsculas y minúsculas y recorre toda la carpeta raíz, incluso si estás en una subcarpeta.

Elegí una coincidencia con `↑` o `↓` y pulsá `Enter` para abrirla. Los resultados muestran la ruta relativa y, para contenido, la línea y un fragmento. Con `Esc` volvés a los resultados y con otro `Esc` regresás a la carpeta original.

## Enlaces entre notas

En el editor, pulsá `Ctrl+L`, escribí parte del título y pulsá `Enter` para buscar. Elegí el destino por su ruta con `↑` o `↓` y confirmá con `Enter`. `Esc` cancela la selección. El enlace se inserta en el borrador y solo se guarda con `Ctrl+G`.

Por ejemplo, desde `diario/Hoy.md` el enlace a `trabajo/Ideas.md` queda como `[Ideas](../trabajo/Ideas.md)`. Para abrirlo, colocá el cursor sobre el enlace y pulsá `Ctrl+O`. Si hay cambios pendientes, podés volver a la edición o descartarlos. Si falta el destino, Embrace avisa y conserva la nota abierta.

### Enlaces entrantes

Pulsá `F7` en una nota para ver qué otras notas guardadas la enlazan. La lista muestra cada ruta relativa una sola vez. Elegí con las flechas y pulsá `Enter` para abrir la nota de origen, o `Esc` para seguir editando. Si tenés cambios sin guardar, podés volver al borrador o descartarlo explícitamente.

## Papelera local

Desde la lista, seleccioná una nota y pulsá `Supr`. Confirmá con `s` o cancelá con `Esc`. La papelera no aparece en la navegación, la búsqueda ni los enlaces entrantes.

Para recuperar una nota sin conexión, pulsá `F8` desde la lista, elegí la ruta original y confirmá con `Enter`. Si esa ruta está ocupada, la otra nota queda intacta y la eliminada sigue en la papelera. La papelera se conserva en `.embrace-trash/` dentro de la carpeta de notas. Eliminar y restaurar son operaciones locales; no eliminan una copia que ya esté en GitHub.

## Trabajo sin conexión

Una vez compilado, ejecutá `./target/debug/embrace-notes` desde la raíz del proyecto. No necesitás iniciar sesión ni activar un modo especial. Podés navegar, crear, abrir, editar, buscar y guardar notas aunque el remoto no esté disponible. Al volver a abrir Embrace, las notas guardadas con `Ctrl+G` siguen en la carpeta local.

## Estado del proyecto

El editor permite recorrer carpetas y subcarpetas y crear, buscar, enlazar y modificar notas Markdown en UTF-8. El navegador y la búsqueda omiten `.git` y los enlaces simbólicos.

## Envío a GitHub

Con un repositorio de notas configurado, `Ctrl+G` guarda primero en disco y después intenta enviar los cambios pendientes en segundo plano. El editor sigue disponible mientras se realiza el envío. La carpeta de notas debe ser la raíz de un repositorio Git con un remoto llamado **`embrace`**. Un remoto `origin` por sí solo no activa el envío.

El [asistente inicial](#primera-vinculación-con-github) prepara la carpeta con `git2`. Si el repositorio ya tiene contenido en `main`, abrí una copia local actualizada de esa rama. Por ejemplo, podés clonarlo antes con `git clone --branch main git@github.com:USUARIO/REPOSITORIO.git /ruta/nueva` y abrir esa carpeta con Embrace para vincularla. El asistente no fusiona historiales ni reemplaza archivos.

| Estado de los guardados | Significado |
| --- | --- |
| Solo local | No hay un remoto `embrace` configurado o no se pudo registrar el envío. |
| Guardado local · enviando | El archivo está en disco y se intenta enviar la versión guardada. |
| Envío pendiente | La entrega no se confirmó. Los cambios se conservan al cerrar. Pulsá `F5` para reintentar sin volver a guardar. |
| Envío rechazado | El remoto rechazó el envío. Una divergencia no implica necesariamente un conflicto de contenido. |
| Fallo de conexión | Revisá la red. Embrace reintenta con esperas crecientes, de 15 segundos a 5 minutos. |
| Acceso SSH | Revisá la clave cargada en el agente, el servidor y los permisos del repositorio antes de reintentar. |
| Conflicto | El envío está en pausa. Las dos versiones se conservan incluso después de cerrar. |
| Cambios guardados sincronizados | El envío de los cambios guardados fue confirmado. Un borrador posterior sigue sin guardar. |

Solo se registran las notas guardadas desde Embrace con el remoto configurado. El envío usa una referencia local independiente y apunta a `main` sin forzar ni incluir el área de preparación de Git. Si el fallo no permite distinguir la causa, se muestra el estado pendiente sin asumir que sea de red.

### Recepción y conflictos

Embrace consulta `main` al iniciar y cada minuto mientras usás la lista o el editor. `F4` adelanta la consulta. Si un cambio remoto afecta tu borrador, la aplicación avisa y pospone la integración sin guardarlo. Ante cambios externos en disco, revisá los archivos antes de repetir la recepción. Si se interrumpe una integración, `F4` desde la lista permite confirmar la recuperación; se detiene si encuentra cambios inesperados.

Para resolver un conflicto, pulsá `F6` **desde la lista**. Compará las versiones con `↑` y `↓`. Elegí `l` para la local, `r` para la remota o `b` para combinar y editar ambas. Si hay varias notas, `F2` pasa a la siguiente sin escribir en disco. En la última, `Ctrl+G` guarda el conjunto de resoluciones e intenta enviarlo. `Esc` vuelve a la comparación y otro `Esc` cancela el proceso.

## Desarrollo

El proyecto usa [Ratatui](https://ratatui.rs/) para la interfaz, [Crossterm](https://docs.rs/crossterm/) para los eventos de terminal y [ratatui-textarea](https://docs.rs/ratatui-textarea/) para la edición. La integración Git usa [git2](https://docs.rs/git2/) con `libgit2` incluida.

El código se organiza por capas y, dentro de cada una, por funcionalidad:

| Directorio | Responsabilidad |
| --- | --- |
| [`src/ui/`](src/ui/) | Lista de notas, editor, atajos y avisos |
| [`src/application/`](src/application/) | Sesión de edición, guardado y confirmación de salida |
| [`src/domain/`](src/domain/) | Reglas de las notas y los borradores |
| [`src/infrastructure/`](src/infrastructure/) | Archivos locales e integración Git |
| [`tests/`](tests/) | Pruebas de sesión y de integración con repositorios locales temporales |

Para verificar el proyecto:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Para comprobar RF-07 en Linux con la red aislada, después de descargar las dependencias y en un sistema que permita `unshare`:

```bash
unshare --user --map-root-user --net cargo test --locked --offline --test offline
```

La prueba usa notas ficticias y un remoto Git temporal inaccesible. Verifica que los cambios guardados sobrevivan al cierre y que se pueda buscar y editar la nota al volver a abrirla.

## Documentación

- [Requisitos funcionales y criterios de aceptación](docs/requisitos-funcionales.md)
- [Decisiones confirmadas y preguntas abiertas](docs/requisitos-y-decisiones.md)
- [Arquitectura](docs/arquitectura.md)
- [Terminal y editor](docs/terminal-y-editor.md)
- [Formato de notas y enlaces](docs/formato-de-notas-y-enlaces.md)
- [Integración Git y recuperación ante interrupciones](docs/integracion-git-y-recuperacion.md)
- [Recepción de cambios](docs/recepcion-de-cambios.md) y [reintentos de envío](docs/reintento-automatico.md)
- [Tareas en GitHub](https://github.com/gonnnza/embrace-notes/issues)

## Licencia

Embrace Notes se distribuye bajo la [Licencia Pública General de GNU, versión 3 únicamente](LICENSE) (`GPL-3.0-only`).
