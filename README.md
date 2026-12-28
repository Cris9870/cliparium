## Prueba en otra PC

> **Causa encontrada:** Microsoft Defender borró la 0.6.0 por una detección automática (`Wacatac.B!ml` y `Bearfoos.B!ml`). Falta saber qué archivo marcó y si también bloquea la 0.6.1.

No desactives el antivirus ni restaures nada de la cuarentena. Sigue los pasos en orden.

**1. Repite el diagnóstico**, que ahora dice qué archivo marcó. Abre PowerShell normal (no como administrador), pega esto y pulsa Enter:

```powershell
irm https://raw.githubusercontent.com/Cris9870/cliparium/testing/installer/diagnostico.ps1 | iex | Tee-Object -Variable r; $r | Set-Clipboard
```

El resultado sale en pantalla y queda copiado: pégalo en un correo o un chat contigo mismo. No lee tu historial.

**2. Instala la versión de prueba:** **[descargar Cliparium-Setup.exe (0.6.1 de prueba)](https://github.com/Cris9870/cliparium/releases/download/v0.6.1-test.1/Cliparium-Setup.exe)**. Al terminar, deja marcada la casilla **Abrir Cliparium**. El botón de descarga de más abajo es el de la 0.6.0: no uses ese.

**3. Apunta qué aparece:** la bienvenida, un aviso de error (hazle una foto) o nada. Si Defender avisa, apunta también el nombre de la amenaza.

**4. Espera un par de minutos y prueba el atajo** <kbd>Ctrl</kbd>+<kbd>Mayús</kbd>+<kbd>V</kbd>.

**5. Repite la orden del paso 1** y guarda también ese resultado, funcione o no.

---

<div align="center">

<img src="docs/images/logo.png" width="96" alt="Cliparium logo: a paper clip in plum, coral and peach">

# Cliparium

**Everything you copy, sorted into colored drawers.**<br>
A fast, private clipboard manager for Windows 11, written in Rust. 🦀

**English** · [Español](README.es.md)

<a href="https://github.com/Cris9870/cliparium/releases/latest/download/Cliparium-Setup.exe"><img src="docs/images/download-en.png" width="360" alt="Download Cliparium for Windows"></a>

[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-b7410e?style=flat-square&logo=rust&logoColor=white)](#built-with-rust)
[![Latest version](https://img.shields.io/github/v/release/Cris9870/cliparium?style=flat-square&label=version&color=1d5be0)](https://github.com/Cris9870/cliparium/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Cris9870/cliparium/total?style=flat-square&color=0c7a3e)](https://github.com/Cris9870/cliparium/releases)
[![MIT license](https://img.shields.io/github/license/Cris9870/cliparium?style=flat-square&color=c93a14)](LICENSE)

<img src="docs/images/en/hero.png" width="900" alt="Three Cliparium windows: code in the dark theme, the full history in the original theme and images in the vivid theme">

</div>

Copy as usual. When you need something back, press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd>, pick it and press <kbd>Enter</kbd>: it is pasted right where you were typing.

## Why Cliparium

- 🗂️ **It sorts itself.** Links, text, code, commands and images each go to their own drawer.
- ⚡ **It opens instantly**, next to your text cursor, even with 100,000 items.
- 🔎 **You just type to search.** Accents and capitals don't matter.
- ⭐ **Favorites** keep what you paste every day in one place.
- 🔒 **It never goes online.** No account, no telemetry, no updater, and the history is encrypted on your disk.
- 🎨 **Six themes**, including dark and high contrast.
- 🌍 **In English and Spanish.** It follows the language of Windows.
- 🦀 **Written in Rust.** One native program: no Electron, no browser inside, nothing else to install.

## Cliparium vs. the Windows clipboard

|  | Windows (<kbd>Win</kbd>+<kbd>V</kbd>) | **Cliparium** |
| --- | :---: | :---: |
| How much it remembers | 25 items | ✅ **No item limit** |
| After restarting the PC | Only what you pinned | ✅ **Everything** |
| Search what you copied | ❌ | ✅ **Just type** |
| Sorted by type | ❌ | ✅ **Five drawers, automatically** |
| Go back to a date | ❌ | ✅ **Any month** |
| Leave out the programs you choose | ❌ | ✅ |
| Themes | Light and dark | ✅ **Six** |
| Sync between devices | ✅ Optional, with an account | ❌ Nothing leaves your PC |

<sub>Windows 11 in December 2026, according to [Microsoft](https://support.microsoft.com/en-us/windows/using-the-clipboard-30375039-ce71-9fe4-5b30-21b7aab6b13f) and published guides. Both can be used at the same time. If you need sync or text with its formatting, <kbd>Win</kbd>+<kbd>V</kbd> is the better fit.</sub>

## See it in action

<div align="center">
<img src="docs/images/en/demo.gif" width="420" alt="Moving through the history, searching, changing drawers and changing themes">
</div>

| Search as you type | Jump to any month | Favorites at hand |
| :---: | :---: | :---: |
| <img src="docs/images/en/search.png" width="270" alt="Search results for cafe, with matches counted in every drawer"> | <img src="docs/images/en/months.png" width="270" alt="Month picker with the number of items in each month"> | <img src="docs/images/en/favorites.png" width="270" alt="Favorites drawer with code, a color, a link and an image"> |

## Install

1. **[Download Cliparium-Setup.exe](https://github.com/Cris9870/cliparium/releases/latest/download/Cliparium-Setup.exe)** and open it. It installs for your user only and doesn't ask for administrator rights.
2. Copy a couple of things.
3. Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> wherever you want to paste.

Cliparium waits in the tray, next to the clock, and starts with Windows. You can turn that off in the settings. If you don't see its icon, click the <kbd>^</kbd> arrow on the taskbar: Windows 11 hides new icons there.

<details>
<summary><b>Windows says it "protected your PC"?</b></summary>
<br>

The installer isn't signed with a paid certificate, so Windows SmartScreen may warn you the first time. Choose **More info → Run anyway**. To check that your file is the original, compare its SHA-256 with the one published in the [release](https://github.com/Cris9870/cliparium/releases/latest):

```powershell
Get-FileHash .\Cliparium-Setup.exe
```

You can also [build it yourself](#build-from-source).

</details>

## Keyboard

| Key | What it does |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>V</kbd> | Open or close (you can change it) |
| <kbd>↑</kbd> <kbd>↓</kbd> | Move through the list |
| <kbd>←</kbd> <kbd>→</kbd> | Change drawer |
| <kbd>Enter</kbd> or click | Paste |
| Any letter | Search |
| <kbd>Page Up</kbd> <kbd>Page Down</kbd> | Previous or next month |
| <kbd>Ctrl</kbd>+<kbd>D</kbd> | Add to favorites, or remove |
| <kbd>Delete</kbd> | Delete, with 5 seconds to undo (<kbd>Ctrl</kbd>+<kbd>Z</kbd>) |
| <kbd>Esc</kbd> | Close |

With the mouse: right-click an item to move it to another drawer, and drag the header to move the window.

## Themes

<div align="center">
<img src="docs/images/en/themes.png" width="860" alt="The six themes: Original, Night (dark), Canvas (white), Vivid, Contrast (high contrast) and Tints (paper tones)">
</div>

*Original*, *Night* (dark), *Canvas* (white), *Vivid*, *Contrast* (high contrast) and *Tints* (paper tones). *Automatic* follows the light or dark mode of Windows.

## Privacy

Your clipboard holds passwords, addresses and private messages, so Cliparium is strict about it:

- **No connections.** It has no networking code of its own: nothing to send, nowhere to send it.
- **Encrypted on disk.** Text, images, thumbnails and the search index, with SQLCipher (AES-256) and XChaCha20-Poly1305. The key is protected by your Windows account.
- **Passwords are skipped** when the password manager marks them as sensitive. 1Password, Bitwarden, KeePass and others are also excluded by name, and you can add any program.
- **Nothing is deleted behind your back.** The history stays until you delete it or set a limit for images.

<div align="center">
<img src="docs/images/en/settings.png" width="760" alt="Settings: shortcut, start with Windows, image limit, history, excluded programs and theme">
</div>

<details>
<summary><b>Good to know</b></summary>
<br>

- Browser extensions of password managers don't always mark what they copy as sensitive. If you use one, exclude the browser or delete the copy with <kbd>Delete</kbd>.
- The key only works with your Windows user on that computer. Copying the data folder to another PC doesn't recover the history.
- Data is stored in `%LOCALAPPDATA%\com.cajones.app` (the app used to be called Cajones).
- Text is saved without formatting. Files copied in File Explorer and images over 64 megapixels are not saved.
- It can't paste into programs running as administrator. The item stays copied, and you can paste it with <kbd>Ctrl</kbd>+<kbd>V</kbd>.
- Screen readers can't read the main list yet.
- It is made for Windows 11 (64-bit) and hasn't been tested on Windows 10.

</details>

**Uninstall** from *Settings → Apps → Installed apps*. Your history is kept unless you tick the box to delete it.

## Built with Rust

All of the app is Rust (2024 edition), from the clipboard listener to the last pixel. No Electron, no WebView, no interface framework:

- **[windows](https://crates.io/crates/windows)** talks directly to Win32, and Direct2D and DirectWrite draw the window.
- **[rusqlite](https://crates.io/crates/rusqlite)** with SQLCipher keeps the encrypted history and its full-text search.
- **[chacha20poly1305](https://crates.io/crates/chacha20poly1305)** encrypts the images.
- It all ends up in **a single 9 MB `.exe`** (a 3 MB download), with the C runtime inside.

The window's logic is a plain model with no Windows calls, so it is easy to read and test. If you're learning Rust or curious about native Windows apps, start with [`src/ui/panel.rs`](src/ui/panel.rs).

## Build from source

You need Rust (MSVC), Visual Studio with the C++ tools, [Strawberry Perl](https://strawberryperl.com) (to compile OpenSSL) and NSIS 3 for the installer. From PowerShell:

```powershell
git clone https://github.com/Cris9870/cliparium
cd cliparium
cargo test
.\installer\build.ps1   # target\release\Cliparium-Setup.exe
```

The first build takes several minutes, because SQLCipher and OpenSSL are compiled from source. If Perl isn't in `C:\Strawberry`, change its path in `.cargo/config.toml`.

## Contributing

Ideas, bug reports and pull requests are welcome, in English or Spanish. [Open an issue](https://github.com/Cris9870/cliparium/issues) before a big change so we can talk it over. Good places to start:

- **Another language.** Copy [src/lang/en.rs](src/lang/en.rs), translate it and add it to [src/lang/mod.rs](src/lang/mod.rs) and to the installer.
- Reading the main list with screen readers.
- Testing on Windows 10.

Please don't paste real clipboard contents in your reports.

If Cliparium is useful to you, a ⭐ helps other people find it.

## License

[MIT](LICENSE). It includes the Onest and DM Mono fonts, SQLCipher, OpenSSL and other open source work: see [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). The photos in the screenshots are from Unsplash: see the [credits](docs/images/CREDITS.md).
