# Solapa

Lector de cómics y manga para macOS y Windows, 100 % Rust. Lee la biblioteca desde un NAS por SMB sin descargarla.

## Comandos
```bash
cargo run --release -p solapa                 # abrir la app
cargo test --workspace                        # todas las pruebas
cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings
cargo run -p icono -- generar                 # regenerar iconos
cargo run --release -p solapa-pruebas --bin banco    # rendimiento
```
Las pruebas de SMB necesitan `SOLAPA_SMB_*` (ver `docs/PRUEBAS.md`). Sin ellas se omiten y lo dicen.

## Mapa
- `crates/nucleo`: todo lo que no es interfaz. No depende de GPUI.
- `crates/app`: interfaz con GPUI. No hace red, disco ni decodificación.
- `crates/pruebas`: generador de cómics de prueba, intermediario TCP con fallos, bancos de rendimiento.
- `docs/ARQUITECTURA.md`, `docs/DISENO.md`, `docs/DECISIONES.md`, `docs/PENDIENTE.md`.

## Reglas
1. El NAS es de solo lectura. `Fuente` y `Archivo` no tienen ni tendrán métodos de escritura.
2. El hilo de interfaz no hace red, disco, descompresión ni decodificación. Todo pasa por `Motor`.
3. Las credenciales solo van al almacén del sistema. Nunca a logs, errores, archivos ni commits.
4. Ninguna conexión que no sea al NAS del usuario (y mDNS en la red local, al buscarlo).
5. Nada de C ni C++ nuevo. Si no hay alternativa, justificarlo en `docs/DECISIONES.md`.
6. Sin `unwrap()`/`expect()` en rutas que dependan de red, disco o archivos del usuario. Todo archivo es hostil.
7. Colores, medidas y tiempos salen de `crates/app/src/diseno.rs`. Nada de valores sueltos en las pantallas.
8. Textos visibles en `crates/app/src/textos.rs`, siempre en español e inglés.
9. Identificadores y comentarios en español, sin tildes en los identificadores.
