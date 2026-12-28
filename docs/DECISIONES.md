# Decisiones

Formato: decisión — motivo. Las medidas son de un Mac con Apple A18 Pro (6 núcleos, 8 GB), compilación release.

## Datos no proporcionados
- Modelo de NAS, DSM, ruta, orden de las carpetas, tamaño y tipo de lectura llegaron sin rellenar. Se asume: DSM 7.x con SMB 2/3,
  carpetas mezcladas, unos 3.000 archivos y 400 GB, y lectura de todo tipo.

## Pruebas de riesgo (28-12-2026)
| Prueba | Resultado |
| --- | --- |
| CBZ de 300 MB por SMB (Samba 4.23 en VM) | Índice: 11,6 KB leídos, 2,7 ms. Página de 1,5 MB: 11,6 ms. Nada se descarga entero |
| 5.000 portadas, GPUI con Metal a 2x | p99 de CPU 2,0 ms; con GPU y copia de lectura 14,3 ms |
| Transición de portada a página con `paint_image` y límites animados | p99 de CPU 0,2 ms |

## Plataforma
- **`gpui-kit` 1.2 sin `component` ni `assets`** — deja GPUI 0.3 y `gpui-base` (comportamiento y accesibilidad) y evita entregar el aspecto por defecto.
- **Shaders de Metal en tiempo de ejecución** — es lo que activa gpui-kit; no hace falta Xcode completo.
- **`div` no admite escala en GPUI 0.3** (confirmado: solo `svg()`) — la respuesta al presionar es de fondo; las portadas se pintan a mano con sus límites.

## Red
- **`smb2` 0.46** — cumple. Dos conexiones: una para lo que se está leyendo y otra para portadas y escaneo, así un trabajo de fondo no retrasa la página.
- **Tokio solo dentro de `fuente/smb.rs`** — el resto del núcleo es síncrono sobre hilos propios; más fácil de cancelar y de probar.
- **La fuente remota no tiene métodos de escritura** — `Fuente` y `Archivo` solo listan y leen, y `smb2::SmbClient` no sale de su módulo.

## Formatos
- **RAR no sólido por rangos** — `rars::Archive::read_reader` acepta `Read + Seek`; se lee por la red solo lo necesario.
- **RAR sólido y 7z: extracción secuencial directa desde la red** — en lugar de copiar primero el archivo y luego abrirlo, se descomprime según llega
  y cada página va a la caché de disco. Se transfieren los mismos bytes y las primeras páginas aparecen antes.
- **PDF por rangos** — `hayro` exige el archivo completo en memoria. Para no descargar cientos de MB, se lee la tabla de referencias y se fabrica un PDF
  de una sola página con los objetos que necesita. Si el PDF es raro (cifrado, tabla rota), se descarga entero a la caché.
- **AVIF: `rav1d` sin ensamblador**, con `avif-decode` copiado en `vendor/` — la versión publicada obliga a usar NASM en x86.
- **JPEG XL: `jxl-oxide`** — Rust puro.
- **Una carpeta con imágenes sueltas también es un volumen** — es habitual en bibliotecas mezcladas.

## Datos
- **Identidad de volumen: BLAKE3 de tamaño + primeros 64 KB + últimos 64 KB** — sobrevive a renombrar y mover, y cuesta dos lecturas que ya hacían falta.
- **`redb` 5** para catálogo y progreso; las portadas y páginas son archivos sueltos, más fáciles de descartar.

## Lectura
- **Modo inicial: doble página si la ventana es apaisada, única si no.** Tira vertical si la mediana de proporción alto/ancho supera 2,2.
- **Dirección inicial: derecha a izquierda** si `ComicInfo.xml` dice manga o la ruta contiene «manga». Si no, la preferencia general.

## Revisión independiente (28-12-2026)
Cuatro agentes que no escribieron el código revisaron concurrencia, seguridad, comodidad e interfaz, y diferencias entre sistemas.
Salieron 47 hallazgos; se comprobó cada uno en el código antes de tocar nada y se corrigieron todos menos los tres de abajo.
Los más graves:

| Hallazgo | Corrección |
| --- | --- |
| Un PDF o AVIF malicioso podía agotar la memoria, y al reabrir la app se repetía | Topes propios antes de llamar a `hayro` y `rav1d`; tras dos caídas con el mismo archivo se da por roto |
| Cerrar un CB7 no detenía su descompresión y bloqueaba al siguiente | `VolumenAbierto::cerrar` |
| Quitar y volver a añadir una biblioteca perdía el progreso | La portada en caché ya no evita volver a identificar el volumen |
| No se podía escribir un espacio en el buscador | Las teclas de la cuadrícula solo valen dentro de ella |
| Al esconderse la barra, el teclado dejaba de responder | El foco perdido vuelve a la pantalla visible |
| En Windows, los botones de la barra superior arrastraban la ventana | Cada control tapa la zona de arrastre |
| Una contraseña mala se probaba varias veces a la vez | Se comprueba otra vez al coger el turno: DSM bloquea la IP tras varios intentos |

No corregidos, y por qué:
- **Emparejado al saltar a una zona no visitada** — se aplica al pasar de página y no delante de quien lee, pero puede repetir una página una vez.
- **Decodificadores internos de JBIG2 y JPEG 2000 en PDF** — sus límites son los de `hayro`; el aviso de dos caídas evita el bucle.
- **Ventana en segundo monitor maximizada (Windows)** — se restaura en su monitor, pero no se ha podido probar.

## Otras decisiones tomadas al construir
- **DFS desactivado en SMB** — un NAS doméstico no lo usa y así ningún servidor puede mandar a otro.
- **El zoom de hasta 2× se conserva al pasar página; por encima se trata como una lupa y vuelve a 1.**
- **Fin de volumen:** seguir avanzando abre el siguiente, pero mantener la tecla pulsada no.
- **Un volumen terminado se abre por el principio.**
- **Una serie de un solo volumen se abre directamente**, sin pasar por su página.
- **Perfiles de color ICC:** se ignoran. Los cómics casi siempre son sRGB y aplicarlos exigiría otra dependencia.

## Versión de Windows desde un Mac (28-12-2026)
- **Compilación con `x86_64-pc-windows-gnullvm` y llvm-mingw**, no con MSVC — es software libre y no obliga a aceptar la licencia del SDK de Microsoft. En GitHub Actions se sigue compilando en Windows con MSVC.
- **Instalador MSI con `wixl`** en lugar de Inno Setup — se puede crear y probar sin Windows, y es una sola receta para local y para Actions. Se instala por usuario, sin administrador.
- **Sombreadores ya compilados en el repositorio** — `fxc.exe` solo existe en Windows. Se hicieron con la biblioteca de Microsoft; los de Wine se descartaron porque les falta una marca que Windows exige.
- **Prueba en Wine 11.21 (ARM):** asistente, conexión a Samba, portadas, lector, pantalla completa, ajustes y Administrador de credenciales. Hizo falta suplir en una copia de GPUI dos funciones que Wine no tiene (Direct Manipulation y la búsqueda de fuentes por familia) y desactivar DirectComposition. Esas tres partes quedan sin probar.
- **El ejecutable x64 del instalador no se ha ejecutado**: Wine de x64 se cuelga bajo QEMU. Es el mismo código y las mismas opciones que la variante ARM.
