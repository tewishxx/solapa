<p align="center"><img src="assets/icono/png/mac-256.png" width="128" alt="Icono de Solapa"></p>
<h1 align="center">Solapa</h1>
<p align="center">Lector de cómics y manga para macOS y Windows.<br>Lee tu biblioteca directamente desde tu NAS, sin copiarla ni montar unidades de red.</p>
<p align="center"><a href="../../releases/latest"><b>Descargar para Mac o Windows</b></a></p>

![Biblioteca con portadas y la fila «Seguir leyendo»](docs/capturas/biblioteca.png)

- **Tus archivos no se tocan.** Para la app, el NAS es de solo lectura: no tiene código para escribir en él.
- **Sin cuentas ni telemetría.** Solo se conecta a tu NAS.
- **Rápida.** Está escrita en Rust y dibuja con la GPU. No es una página web disfrazada.
- **En español e inglés**, con tema claro y oscuro.

> Los cómics de las capturas son inventados y los genera el propio proyecto.

## Funciones

### Conecta con tu NAS

| | |
| --- | --- |
| ![Asistente de conexión con un error explicado](docs/capturas/conectar.png) | ![Elección de carpetas](docs/capturas/elegir-carpeta.png) |

- Busca los NAS de tu red. También puedes escribir la dirección: IP, nombre, o la de tu VPN o Tailscale.
- Eliges las carpetas compartidas, o subcarpetas concretas.
- Si algo falla, dice qué es y cómo se arregla: NAS apagado, SMB desactivado, contraseña incorrecta, falta de permisos…
- Si se corta la red, se reconecta sola. La biblioteca se abre aunque el NAS esté apagado.
- La contraseña se guarda en el Llavero de macOS o en el Administrador de credenciales de Windows.
- También abre carpetas de tu equipo, y puedes añadir varias bibliotecas.

### Ordena tu biblioteca

| | |
| --- | --- |
| ![Página de una serie](docs/capturas/serie.png) | ![Búsqueda sin necesidad de tildes](docs/capturas/busqueda.png) |
| ![Menú de una portada](docs/capturas/menu.png) | ![Tema claro, en inglés](docs/capturas/biblioteca-claro.png) |

- Agrupa los volúmenes por serie y los ordena bien (el 2 antes que el 10).
- **Seguir leyendo** te devuelve a la página exacta.
- Buscador que no distingue tildes ni mayúsculas.
- Filtros: sin leer, en curso, leído y favoritos. Orden por nombre, incorporación o última lectura.
- Portadas del tamaño que quieras.
- Marca como leído, guarda en favoritos o **descarga para leer sin conexión**.
- Aprovecha los datos de `ComicInfo.xml` si los hay.
- Solo revisa lo que ha cambiado. Si mueves o renombras un archivo, conserva tu progreso.

### Lee como prefieras

![Manga a doble página, de derecha a izquierda](docs/capturas/manga-doble.png)

| | |
| --- | --- |
| ![Controles y miniaturas](docs/capturas/controles.png) | ![Opciones de lectura](docs/capturas/opciones.png) |
| ![Tira vertical](docs/capturas/tira.png) | ![Siguiente volumen](docs/capturas/siguiente.png) |

- **Tres modos:** una página, doble página y tira vertical para webtoons.
- **Manga:** de derecha a izquierda, con flechas, clics y gestos invertidos.
- **Doble página con cabeza:** las páginas apaisadas van solas, y puedes desplazar el emparejado si no cuadra.
- **Ajuste** a la pantalla, al ancho, al alto o a tamaño original.
- **Zoom** con pellizco, `Ctrl` o `⌘` y la rueda, doble clic o teclado. Ampliada, la página se arrastra.
- **Recorte de márgenes** automático, cinco fondos y brillo.
- **Miniaturas** para saltar a cualquier página.
- Los controles se esconden solos: queda la página y nada más.
- Al terminar, ofrece el siguiente volumen.
- Recuerda el modo, el sentido y el ajuste de cada serie.
- Pantalla completa.

### Ajústala

<img src="docs/capturas/ajustes.png" width="380" alt="Ajustes de lectura, almacenamiento y aspecto">

Modo y sentido iniciales, tamaño máximo de la caché, tema, idioma y tus bibliotecas.

### Formatos

| Tipo | Admite |
| --- | --- |
| Cómics | CBZ, CBR, CB7, PDF y carpetas con imágenes |
| Imágenes | JPEG, PNG, WebP, GIF, BMP, AVIF y JPEG XL |

De un CBZ solo descarga las páginas que lees, no el archivo entero.

### Atajos de teclado

Pulsa `?` en cualquier momento para verlos.

| Tecla | Hace |
| --- | --- |
| `←` `→` | Pasa página hacia ese lado; en manga, `←` avanza |
| `Espacio` / `⇧ Espacio` | Siguiente y anterior |
| `Inicio` / `Fin` | Primera y última página |
| `M` `D` `A` | Modo, sentido de lectura y ajuste |
| `C` `O` | Recortar márgenes y desplazar el emparejado |
| `T` | Miniaturas |
| `+` `−` `0` | Zoom |
| `F` / `Esc` | Pantalla completa y volver |
| `⌘F` / `Ctrl+F` | Buscar |

## Instalar

### macOS (11 o posterior, Apple Silicon e Intel)

1. Descarga y abre [`Solapa-0.1.0.dmg`](../../releases/latest) y arrastra Solapa a Aplicaciones.
2. La primera vez, macOS dirá que **no puede verificar al desarrollador**. Pasa porque la app no está firmada con una cuenta de pago de Apple, no porque tenga algo malo. Para abrirla:
   - Intenta abrirla una vez y cierra el aviso.
   - Ve a **Ajustes del Sistema > Privacidad y seguridad**, baja hasta el mensaje sobre Solapa y pulsa **Abrir igualmente**.
3. Cuando pregunte si puede **buscar dispositivos en tu red local**, acepta. Sin ese permiso no puede llegar al NAS.

### Windows 10 y 11 (64 bits)

1. Descarga y abre [`Solapa-0.1.0-x64.msi`](../../releases/latest). No pide permisos de administrador y, al terminar, Solapa se abre sola. Después la tienes en el menú Inicio.
2. Si aparece **«Windows protegió su PC»**, pulsa **Más información > Ejecutar de todas formas**. Es el aviso habitual de los programas sin firma de pago.
3. La primera vez que busque tu NAS, el Firewall de Windows puede pedir permiso. Acéptalo para **redes privadas**; si prefieres no hacerlo, escribe la dirección a mano.

## Preparar el NAS

### Activar SMB en Synology (DSM 7)

1. **Panel de control > Servicios de archivos > SMB**.
2. Marca **Habilitar servicio SMB**.
3. En **Configuración avanzada**, pon **SMB2** como protocolo mínimo y **SMB3** como máximo.
4. Pulsa **Aplicar**.

### Crear un usuario de solo lectura (recomendado)

Solapa nunca escribe en el NAS, pero así el propio NAS lo garantiza.

1. **Panel de control > Usuario y grupo > Crear**. Por ejemplo, `lector`.
2. En los permisos de carpetas, da **Solo lectura** a la de tus cómics y **Sin acceso** al resto.
3. En los permisos de aplicaciones, deja permitido **SMB** y deniega lo demás.

### Conectar

Abre Solapa, elige tu NAS en la lista o escribe su dirección, usuario y contraseña, y marca la carpeta de los cómics.
La dirección puede ser una IP, un nombre (`nas.local`) o la de tu VPN o Tailscale.

La contraseña se guarda solo en el Llavero de macOS o en el Administrador de credenciales de Windows.

## Cómo ordena los archivos

La carpeta da nombre a la serie: `Serie/Volumen 01.cbz`. En una carpeta con obras distintas, se agrupan por el nombre del archivo. Si hay `ComicInfo.xml`, manda.

## Resolver problemas

| Qué pasa | Qué hacer |
| --- | --- |
| «No se encuentra el NAS» | Comprueba que está encendido y en tu misma red. Prueba con su IP. En macOS, revisa **Privacidad y seguridad > Red local** |
| «SMB está desactivado» | Actívalo en DSM, como se explica arriba |
| «El usuario o la contraseña no coinciden» | Son los de DSM. Tras varios intentos fallidos, DSM puede bloquear tu IP: **Panel de control > Seguridad > Protección** |
| «Este usuario no puede ver la carpeta» | Dale permiso de lectura en **Carpeta compartida > Editar > Permisos** |
| Tarda la primera vez | El NAS está despertando sus discos. Después va fluido |
| No aparece un cómic nuevo | `⌘R` (`Ctrl+R`) busca cambios en todas las carpetas |
| Una portada sale como «No se puede abrir» | El archivo está dañado, cifrado o vacío. Al abrirlo se explica el motivo |

Para ver más detalle, abre la app desde un terminal con la variable `SOLAPA_REGISTRO`. El registro no contiene contraseñas.

- macOS: `SOLAPA_REGISTRO=1 /Applications/Solapa.app/Contents/MacOS/Solapa`
- Windows (PowerShell): `$env:SOLAPA_REGISTRO=1; & "$env:LOCALAPPDATA\Programs\Solapa\Solapa.exe" 2> registro.txt`

**Dónde guarda sus cosas.**
macOS: `~/Library/Application Support/app.Solapa.Solapa` y `~/Library/Caches/app.Solapa.Solapa`.
Windows: `%LOCALAPPDATA%\Solapa\Solapa`.

## Estado y límites

Versión 0.1.0, la primera.

- **macOS:** probada en Apple Silicon. Es compatible con Intel, pero no se ha probado ahí.
- **Windows:** probada solo en Wine, con una variante ARM. Si algo falla en tu PC, abre una incidencia.
- Se ha probado con un servidor Samba, no con todos los modelos de NAS.
- No admite RAR partidos en varios archivos ni archivos con contraseña.
- Se ignoran los perfiles de color de las imágenes.
- No sincroniza el progreso entre equipos.

## Compilar

Necesitas [Rust](https://rustup.rs) estable.

- **macOS:** las herramientas de línea de comandos (`xcode-select --install`). No hace falta Xcode.
- **Windows:** Visual Studio Build Tools con «Desarrollo para el escritorio con C++» (aporta el enlazador) y el SDK de Windows.

```bash
cargo run --release -p solapa
```

```bash
herramientas/empaquetado/mac.sh
```

El segundo crea el `.dmg` en `dist/`. El instalador de Windows también se puede crear desde un Mac o Linux, con [llvm-mingw](https://github.com/mstorsjo/llvm-mingw/releases) y `wixl` (paquete `msitools`):

```bash
rustup target add x86_64-pc-windows-gnullvm
LLVM_MINGW=/ruta/a/llvm-mingw herramientas/empaquetado/windows.sh exe
herramientas/empaquetado/windows.sh msi
```

El flujo de `.github/workflows/ci.yml` automatiza los dos.

Más detalle en [docs/ARQUITECTURA.md](docs/ARQUITECTURA.md), [docs/DISENO.md](docs/DISENO.md), [docs/DECISIONES.md](docs/DECISIONES.md) y [docs/PRUEBAS.md](docs/PRUEBAS.md).

## Licencia

[MIT](LICENSE). `vendor/avif-decode` conserva la suya (BSD de 3 cláusulas). Las de las demás bibliotecas están en [LICENCIAS-TERCEROS.md](LICENCIAS-TERCEROS.md).
