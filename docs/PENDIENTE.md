# Pendiente (solo puede hacerlo el propietario)

| Qué | Por qué | Paso exacto |
| --- | --- | --- |
| Probar con el NAS real | No se dieron datos de acceso | Abrir la app y conectar; o `SOLAPA_SMB_DIRECCION=ip SOLAPA_SMB_USUARIO=… SOLAPA_SMB_CLAVE=… SOLAPA_SMB_COMPARTIDA=comics cargo test -p solapa-pruebas --test smb` |
| Firmar y notarizar en macOS | Requiere cuenta de pago de Apple Developer | `codesign --deep --options runtime -s "Developer ID Application: …" Solapa.app` y `xcrun notarytool submit` |
| Firmar en Windows | Requiere certificado de firma de código | `signtool sign /fd SHA256 /a Solapa-Setup.exe` |
| Ejecutar el flujo de GitHub Actions | Publicar en internet no está autorizado | Crear un repositorio en GitHub y `git push`; el flujo está en `.github/workflows/ci.yml` |
