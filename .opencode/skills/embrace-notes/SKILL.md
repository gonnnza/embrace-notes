---
name: Embrace Notes
description: Analizar, diseñar, implementar o revisar requisitos de Embrace Notes, especialmente guardado manual, trabajo sin conexión, enlaces por ruta y sincronización con GitHub.
---

# Flujo de trabajo

1. Desde la raíz del proyecto, leer `docs/requisitos-funcionales.md`, `docs/requisitos-y-decisiones.md` y las secciones pertinentes de `docs/arquitectura.md`.
2. Identificar los RF afectados. Separar criterios confirmados de decisiones técnicas pendientes. Si el pedido solo pide analizar o documentar, no escribir código.
3. Si se autorizó la implementación, resolver el caso de uso más pequeño que cumpla el criterio de aceptación. Añadir pruebas en la capa correspondiente y verificar los casos de fallo además del flujo exitoso.
4. Al terminar, indicar qué RF se cubrieron, qué comprobaciones se hicieron y qué quedó pendiente.

## Lista de verificación según el cambio

| Área | Comportamiento que hay que comprobar |
| --- | --- |
| Guardado y borradores (`RF-06`, `RF-11`, `RF-19`) | `Ctrl+G` guarda localmente; salir, navegar y pulsar `Ctrl+S` no guardan. Ante un error de escritura, el búfer se conserva. Cargar una versión anterior no sobrescribe la actual hasta `Ctrl+G`. |
| Búsqueda y enlaces (`RF-02`–`RF-05`, `RF-14`, `RF-18`, `RF-20`, `RF-22`) | Buscar por título y contenido, elegir notas homónimas por su ruta relativa y comprobar que los enlaces siguen funcionando al mover o renombrar notas o carpetas. Revisar enlaces entrantes y destinos inexistentes. |
| Guardado sin conexión y envío (`RF-07`–`RF-10`, `RF-12`, `RF-24`) | Guardar sin red y conservar el estado pendiente al reabrir. Reintentar el envío sin guardar el búfer. Distinguir red, acceso y conflictos sin inventar una causa si no hay evidencia suficiente. |
| Recepción y conflictos (`RF-13`, `RF-15`, `RF-17`) | Recibir cambios sin pisar el texto en edición. Conservar las versiones local y remota ante un conflicto y guardar una resolución solo con `Ctrl+G`. |
| Eliminación (`RF-16`) | Cancelar conserva la nota. Confirmar borra el archivo local sin conexión y sin papelera, y actualiza la búsqueda y los enlaces entrantes. |

Usar notas ficticias y repositorios Git locales temporales para las pruebas de integración. No depender de GitHub ni usar notas o credenciales personales para verificar los flujos.
