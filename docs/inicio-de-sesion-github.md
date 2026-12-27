# Inicio de sesión con GitHub

El botón **Iniciar sesión con GitHub** abre el navegador. Tras la autorización, Embrace crea o reutiliza `EmbraceNotes` privado en la cuenta autorizada. No inicializa el remoto con un README ni envía notas durante la vinculación. Comprueba privacidad, acceso de escritura y compatibilidad con `main`. Si GitHub requiere instalar la app o concederle acceso a un repositorio existente, la ventana ofrece el enlace oficial para hacerlo y permite reintentar. No se debe conceder acceso a todos los repositorios para resolver un problema de instalación.

## Configurar una distribución de Embrace

1. Registrá una [GitHub App](https://docs.github.com/en/apps/creating-github-apps/registering-a-github-app/registering-a-github-app) e indicá `http://127.0.0.1:43861/github/callback` como URL de autorización. Desactivá «Request user authorization (OAuth) during installation»: Embrace inicia su propia autorización con PKCE. Habilitá la caducidad de tokens y desactivá los webhooks si no los usás.
2. En permisos de repositorio, configurá **Contents: read and write** y **Repository creation: write**. No hace falta conceder **Administration**. Al crear un repositorio, GitHub concede acceso a la app que lo creó. Si el repositorio ya existía, la instalación debe tener acceso a él.
3. Ejecutá `node auth/github.mjs` (Node.js 22 o posterior) en un servidor con `EMBRACE_GITHUB_CLIENT_ID` y `EMBRACE_GITHUB_CLIENT_SECRET` definidos **solo en ese servicio**. El proceso escucha en `127.0.0.1:8787` por defecto. Publicá `/exchange` y `/refresh` en un origen HTTPS mediante un proxy inverso con límites de solicitudes, sin registrar cuerpos de peticiones ni respuestas y sin habilitar CORS.
4. Compilá Embrace con estas variables públicas: `EMBRACE_GITHUB_CLIENT_ID`, `EMBRACE_GITHUB_APP_SLUG` y `EMBRACE_GITHUB_AUTH_URL` (origen HTTPS del servicio, sin ruta). En compilaciones que no fijaron esos valores también pueden pasarse al ejecutar. **Nunca** incluyas `EMBRACE_GITHUB_CLIENT_SECRET` en el cliente, la configuración de notas ni el repositorio.
5. En Linux se requiere `secret-tool` y un servicio de llavero compatible con Secret Service. El llavero guarda el par de tokens para la cuenta y el repositorio; Git solo recibe la credencial para el remoto configurado. Si se revoca la sesión o vence la renovación, usá **Volver a iniciar sesión con GitHub** en el menú de sincronización.

El servicio HTTPS completa el intercambio y la renovación, sin persistir credenciales ni recibir archivos de notas. El navegador devuelve el código únicamente a la dirección local; el cliente comprueba el `state` antes del intercambio. Sin la configuración pública, el binario conserva el inicio con GitHub CLI. Las carpetas ya vinculadas siguen abriendo sin conexión y no se migran automáticamente.

## Pruebas

`cargo test` prueba el estado del callback y la compatibilidad local. `node --test auth/github.test.mjs` usa respuestas simuladas de GitHub para comprobar intercambio y renovación. Para habilitar el flujo en una distribución, falta verificar una nueva instalación, la creación de un repositorio privado, su reutilización, la renovación del token y la sincronización de notas ficticias con una GitHub App de pruebas.
