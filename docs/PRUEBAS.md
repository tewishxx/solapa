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
