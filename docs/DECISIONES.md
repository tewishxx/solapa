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
