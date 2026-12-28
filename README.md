<img src="assets/icono/png/mac-256.png" width="112" alt="">

# Solapa

Lector de cómics y manga para macOS y Windows. Lee tu biblioteca directamente desde un NAS Synology, sin copiarla ni montar unidades de red.

- **Abre:** CBZ, CBR, CB7, PDF y carpetas con imágenes (JPEG, PNG, WebP, GIF, BMP, AVIF y JPEG XL).
- **Lee:** página única, doble página o tira vertical, de izquierda a derecha o de derecha a izquierda.
- **Respeta:** el NAS es de solo lectura para la app. No hay telemetría ni conexiones a ningún otro sitio.

## Instalar

### macOS (11 o posterior, Apple Silicon e Intel)

1. Abre `Solapa-0.1.0.dmg` y arrastra Solapa a Aplicaciones.
2. La primera vez, macOS dirá que **no puede verificar al desarrollador**. Pasa porque la app no está firmada con una cuenta de pago de Apple, no porque tenga algo malo. Para abrirla:
   - Intenta abrirla una vez y cierra el aviso.
   - Ve a **Ajustes del Sistema > Privacidad y seguridad**, baja hasta el mensaje sobre Solapa y pulsa **Abrir igualmente**.
3. Cuando pregunte si puede **buscar dispositivos en tu red local**, acepta. Sin ese permiso no puede llegar al NAS.

### Windows 10 y 11 (64 bits)

1. Abre `Solapa-0.1.0-x64.msi`. No pide permisos de administrador y, al terminar, Solapa se abre sola. Después la tienes en el menú Inicio.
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

## Leer

Pulsa `?` en cualquier momento para ver los atajos.

| Tecla | Hace |
| --- | --- |
| `←` `→` | Pasa página hacia ese lado; en manga, `←` avanza |
| `Espacio` / `⇧ Espacio` | Siguiente y anterior |
| `M` `D` `A` | Modo, sentido de lectura y ajuste |
| `C` `O` | Recortar márgenes y desplazar el emparejado |
| `T` | Miniaturas |
| `+` `−` `0` | Zoom |
| `F` / `Esc` | Pantalla completa y volver |

Solapa recuerda la página de cada volumen, y el modo, el sentido y el ajuste de cada serie. Si mueves o renombras un archivo, conserva su progreso.

**Cómo ordena.** La carpeta da nombre a la serie: `Serie/Volumen 01.cbz`. En una carpeta con obras distintas, se agrupan por el nombre del archivo. Si hay `ComicInfo.xml`, manda.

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

MIT. `vendor/avif-decode` conserva la suya (BSD de 3 cláusulas).
