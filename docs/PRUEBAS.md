# Pruebas

```bash
cargo test --workspace            # todo lo que no necesita servidor
```

## Con un Samba real

Cualquier Samba sirve si comparte una carpeta que también sea accesible en local:

```bash
export SOLAPA_SMB_DIRECCION=127.0.0.1:4450 SOLAPA_SMB_USUARIO=lector SOLAPA_SMB_CLAVE=… \
       SOLAPA_SMB_COMPARTIDA=comics SOLAPA_SMB_CARPETA=/ruta/local/compartida
cargo test -p solapa-pruebas --test smb -- --nocapture
```

`herramientas/samba/` tiene la receta usada en desarrollo: una VM Alpine con Lima, sin Docker.
Los cortes, la latencia y los discos dormidos los simula `crates/pruebas/src/red.rs`, un intermediario TCP.

**No pongas la contraseña del NAS en ningún archivo del repositorio.**

## Rendimiento

```bash
cargo run --release -p solapa-pruebas --bin banco -- <carpeta vacía>          # genera 5.000 volúmenes y mide
cargo run --release -p solapa --example fluidez -- <carpeta>/app              # ventana real, 12 s
```

MacBook con A18 Pro y 8 GB, 28 de diciembre de 2026. La red gigabit se simula con el intermediario (1 ms y 117 MB/s) delante del Samba real.

| Objetivo | Medido |
| --- | --- |
| Biblioteca visible en < 1 s con el NAS apagado | 451 ms; portadas a los 480 ms |
| p99 por fotograma < 16,7 ms con 5.000 portadas | Trabajo por fotograma en ventana real: 2,07 ms. 0 fotogramas perdidos de 661 |
| Página precargada en el siguiente fotograma | 299 de 299; p99 de 2,97 ms |
| Página CBZ sin precargar < 400 ms | Mediana de 53 ms, p99 de 58 ms |
| < 600 MB tras 300 páginas | 327 MB, estable desde la página 50 |

- En la ventana real, el intervalo entre fotogramas tiene un p99 de 21,5 ms por la irregularidad con que macOS avisa; ninguno llega a saltarse un refresco. Al arrancar hay un fotograma de 134 ms.
- El desplazamiento sin pantalla del banco da un p99 de unos 20 ms: en modo de prueba, GPUI redibuja con cada portada que llega y no una vez por fotograma. Por eso existe `fluidez`.
