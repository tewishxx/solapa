# Arquitectura

```
 crates/app (GPUI)                         crates/nucleo (sin interfaz)
 ┌──────────────────────┐   Receptor<T>   ┌────────────────────────────────────────────────┐
 │ asistente biblioteca │ ◀────────────── │ Motor ── Planificador (9 hilos, 7 turnos)       │
 │ serie  lector ajustes│   Evento        │  ├─ Almacen (redb): catálogo, progreso, índices │
 │ texturas (LRU, GPU)  │ ◀────────────── │  ├─ Disco: páginas y portadas (LRU)             │
 └──────────────────────┘                 │  ├─ VolumenAbierto ─ Contenedor (zip rar 7z pdf)│
                                          │  └─ Fuente ─ Archivo (local | smb)              │
                                          └────────────────────────────────────────────────┘
```

## Contratos

| Interfaz | Dónde | Promesa |
| --- | --- | --- |
| `Fuente`, `Archivo` | `fuente/mod.rs` | Solo listar y leer. Seguras entre hilos. Cancelables. Se reconectan solas |
| `Contenedor` | `formatos/mod.rs` | Páginas en orden de lectura. `leer` si es aleatorio, `extraer` si es sólido. Nunca pánico |
| `imagen::pagina` | `imagen/decodificar.rs` | De bytes a BGRA del tamaño pedido, en tiras de 4096 px |
| `Motor` | `motor/mod.rs` | Ningún método bloquea. Soltar un `Receptor` cancela su trabajo |
| `lectura::*` | `lectura/` | Funciones puras: pliegos, disposición, tira, precarga, dirección |

## Hilos y prioridades

Cada hilo atiende solo ciertos turnos (`planificador.rs`). La página visible tiene un hilo reservado y tres que la
prefieren. Un NAS colgado puede ocupar a los de portadas y escaneo sin afectar a la lectura.
SMB usa dos conexiones (`Via::Lectura`, `Via::Fondo`) por el mismo motivo.

## Camino de una página

1. El lector calcula el pliego y pide sus páginas (`VolumenAbierto::pagina`) y las de la precarga.
2. Se busca en la caché de disco. Si está, se decodifica al tamaño de pantalla y se entrega.
3. Si no, un archivo aleatorio lee ese rango; uno sólido apunta la petición y la atiende cuando el recorrido pasa por ella.
4. La interfaz convierte las tiras en texturas y suelta las que ya no hacen falta con `drop_image`.

## Tres cachés

| Nivel | Qué guarda | Tope | Descarte |
| --- | --- | --- | --- |
| GPU y RAM (`app/texturas.rs`) | Páginas y portadas listas para pintar | 256 MB + 96 MB | Lo menos usado, con `drop_image` |
| Disco (`nucleo/cache`) | Bytes originales de páginas, JPEG de portadas | Ajustable (4 GB) | Lo menos usado; las portadas, al final |
| Descargas | Volúmenes completos elegidos por la persona | Sin tope | Solo a mano |

GPUI guarda juntos los píxeles y la textura (`RenderImage`), así que RAM y GPU se cuentan y se liberan a la vez.

## Identidad

- `Volumen::clave`: biblioteca y ruta. Sirve para el catálogo.
- `Volumen::huella`: BLAKE3 del contenido (tamaño, primeros y últimos 64 KB). El progreso se guarda con ella, así
  sobrevive a renombrar y mover, y permitirá sincronizar entre equipos.

## Fallos

`Fallo` es el único error que cruza a la interfaz. Cada variante tiene su mensaje y su solución en `app/textos.rs`.
Las credenciales malas no se reintentan nunca: DSM bloquea la IP tras varios intentos.
