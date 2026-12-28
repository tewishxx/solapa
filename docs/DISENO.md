# Diseño de Solapa

Todo valor visual vive en `crates/app/src/diseno.rs`. Este documento lo explica; el código manda.

## Nombre

**Solapa**: la pestaña de la sobrecubierta de un libro. Envuelve la portada (que aquí es la interfaz)
y mucha gente la usa para marcar por dónde va leyendo. Se pronuncia igual de bien en español y en inglés.

Candidatos barajados: Recto, Pliego, Solapa, Doblez, Tirilla, Koma, Folio, Canto, Verso, Esquina, Viñeta, Calle.
Descartados por uso previo: Recto (Recto Writer, Recto Audiobooks…), Viñeta (lector de cómics en Android),
Folio y Verso (lectores y editoriales), Koma (confusión con Komga/Komikku), Canto (gestor de archivos),
Pliego (Pliego Mail). Solapa no aparece en la App Store, en crates.io ni en búsquedas de lectores (dic. 2026).

## Icono

Una portada que se levanta con una sola curva. Tres planos lisos: azafrán, tinta y papel, los mismos de la app.
Se dibujaron seis conceptos (`assets/icono/conceptos/`), vistos a 16, 32, 128 y 1024 px sobre claro y oscuro:

| Concepto | Por qué no / por qué sí |
| --- | --- |
| a, solapa doblada sobre fondo tinta | Parece una puerta; el fondo se pierde en modo oscuro |
| b, viñetas con esquina | Icono de cuadrícula genérico; a 16 px es una mancha |
| c, solapa en punta | Se lee como una flecha |
| d, solapa sobre azafrán | Mejor fondo, sigue siendo una puerta |
| e, lomo con solapa | Demasiadas piezas |
| **f, curva única** | **Elegido.** Una idea, tres colores, legible a 16 px |

A 32 px o menos se usa un dibujo propio, alineado a la rejilla de píxeles y con la curva más abierta.
macOS: cuadrado redondeado de 824/1024 con sus márgenes. Windows: ocupa casi todo el lienzo.
Se regeneran con `cargo run -p icono -- generar`.

## Principios

1. **Las portadas ponen el color.** El resto es neutro. El acento azafrán solo marca progreso, foco y la acción principal.
2. **La frecuencia decide si algo se anima.** Pasar página con teclado o clic, buscar, filtrar y cambiar de modo: instantáneo.
3. **El movimiento explica.** Solo abrir y cerrar un cómic tienen coreografía.
4. **Nada salta.** Cada hueco se reserva con su tamaño final y su color dominante.

## Color

| Token | Oscuro | Claro | Uso |
| --- | --- | --- | --- |
| `fondo` | `#171614` | `#F6F6F5` | Biblioteca |
| `superficie` | `#201F1D` | `#FFFFFF` | Paneles, campos |
| `elevada` | `#2B2927` | `#FFFFFF` | Menús, avisos |
| `presion` | blanco 10 % | negro 8 % | Control pulsado |
| `sobre` | blanco 6 % | negro 5 % | Puntero encima |
| `borde` | blanco 9 % | negro 11 % | Separadores, borde de portada |
| `texto` | `#EFECE6` | `#1C1B19` | Principal |
| `texto_2` | `#A8A39A` | `#5F5B54` | Secundario (contraste ≥ 4,5) |
| `texto_3` | `#8A857C` | `#726E66` | Terciario (contraste ≥ 4,5) |
| `acento` | `#F5B82E` | `#F5B82E` | Progreso, acción principal |
| `acento_texto` | `#F5B82E` | `#875800` | Acento cuando es texto o trazo fino |
| `sobre_acento` | `#211F1C` | `#211F1C` | Texto encima del acento |
| `error` | `#F0857A` | `#B3261E` | Solo errores |

## Tipografía

La del sistema (SF Pro / Segoe UI Variable). Cinco medidas, dos pesos (normal y seminegrita).

| Token | Tamaño / línea | Uso |
| --- | --- | --- |
| `leyenda` | 11 / 14 | Contadores, atajos |
| `cuerpo` | 13 / 18 | Todo por defecto |
| `destacado` | 15 / 20 | Título de sección |
| `titulo` | 22 / 28 | Título de pantalla |
| `grande` | 30 / 36 | Bienvenida |

Cifras tabulares (`tnum`) en páginas, contadores y porcentajes.

## Espacio

Rejilla de 4: `4 · 8 · 12 · 16 · 24 · 32 · 48`. Margen de la biblioteca: 32. Entre portadas: 24 en horizontal y 28 en vertical.
Radios: portada 4, control 6, panel 10. Altura de control: 30. Barra superior: 52.
Zona de clic mínima: 30 (escritorio, puntero preciso).

## Movimiento

| Constante | Valor | Uso |
| --- | --- | --- |
| `CURVA_SALIDA` | bezier(0.23, 1, 0.32, 1) | Entrar y salir |
| `CURVA_ENTRE` | bezier(0.77, 0, 0.175, 1) | Moverse en pantalla |
| `PRESION` | 100 ms | Respuesta al pulsar |
| `ENTRAR` / `SALIR` | 180 / 140 ms | Menús, controles del lector, avisos |
| `ABRIR` / `CERRAR` | 280 / 230 ms | Portada → página y vuelta |
| `FUNDIDO` | 160 ms | Con movimiento reducido |
| `RESORTE_PAGINA` | amortiguación 1,0, respuesta 0,3 s | Soltar una página arrastrada |
| `RESORTE_LIMITE` | amortiguación 1,0, respuesta 0,35 s | Volver desde el límite |
| Goma | `x·d·0,55 / (d + 0,55·x)` | Resistencia en los bordes |
| Proyección | `v/1000 · 0,99/(1−0,99)` | Dónde acaba un gesto |

**Pulsación.** GPUI solo escala `svg()`. Los botones responden al presionar con `presion` de fondo; los iconos además
se encogen al 92 %. Las portadas se pintan con límites propios, así que al presionar se encogen al 98 %.

### Coreografía de abrir un cómic

| Elemento | Papel | Empieza | Dura | Movimiento | Relación |
| --- | --- | --- | --- | --- | --- |
| Portada | Protagonista | 0 | 280 | De su hueco al sitio de la página | — |
| Fondo del lector | Apoyo | 0 | 280 | Fundido, derivado del mismo progreso | Junto con la portada |
| Página nítida | Apoyo | al llegar o cuando esté | 0 | Sustituye a la miniatura sin cambiar de tamaño | Encadenada |
| Biblioteca | Quieta | — | — | — | Queda debajo |
| Controles del lector | Quietos | — | — | No aparecen hasta mover el ratón | — |

Un único progreso 0→1 gobierna todo. Si se interrumpe (Esc a mitad), el destino pasa a 0 y sigue desde donde estaba.
Con movimiento reducido: fundido de 160 ms, sin desplazamiento.

## Pantallas

### Bienvenida (una columna de 440 px, centrada)
```
            [icono]
            Tus cómics, donde ya están
            Solapa los lee directamente de tu NAS. No copia ni cambia nada.

  EN TU RED                                   buscando…
  ┌──────────────────────────────────────────────────┐
  │ DiskStation                     192.168.1.20   › │
  └──────────────────────────────────────────────────┘
  Dirección   [ nas.local o 192.168.1.20            ]
  Usuario     [                                     ]
  Contraseña  [                                     ]
  (error con su solución, si lo hay)
  [Usar una carpeta de este equipo]           [Conectar]
```
Después: elegir carpeta compartida y, dentro, una o varias carpetas. Botón «Ver mi biblioteca».

### Biblioteca
```
●●●                 [ Buscar            ⌘F ]        [Orden ▾] [tamaño] [⚙]
 Todo · Sin leer · En curso · Leído · Favoritos                 214 series

 Seguir leyendo
 [port] [port] [port] [port]       ← 1 fila; barra de progreso bajo la portada

 Biblioteca
 [port] [port] [port] [port] [port] [port]
 Título   …
 12 volúmenes
```
Aviso de conexión: una línea discreta arriba a la derecha, solo si el NAS lleva más de 2 s sin responder.

### Serie
```
‹ Biblioteca
 [port 200]  Título de la serie
             24 volúmenes · 9 leídos
             [Seguir con el volumen 10]   [♡]  [⋯]
 ───────────────────────────────
 [port] [port] [port]   ← el siguiente por leer lleva borde de acento
```

### Lector
```
┌ arriba, solo con el ratón en marcha ───────────────────────────────┐
│ ‹   Serie · Volumen 3                    [modo] [ajuste] [Aa] [⛶]  │
│                          PÁGINA                                    │
│  ▭ ▭ ▭ ▣ ▭ ▭ ▭   miniaturas                                        │
│  12 ────────●──────────────────────────────────────── 198          │
└────────────────────────────────────────────────────────────────────┘
```
En manga la barra, las miniaturas, las flechas, las zonas de clic y los gestos van de derecha a izquierda.
En macOS, los botones de ventana se esconden y vuelven a la vez que los controles: sobre la página no queda nada.

Zonas de clic: tercio izquierdo, tercio central (muestra u oculta controles), tercio derecho.
Al final: panel con la portada del siguiente volumen y un botón que ya tiene el foco.

### Ajustes
Panel lateral de 420 px: Biblioteca (servidores y carpetas), Lectura, Almacenamiento, Aspecto.

### Estados
- **Vacía:** «Aquí no hay cómics todavía», la ruta revisada y «Elegir otra carpeta».
- **Primera carga:** huecos de portada con el tamaño real. Se rellenan según se encuentran.
- **Sin resultados:** el texto buscado y «Quitar filtros».
- **Página rota:** el hueco de la página con «Esta página está dañada» y el nombre del archivo. Se puede seguir leyendo.
- **Volumen roto:** qué le pasa y volver. Nunca cierra la app.
