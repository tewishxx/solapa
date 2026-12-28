# Pendiente (solo puede hacerlo el propietario)

| Qué | Por qué | Paso exacto |
| --- | --- | --- |
| Probar con el NAS real | No se dieron datos de acceso | Abrir la app y conectar; o `SOLAPA_SMB_DIRECCION=ip SOLAPA_SMB_USUARIO=… SOLAPA_SMB_CLAVE=… SOLAPA_SMB_COMPARTIDA=comics cargo test -p solapa-pruebas --test smb` |
| Firmar y notarizar en macOS | Requiere cuenta de pago de Apple Developer | `SOLAPA_FIRMA="Developer ID Application: …" herramientas/empaquetado/mac.sh` (añadir `--options runtime` a su `codesign`) y `xcrun notarytool submit dist/Solapa-0.1.0.dmg --wait` |
| Firmar en Windows | Requiere certificado de firma de código | `signtool sign /fd SHA256 /a Solapa-0.1.0-x64.msi` |
| Ejecutar el flujo de GitHub Actions | Publicar en internet no está autorizado | Crear un repositorio en GitHub y `git push`; el flujo está en `.github/workflows/ci.yml` |
| Usarla en Windows | Solo había un Mac. La versión ARM se ha usado en Wine; la x64 que se instala, no se ha ejecutado | Instalar `Solapa-0.1.0-x64.msi` y repasar: que se dibuja, icono en la barra de tareas, escalado, rueda y trackpad |
| Probar en un Mac con Intel y en macOS 11 | El binario es universal, pero solo se ha ejecutado en Apple Silicon con macOS 27 | Abrir el `.dmg` en ese equipo |
| Juzgar el tacto con tu trackpad y tu ratón | Los gestos se han probado con eventos simulados | Abrir un volumen, pasar páginas con dos dedos y pellizcar. Los valores están en `crates/app/src/diseno.rs` |
