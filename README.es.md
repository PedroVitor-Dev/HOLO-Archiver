<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/Logo%20branco%20SF.png">
  <img alt="Logotipo de HOLO Archiver" src="assets/logo/Logo%20preto%20SF.png" width="140" height="140">
</picture>

# HOLO Archiver

**Un archivador abierto que comprime, se abre como una carpeta y se recupera de daños. Funciona 100 % sin conexión.**

[![Versión](https://img.shields.io/github/v/release/PedroVitor-Dev/HOLO-Archiver?label=versi%C3%B3n&color=2f6feb)](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)
[![Licencia AGPL-3.0](https://img.shields.io/badge/licencia-AGPL--3.0-blue)](LICENSE)
![Plataformas](https://img.shields.io/badge/plataformas-Windows%20%7C%20Linux%20%7C%20macOS-555)

[English](README.en.md) · [简体中文](README.zh-Hans.md) · [हिन्दी](README.hi.md) · **Español** · [العربية](README.ar.md) · [Français](README.fr.md) · [বাংলা](README.bn.md) · [Português](README.md)

[Sitio web](https://pedrovitor-dev.github.io/HOLO-Archiver/es/) · [Descargar](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest) · [Documentación](docs/README.md#español) · [Cómo contribuir](CONTRIBUTING.md)

</div>

> Traducción automática pendiente de revisión por un hablante nativo. El sitio web, la línea de comandos, HOLO Studio, el menú del Explorador y los menús de los juegos recompilados hablan español; la documentación técnica está en portugués. [Idiomas](docs/i18n.md)

## Qué hace

- **Recuperación de daños.** Cada grupo de hasta 2 MiB lleva símbolos de reparación RaptorQ. La protección *normal* reconstruye cerca del 10 % de cada grupo y la *alta*, cerca del 33 %. El índice se guarda dos veces. `heal` escribe una copia reparada y `salvage` exporta todo lo que sigue intacto.
- **Integridad verificada.** Cada bloque de un `.holo` se comprueba con BLAKE3. HOLO devuelve los bytes exactos del original o avisa de que algo está mal. Nunca entrega un archivo dañado como si estuviera bien.
- **Se abre como una carpeta.** HOLO Studio para Windows muestra el archivo con árbol, columnas y vista previa de texto, fotos, video y audio. Solo lee los bloques que necesita, sin extraer todo.
- **Se monta como unidad.** Abre videos, documentos y bases SQLite directamente desde una unidad virtual. En Windows, Studio usa WinFsp. La CLI permite [montajes editables](docs/cli.md#editar-pela-unidade) con WinFsp o FUSE.
- **Búsqueda dentro del archivo.** Búsqueda de texto exacto y búsqueda semántica sin conexión, por conceptos, con un índice opcional guardado en el propio `.holo`.
- **Compresión adaptativa.** FastCDC y deduplicación, deltas entre bloques parecidos, Zstd con diccionarios y un codificador aritmético con predictor estadístico. El motor elige el mejor camino para cada bloque.
- **Archivos de otros compresores.** Abre, recorre, prueba y extrae ZIP, 7z, RAR y TAR.GZ en Studio. La CLI también exporta ZIP y 7z, incluso en volúmenes. [Formatos](docs/compatibilidade.md)
- **Historial en el mismo archivo.** Añade instantáneas incrementales y restaura versiones anteriores sin guardar una copia completa de cada carpeta. [Instantáneas](docs/snapshots.md)
- **Integrado en Windows.** El submenú **HOLO** del Explorador ofrece un cuadro de compresión y una acción rápida para toda la selección. En Windows 11 está en **Mostrar más opciones**.

**Sobre el tamaño:** hoy RAR todavía genera archivos más pequeños en la mayoría de las familias que medimos. La meta es quedar al menos un 25 % por debajo en texto, código y registros, sin desactivar la protección. Todas las mediciones, incluidas las derrotas, son públicas en [Desempenho contra o RAR](docs/desempenho-contra-rar.md).

## Primeros pasos

Descarga `HOLO-Studio-Setup.exe` para Windows o el paquete de línea de comandos `holo` para Windows x64, Linux x64 o macOS con Apple Silicon. Cada archivo publicado trae un `.sha256` para comprobar la descarga. [Sitio web](https://pedrovitor-dev.github.io/HOLO-Archiver/es/#download) · [Última versión](https://github.com/PedroVitor-Dev/HOLO-Archiver/releases/latest)

```sh
holo pack Documentos documentos.holo        # comprime con protección normal
holo list documentos.holo --long            # lista sin extraer
holo search documentos.holo "factura"       # busca dentro del archivo
holo verify documentos.holo                 # comprueba la integridad
holo heal documentos.holo reparado.holo     # escribe una copia reparada
holo language set es                        # mensajes de la CLI en español
```

Para compilar desde el código, instala [Rust](https://rustup.rs) y ejecuta `cargo build --locked --release`.

## Análisis de binarios y ports de juegos

El Reverse Engine inspecciona binarios y contenedores de juegos desde la CLI o Studio, incluidas entradas dentro de un `.holo`. En Windows x64, el asistente **Recompilar** crea ejecutables sin conexión para **Game Boy Advance** y **Nintendo 64** con tu ROM original, con menú personalizable, mandos reasignables, avance rápido 4× con audio y 12 ranuras de guardado. [Reverse Engine](docs/REVERSE_ENGINE.md)

## Cómo contribuir

Probar con tus propias carpetas e informar tamaño y velocidad vale tanto como el código. Rust (motor), C#/WPF (Studio), documentación, traducción y diseño son bienvenidos. Si hablas español como lengua materna, revisar esta traducción y la del sitio es una gran ayuda. Empieza por la [guía de contribución](CONTRIBUTING.md) y la etiqueta [`good first issue`](https://github.com/PedroVitor-Dev/HOLO-Archiver/labels/good%20first%20issue), y sigue el [código de conducta](CODE_OF_CONDUCT.md). Informa de vulnerabilidades en privado, como indica la [política de seguridad](SECURITY.md).

## Licencia

[GNU Affero General Public License v3.0 only](LICENSE). Las versiones modificadas que se distribuyan u ofrezcan a otras personas por una red deben mantener la misma licencia y publicar su código. Las versiones hasta la 1.1.2 se publicaron bajo GPL-3.0-only.
