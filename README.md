<div align="center">

<h1>Embrace Notes</h1>

<p><strong>Notas Markdown locales, con historial y sincronización con GitHub.</strong></p>

<p>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-2024-000000?logo=rust&logoColor=white&style=flat-square" alt="Rust 2024" /></a>
  <a href="#primeros-pasos"><img src="https://img.shields.io/badge/Linux-x86__64-2b2b2b?logo=linux&logoColor=white&style=flat-square" alt="Linux x86_64" /></a>
  <a href="#primeros-pasos"><img src="https://img.shields.io/badge/Windows-x86__64-0078D4?logo=windows&logoColor=white&style=flat-square" alt="Windows x86_64" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-GPL--3.0--only-2ea44f?style=flat-square" alt="Licencia GPL-3.0-only" /></a>
  <a href="#estado-del-proyecto"><img src="https://img.shields.io/badge/estado-en%20desarrollo-1f6feb?style=flat-square" alt="Estado: en desarrollo" /></a>
</p>

<p>
  <a href="#primeros-pasos">Primeros pasos</a> ·
  <a href="#editor-local">Editor local</a> ·
  <a href="#búsqueda-local">Búsqueda</a> ·
  <a href="#envío-a-github">Envío a GitHub</a> ·
  <a href="#desarrollo">Desarrollo</a> ·
  <a href="#documentación">Documentación</a>
</p>

</div>

![Embrace Notes con una nota abierta en el editor y la barra lateral de páginas](assets/readme/screenshot.png)

Embrace Notes es un editor gráfico de notas Markdown para escritorio, escrito en Rust. Vinculá tu carpeta con GitHub al empezar y después trabajá sobre archivos `.md` locales, incluso sin conexión.

**Solo `Ctrl+G` guarda el texto del editor.** Podés escribir, pegar texto y deshacer cambios sin modificar el archivo original hasta que decidas guardar.

---

## Primeros pasos

La plataforma inicial es **Linux x86_64 con X11 o Wayland y OpenGL**. También podés usar Embrace en **Windows x86_64** (hay binario disponible en [Releases](https://github.com/gonnnza/embrace-notes/releases)).

### Linux

Para compilar necesitás [Rust estable y Cargo](https://www.rust-lang.org/tools/install), un compilador de C, `make` y CMake. La primera compilación puede necesitar conexión para descargar dependencias.

Desde la raíz del proyecto, iniciá el editor:

```bash
cargo run --locked
```

Sin argumentos, Embrace abre `~/Documentos/EmbraceNotes` y crea la carpeta si no existe. Para trabajar en otra carpeta existente, usá `cargo run --locked -- /ruta/a/tus/notas`.

### Windows

Descargá el `.zip` de la [última release](https://github.com/gonnnza/embrace-notes/releases/latest), extraelo y ejecutá `embrace-notes.exe`.

También podés compilarlo desde el código fuente con Rust instalado:

```powershell
cargo run --locked
```

### Primera vinculación con GitHub

La primera vinculación de cada carpeta requiere internet.

1. Pulsá **Iniciar sesión con GitHub** y autorizá Embrace en el navegador. En una compilación configurada con la [GitHub App de Embrace](docs/inicio-de-sesion-github.md), no se requiere `gh` ni copiar códigos.
2. Embrace crea automáticamente el repositorio privado `EmbraceNotes` en tu cuenta o reutiliza el existente si es privado, compatible y tenés acceso de escritura. Cuando termina la verificación se abre el editor.

Si GitHub todavía no permite que la app acceda a tu cuenta o al repositorio existente, usá **Instalar o revisar el acceso de Embrace en GitHub** y volvé a intentar. Si compilás sin configurar la GitHub App, se conserva la alternativa con [GitHub CLI](https://cli.github.com/) (`gh`), que puede pedir un código temporal.

Embrace guarda el nombre de usuario y el remoto `embrace` en la configuración Git local de esa carpeta. Al volver a abrirla muestra la vinculación sin pedir acceso a la red. No solicita contraseñas ni tokens. Vincular no envía las notas existentes.

## Editor local

Elegí **Nueva nota**, escribí `Ideas` y confirmá con `Enter`. Escribí unas líneas y pulsá `Ctrl+G`. Con la configuración predeterminada, el archivo queda en `~/Documentos/EmbraceNotes/Ideas.md`. Volvé a Inicio con `Esc` y hacé clic en la nota para abrirla de nuevo.

La barra de formato inserta títulos, negrita, cursiva, listas, tareas, citas, código y enlaces Markdown. Si escribís `# Título` o `## Subtítulo`, al mover el cursor a otra línea se ve como encabezado, sin guardar. **Vista previa** muestra el borrador completo con formato. Usá **Editar** para volver al editor.

![Vista previa de una nota con tabla, lista numerada y cita](assets/readme/preview.png)

| Pantalla | Tecla | Acción |
| --- | --- | --- |
| Inicio o editor | `Ctrl+N` | Empezar una nota nueva |
| Inicio o editor | `Ctrl+K` | Buscar por título |
| Inicio o editor | `Ctrl+F` | Buscar texto en las notas guardadas |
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
| Lista o editor | `F6` | Resolver conflictos sin borradores pendientes |
| Aviso de cambios | `Esc` | Seguir editando. Para descartar, usá el botón de confirmación. |

La barra lateral muestra primero las carpetas. Para abrir `trabajo/reuniones/Ideas.md`, entrá en `trabajo`, después en `reuniones` y elegí `Ideas`. La flecha junto a la ruta sube un nivel. El botón de carpeta con `+` crea una subcarpeta.

Para mover una nota, abrí su menú `…`, elegí **Mover o renombrar** y escribí el destino completo, por ejemplo `trabajo/Ideas.md`. La carpeta debe existir y la ruta no puede estar ocupada. Al mover o renombrar, Embrace actualiza los enlaces Markdown relativos hacia y desde las notas afectadas. Son operaciones locales que no guardan borradores ni se envían automáticamente a GitHub.

Las notas nuevas se crean en la carpeta actual al guardar por primera vez. La extensión `.md` se agrega si falta. Si el nombre ya está ocupado, Embrace te pide que elijas otro. Si falla la escritura o detecta que el archivo cambió en disco desde que lo abriste, muestra un error y conserva el borrador en el editor.

### Historial

En una nota sin cambios pendientes, pulsá `F9`. Elegí una versión y pulsá **Cargar en el editor sin guardar**. Podés leerla y modificarla sin reemplazar el archivo. Solo `Ctrl+G` confirma la restauración. Para cancelarla, pulsá `Esc` y descartá el borrador.

El historial se consulta por ruta. Incluye las versiones de Git disponibles localmente y copias anteriores del archivo que Embrace conserva en `.embrace-history/` al guardar, incluso sin Git.

## Búsqueda local

Pulsá `Ctrl+K` para buscar por parte del título (nombre sin `.md`) o `Ctrl+F` para buscar en el contenido. La búsqueda ignora mayúsculas y minúsculas y recorre toda la carpeta raíz, incluso si estás en una subcarpeta.

Hacé clic en una coincidencia para abrirla. Los resultados muestran la ruta relativa y, para contenido, la línea y un fragmento.

![Búsqueda en el contenido de las notas guardadas con resultados y fragmentos](assets/readme/search.png)

## Enlaces entre notas

En el editor, pulsá `Ctrl+L`, escribí parte del título y hacé clic en la ruta de destino. `Esc` cancela la selección. El enlace se inserta en el borrador y solo se guarda con `Ctrl+G`.

Por ejemplo, desde `diario/Hoy.md` el enlace a `trabajo/Ideas.md` queda como `[Ideas](../trabajo/Ideas.md)`. Para abrirlo, colocá el cursor sobre el enlace y pulsá `Ctrl+O`. Si hay cambios pendientes, podés volver a la edición o descartarlos. Si falta el destino, Embrace avisa y conserva la nota abierta.

### Enlaces entrantes

Pulsá `F7` en una nota para ver qué otras notas guardadas la enlazan. La lista muestra cada ruta relativa una sola vez. Hacé clic para abrir la nota de origen, o pulsá `Esc` para seguir editando. Si tenés cambios sin guardar, podés volver al borrador o descartarlo explícitamente.

## Eliminar una nota

Desde el menú `…` de una nota, elegí **Eliminar nota…**. Revisá la ruta y pulsá **Eliminar definitivamente** o cancelá con `Esc`. Si la nota está abierta con cambios sin guardar, guardalos o descartalos antes de eliminarla.

La eliminación borra el archivo local sin papelera ni opción de deshacer. No borra copias que ya estén en GitHub ni reescribe el historial. Si existe una carpeta `.embrace-trash/` de una versión anterior, Embrace deja su contenido intacto.

## Trabajo sin conexión

Una vez compilado, ejecutá `./target/debug/embrace-notes` desde la raíz del proyecto. No necesitás iniciar sesión ni activar un modo especial. Podés navegar, crear, abrir, editar, buscar y guardar notas aunque el remoto no esté disponible. Al volver a abrir Embrace, las notas guardadas con `Ctrl+G` siguen en la carpeta local.

## Envío a GitHub

Con un repositorio de notas configurado, `Ctrl+G` guarda primero en disco y después intenta enviar los cambios pendientes en segundo plano. El editor sigue disponible mientras se realiza el envío. La carpeta de notas debe ser la raíz de un repositorio Git con un remoto llamado **`embrace`**. Un remoto `origin` por sí solo no activa el envío.

El [asistente inicial](#primera-vinculación-con-github) prepara la carpeta con `git2`. Si el repositorio ya tiene contenido en `main`, usá una carpeta vacía para recibir las notas o una copia local actualizada de esa rama. El asistente no fusiona historiales ni reemplaza archivos.

![Diálogo de GitHub con el estado de sincronización y los atajos F4 y F5](assets/readme/github.png)

| Estado de los guardados | Significado |
| --- | --- |
| Solo local | No hay un remoto `embrace` configurado o no se pudo registrar el envío. |
| Guardado local · enviando | El archivo está en disco y se intenta enviar la versión guardada. |
| Envío pendiente | La entrega no se confirmó. Los cambios se conservan al cerrar. Pulsá `F5` para reintentar sin volver a guardar. |
| Envío rechazado | El remoto rechazó el envío. Una divergencia no implica necesariamente un conflicto de contenido. |
| Fallo de conexión | Revisá la red. Embrace reintenta con esperas crecientes, de 15 segundos a 5 minutos. |
| Acceso a GitHub | Revisá la sesión con `gh auth status` y los permisos del repositorio. Para remotos SSH anteriores, revisá la clave del agente. |
| Conflicto | El envío está en pausa. Las dos versiones se conservan incluso después de cerrar. |
| Cambios guardados sincronizados | El envío de los cambios guardados fue confirmado. Un borrador posterior sigue sin guardar. |

Solo se registran las notas guardadas desde Embrace con el remoto configurado. El envío usa una referencia local independiente y apunta a `main` sin forzar ni incluir el área de preparación de Git. Si el fallo no permite distinguir la causa, se muestra el estado pendiente sin asumir que sea de red.

### Recepción y conflictos

Embrace consulta `main` al iniciar y cada minuto mientras usás la lista o el editor. `F4` adelanta la consulta. Si un cambio remoto afecta tu borrador, la aplicación avisa y pospone la integración sin guardarlo. Ante cambios externos en disco, revisá los archivos antes de repetir la recepción. Si se interrumpe una integración, `F4` desde la lista permite confirmar la recuperación; se detiene si encuentra cambios inesperados.

Para resolver un conflicto, pulsá `F6`. Compará las versiones lado a lado. Elegí **Local**, **Remota** o **Combinar y editar**. Si hay varias notas, pasá a la siguiente sin escribir en disco. En la última, `Ctrl+G` guarda el conjunto de resoluciones e intenta enviarlo. `Esc` cancela el proceso.

## Estado del proyecto

El editor permite recorrer carpetas y subcarpetas y crear, buscar, enlazar y modificar notas Markdown en UTF-8. El navegador y la búsqueda omiten `.git` y los enlaces simbólicos.

## Desarrollo

El proyecto usa [eframe](https://docs.rs/eframe/) y [egui](https://docs.rs/egui/) para la interfaz nativa, `egui-phosphor` para iconos y `egui_commonmark` para la vista previa. La integración Git usa [git2](https://docs.rs/git2/) con `libgit2` incluida.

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
- [Requisitos y decisiones de Embrace](docs/requisitos-y-decisiones.md)
- [Arquitectura](docs/arquitectura.md)
- [Interfaz gráfica y editor](docs/terminal-y-editor.md)
- [Inicio de sesión con GitHub](docs/inicio-de-sesion-github.md)
- [Formato de notas y enlaces](docs/formato-de-notas-y-enlaces.md)
- [Tipos y organización de notas](docs/tipos-y-organizacion-de-notas.md) y [vista de grafo](docs/vista-de-grafo.md)
- [Integración Git y recuperación ante interrupciones](docs/integracion-git-y-recuperacion.md)
- [Recepción de cambios](docs/recepcion-de-cambios.md) y [reintentos de envío](docs/reintento-automatico.md)
- [Verificación de flujos locales](docs/verificacion-de-flujos-locales.md)
- [Tareas en GitHub](https://github.com/gonnnza/embrace-notes/issues)

## Licencia

Embrace Notes se distribuye bajo la [Licencia Pública General de GNU, versión 3 únicamente](LICENSE) (`GPL-3.0-only`).
