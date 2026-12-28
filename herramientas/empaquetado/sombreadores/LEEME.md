# Sombreadores de Direct3D 11

GPUI los compila con `fxc.exe`, que solo funciona en Windows. Estos están ya compilados para poder crear la versión de Windows desde un Mac.
Se usan con `GPUI_SHADERS_DIR`; en Windows no hacen falta.

- Fuente: `src/shaders.hlsl` de `gpui_renderer_d3d11` 0.3.0 (Apache 2.0), SHA-256 `2ad091dc17a94084f160656f1bedd7fb76dbe0691e6a2908bd952cd94695b8e2`.
- Compilador: `d3dcompiler_47.dll` de Microsoft (la biblioteca que usa `fxc`), perfiles `vs_4_1` y `ps_4_1`, optimización 3.
- **No sirven los del compilador de Wine (`vkd3d`)**: no declaran `enableRawAndStructuredBuffers`, que Windows exige.

Si se actualiza GPUI hay que rehacerlos: `windows.sh` compara la suma de la fuente y se niega a seguir si ha cambiado.
