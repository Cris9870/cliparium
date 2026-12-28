<div align="center">

<img src="docs/images/logo.png" width="96" alt="Logo de Cliparium: un clip de papel en ciruela, coral y melocotón">

# Cliparium

**Todo lo que copias, ordenado en cajones de color.**<br>
Un gestor de portapapeles rápido y privado para Windows 11, escrito en Rust. 🦀

[English](README.md) · **Español**

<a href="https://github.com/Cris9870/cliparium/releases/latest/download/Cliparium-Setup.exe"><img src="docs/images/download-es.png" width="360" alt="Descargar Cliparium para Windows"></a>

[![Hecho con Rust](https://img.shields.io/badge/hecho%20con-Rust-b7410e?style=flat-square&logo=rust&logoColor=white)](#hecho-con-rust)
[![Última versión](https://img.shields.io/github/v/release/Cris9870/cliparium?style=flat-square&label=versi%C3%B3n&color=1d5be0)](https://github.com/Cris9870/cliparium/releases/latest)
[![Descargas](https://img.shields.io/github/downloads/Cris9870/cliparium/total?style=flat-square&label=descargas&color=0c7a3e)](https://github.com/Cris9870/cliparium/releases)
[![Licencia MIT](https://img.shields.io/github/license/Cris9870/cliparium?style=flat-square&label=licencia&color=c93a14)](LICENSE)

<img src="docs/images/es/hero.png" width="900" alt="Tres ventanas de Cliparium: código en el tema oscuro, todo el historial en el tema original e imágenes en el tema vivo">

</div>

Copia como siempre. Cuando necesites recuperar algo, pulsa <kbd>Ctrl</kbd>+<kbd>Mayús</kbd>+<kbd>V</kbd>, elígelo y pulsa <kbd>Enter</kbd>: se pega justo donde estabas escribiendo.

## Por qué Cliparium

- 🗂️ **Se ordena solo.** Enlaces, textos, código, comandos e imágenes van cada uno a su cajón.
- ⚡ **Se abre al instante**, junto a tu cursor de texto, incluso con 100 000 elementos.
- 🔎 **Para buscar, solo escribe.** Da igual si pones tildes o mayúsculas.
- ⭐ **Favoritos**, para tener a mano lo que pegas todos los días.
- 🔒 **Nunca se conecta a internet.** Sin cuenta, sin telemetría, sin actualizador, y con el historial cifrado en tu disco.
- 🎨 **Seis temas**, incluidos uno oscuro y otro de alto contraste.
- 🌍 **En español y en inglés**, según el idioma de Windows.
- 🦀 **Escrito en Rust.** Un solo programa nativo: sin Electron, sin un navegador dentro y sin nada más que instalar.

## Cliparium frente al portapapeles de Windows

|  | Windows (<kbd>Win</kbd>+<kbd>V</kbd>) | **Cliparium** |
| --- | :---: | :---: |
| Cuánto recuerda | 25 elementos | ✅ **Sin límite de elementos** |
| Al reiniciar el PC | Solo lo que fijaste | ✅ **Todo** |
| Buscar en lo copiado | ❌ | ✅ **Solo escribe** |
| Ordenado por tipo | ❌ | ✅ **Cinco cajones, automático** |
| Volver a una fecha | ❌ | ✅ **Cualquier mes** |
| Excluir los programas que elijas | ❌ | ✅ |
| Temas | Claro y oscuro | ✅ **Seis** |
| Sincronizar entre dispositivos | ✅ Opcional, con una cuenta | ❌ Nada sale de tu PC |

<sub>Windows 11 en diciembre de 2026, según [Microsoft](https://support.microsoft.com/es-es/windows/using-the-clipboard-30375039-ce71-9fe4-5b30-21b7aab6b13f) y guías publicadas. Puedes usar los dos a la vez. Si necesitas sincronizar o conservar el formato del texto, te conviene <kbd>Win</kbd>+<kbd>V</kbd>.</sub>

## Míralo en acción

<div align="center">
<img src="docs/images/es/demo.gif" width="420" alt="Recorrido por el historial, búsqueda, cambio de cajón y cambio de tema">
</div>

| Busca mientras escribes | Salta a cualquier mes | Favoritos a mano |
| :---: | :---: | :---: |
| <img src="docs/images/es/search.png" width="270" alt="Resultados de buscar cafe, con las coincidencias de cada cajón"> | <img src="docs/images/es/months.png" width="270" alt="Selector de meses con la cantidad de elementos de cada uno"> | <img src="docs/images/es/favorites.png" width="270" alt="Cajón de favoritos con código, un color, un enlace y una imagen"> |

## Instalar

1. **[Descarga Cliparium-Setup.exe](https://github.com/Cris9870/cliparium/releases/latest/download/Cliparium-Setup.exe)** y ábrelo. Se instala solo para tu usuario y no pide permisos de administrador.
2. Copia un par de cosas.
3. Pulsa <kbd>Ctrl</kbd>+<kbd>Mayús</kbd>+<kbd>V</kbd> donde quieras pegar.

Cliparium espera en la bandeja, junto al reloj, y arranca con Windows. Puedes desactivarlo en Ajustes. Si no ves su icono, pulsa la flecha <kbd>^</kbd> de la barra de tareas: Windows 11 esconde ahí los iconos nuevos.

<details>
<summary><b>¿Windows dice que «protegió su PC»?</b></summary>
<br>

El instalador no está firmado con un certificado de pago, así que SmartScreen puede avisarte la primera vez. Elige **Más información → Ejecutar de todas formas**. Para comprobar que tu archivo es el original, compara su SHA-256 con el que aparece en la [versión publicada](https://github.com/Cris9870/cliparium/releases/latest):

```powershell
Get-FileHash .\Cliparium-Setup.exe
```

También puedes [compilarlo tú](#compilar-desde-el-código).

</details>

## Teclado

| Tecla | Qué hace |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>Mayús</kbd>+<kbd>V</kbd> | Abrir o cerrar (se puede cambiar) |
| <kbd>↑</kbd> <kbd>↓</kbd> | Moverse por la lista |
| <kbd>←</kbd> <kbd>→</kbd> | Cambiar de cajón |
| <kbd>Enter</kbd> o clic | Pegar |
| Cualquier letra | Buscar |
| <kbd>Re Pág</kbd> <kbd>Av Pág</kbd> | Mes anterior o siguiente |
| <kbd>Ctrl</kbd>+<kbd>D</kbd> | Añadir a Favoritos, o quitar |
| <kbd>Supr</kbd> | Borrar, con 5 segundos para deshacer (<kbd>Ctrl</kbd>+<kbd>Z</kbd>) |
| <kbd>Esc</kbd> | Cerrar |

Con el ratón: clic derecho en un elemento para moverlo a otro cajón, y arrastra la cabecera para mover la ventana.

## Temas

<div align="center">
<img src="docs/images/es/themes.png" width="860" alt="Los seis temas: Original, Noche, Lienzo, Vivo, Contraste y Tintes">
</div>

*Original*, *Noche* (oscuro), *Lienzo* (blanco), *Vivo* (colores intensos), *Contraste* (alto contraste) y *Tintes* (tonos de papel). *Automático* sigue el modo claro u oscuro de Windows.

## Privacidad

Por tu portapapeles pasan contraseñas, direcciones y mensajes privados, así que Cliparium es estricto:

- **Sin conexiones.** No tiene código de red propio: no hay nada que enviar ni a dónde enviarlo.
- **Cifrado en disco.** Textos, imágenes, miniaturas e índice de búsqueda, con SQLCipher (AES-256) y XChaCha20-Poly1305. La clave la protege tu cuenta de Windows.
- **Las contraseñas no se guardan** cuando el gestor las marca como sensibles. Además, 1Password, Bitwarden, KeePass y otros están excluidos por nombre, y puedes añadir cualquier programa.
- **Nada se borra a tus espaldas.** El historial se conserva hasta que lo borres o pongas un límite para las imágenes.

<div align="center">
<img src="docs/images/es/settings.png" width="760" alt="Ajustes: atajo, inicio con Windows, límite para imágenes, historial, programas excluidos y tema">
</div>

<details>
<summary><b>Conviene saberlo</b></summary>
<br>

- Las extensiones de navegador de los gestores de contraseñas no siempre marcan lo que copian como sensible. Si usas una, excluye el navegador o borra la copia con <kbd>Supr</kbd>.
- La clave solo funciona con tu usuario de Windows en ese equipo. Copiar la carpeta de datos a otro PC no recupera el historial.
- Los datos están en `%LOCALAPPDATA%\com.cajones.app` (la app se llamaba Cajones).
- El texto se guarda sin formato. No se guardan los archivos copiados en el Explorador ni las imágenes de más de 64 megapíxeles.
- No puede pegar en programas abiertos como administrador. El elemento queda copiado y puedes pegarlo con <kbd>Ctrl</kbd>+<kbd>V</kbd>.
- Los lectores de pantalla todavía no pueden leer la lista principal.
- Está hecho para Windows 11 (64 bits) y no se ha probado en Windows 10.

</details>

**Para desinstalarlo:** *Configuración → Aplicaciones → Aplicaciones instaladas*. Tu historial se conserva salvo que marques la casilla para borrarlo.

## Hecho con Rust

Toda la app es Rust (edición 2024), desde la escucha del portapapeles hasta el último píxel. Sin Electron, sin WebView y sin framework de interfaz:

- **[windows](https://crates.io/crates/windows)** habla directamente con Win32, y Direct2D y DirectWrite dibujan la ventana.
- **[rusqlite](https://crates.io/crates/rusqlite)** con SQLCipher guarda el historial cifrado y su búsqueda de texto completo.
- **[chacha20poly1305](https://crates.io/crates/chacha20poly1305)** cifra las imágenes.
- Todo queda en **un solo `.exe` de 9 MB** (3 MB de descarga), con el runtime de C incluido.

La lógica de la ventana es un modelo sencillo sin llamadas a Windows, fácil de leer y de probar. Si estás aprendiendo Rust o te interesan las apps nativas de Windows, empieza por [`src/ui/panel.rs`](src/ui/panel.rs).

## Compilar desde el código

Necesitas Rust (MSVC), Visual Studio con las herramientas de C++, [Strawberry Perl](https://strawberryperl.com) (para compilar OpenSSL) y NSIS 3 para el instalador. Desde PowerShell:

```powershell
git clone https://github.com/Cris9870/cliparium
cd cliparium
cargo test
.\installer\build.ps1   # target\release\Cliparium-Setup.exe
```

La primera compilación tarda varios minutos, porque SQLCipher y OpenSSL se compilan desde su código. Si Perl no está en `C:\Strawberry`, cambia la ruta en `.cargo/config.toml`.

## Contribuir

Las ideas, los avisos de errores y los *pull requests* son bienvenidos, en español o en inglés. [Abre un issue](https://github.com/Cris9870/cliparium/issues) antes de un cambio grande y lo hablamos. Buenos sitios para empezar:

- **Otro idioma.** Copia [src/lang/en.rs](src/lang/en.rs), tradúcelo y añádelo a [src/lang/mod.rs](src/lang/mod.rs) y al instalador.
- Que los lectores de pantalla puedan leer la lista principal.
- Probarlo en Windows 10.

Por favor, no pegues contenido real de tu portapapeles en los avisos.

Si Cliparium te sirve, una ⭐ ayuda a que otros lo encuentren.

## Licencia

[MIT](LICENSE). Incluye las fuentes Onest y DM Mono, SQLCipher, OpenSSL y otros proyectos de código abierto: consulta [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). Las fotos de las capturas son de Unsplash: mira los [créditos](docs/images/CREDITS.md).
