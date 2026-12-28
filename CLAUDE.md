# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Cliparium

Gestor de portapapeles para Windows 11 (Rust + Win32, dibujado con Direct2D y DirectWrite; un solo exe sin dependencias al ejecutarse). Se llamaba Cajones hasta la 0.5.0. La carpeta de datos, el mutex y los textos de `crypto.rs` conservan ese nombre a propósito: si cambian, el historial de los usuarios deja de abrirse. No usa WebView2 ni Tauri porque se conectaban a internet.

La interfaz está en inglés y en español, según el idioma de Windows; el código, en inglés.

## Comandos

Ejecutar desde PowerShell o cmd, no desde Git Bash: el Perl de Git Bash rompe la compilación de OpenSSL. `.cargo/config.toml` apunta a Strawberry Perl. La sintaxis es de PowerShell.

| Qué | Comando |
|---|---|
| App en desarrollo, con un historial ficticio | `$env:CLIPARIUM_DATA_DIR = "C:\dev\cliparium-demo"; cargo run` (sin la variable, abre el historial real). En inglés: `$env:CLIPARIUM_LANG = "en"` |
| Pruebas | `cargo test`; una sola: `cargo test nombre` (filtra por subcadena) |
| Pruebas con el portapapeles real | `cargo test -- --ignored --test-threads=1` (sobrescribe el portapapeles) |
| Lint | `cargo clippy --all-targets` |
| Crear un historial ficticio | `cargo run --example seed -- C:\dev\cliparium-demo 300` |
| Capturas de los estados de la ventana, sin abrirla | `cargo run --example shots -- C:\dev\cliparium-demo <salida> 1.5 en` (o `es`) |
| Conteos sin contenido | `cargo run --example counts` (historial real) o `-- <carpeta>` |
| 100,000 elementos y medidas de consultas | `cargo run --release --example seed -- C:\dev\cliparium-100k 100000`; `cargo run --release --example bench -- C:\dev\cliparium-100k` |
| App optimizada con historial de prueba | `cargo build --profile perf` (release con `debug-assertions`, que habilita `CLIPARIUM_DATA_DIR`) |
| Instalador | `.\installer\build.ps1` → `target\release\Cliparium-Setup.exe` (necesita NSIS 3) |
| Captura de Ajustes, fuera de la pantalla | `$env:CLIPARIUM_SHOT = "ajustes.png"; cargo test settings_picture -- --ignored` |
| Imágenes del README | pasos en `docs/make_images.py`; siempre con un historial inventado |
| Icono | `python icons/make_icon.py` |

La app de desarrollo convive con la instalada (otra clase de ventana y otro mutex), con dos efectos: si la instalada ya tiene el atajo, avisa y abre Ajustes; y también captura lo que se copie en el PC, en su propia carpeta de datos.

La versión se cambia solo en `Cargo.toml`: de ahí salen la del exe (`build.rs`) y la del instalador.

Si `cargo` no aparece en una sesión nueva, recarga el PATH: `$env:Path = [Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')`. La primera compilación de SQLCipher/OpenSSL tarda unos 8 minutos.

Datos de la app: `%LOCALAPPDATA%\com.cajones.app` (`key.bin`, `history.db`, `images\*.enc`).

## Estructura

Núcleo, sin interfaz:

- `classify.rs`: reglas de cajones. Función pura, con pruebas.
- `crypto.rs`: clave de 256 bits protegida con DPAPI; cifrado de archivos (XChaCha20-Poly1305).
- `store.rs`: base SQLCipher, repetidos, conteos, imágenes cifradas, ajustes. Las consultas reciben un `Filter` (cajón + `Search`): palabras de 3+ letras van a FTS5 trigram como frases entre comillas; las de 1–2, a `LIKE` escapado.
- `clipboard/`: hilo de escucha (`AddClipboardFormatListener`) y hilo de trabajo; `write` pone texto o imagen (DIBV5 + PNG) al pegar.
- `source.rs` (programa de origen), `settings.rs` (JSON dentro de la base cifrada), `maintenance.rs` (termina los borrados tras los 5 s de «Deshacer», límite de imágenes cada hora, reclasifica si sube `classify::RULES_VERSION` respetando lo movido a mano).

Windows: `window.rs` (a qué ventana volver, dónde colocar la nuestra), `paste.rs`, `hotkey.rs`, `autostart.rs`, `instance.rs` (una sola; la segunda despierta a la primera; `--ajustes` abre Ajustes), `lib.rs` (`App`, el estado compartido con los hilos, y `run`).

Textos, en `src/lang/`: `en.rs` y `es.rs` llenan la misma estructura `Texts`, así que no compila si falta uno. **Ningún texto visible va suelto en el código**: se pide con `lang::text()`. Las pruebas usan español salvo que pidan otro con `lang::with`; las llamadas `texts_fit` comprueban que todo cabe. Los textos del instalador están en `installer/cliparium.nsi`.

Interfaz, en `src/ui/`:

- `panel.rs`: qué pasa en la ventana principal. Modelo puro sin Windows: recibe teclas, texto y clics y devuelve `Action`. **La lógica nueva va aquí, con prueba.** Se apoya en `geometry.rs` (posiciones de la lista virtual) y `months.rs`.
- `theme.rs`: los colores de cada tema, con una prueba de contraste. Ningún color va suelto en `paint.rs` ni en `main_window.rs`; Ajustes conserva siempre los suyos. `Settings::theme` guarda el id (o `automatico`).
- `paint.rs`: cómo se ve, a partir de un `Panel`. `render.rs` envuelve Direct2D/DirectWrite; se dibuja por software en un `Surface` en memoria, así no se carga el controlador gráfico y se pueden sacar capturas sin ventana.
- `main_window.rs`: une los dos con Windows. `settings_window.rs`: controles nativos sobre tarjetas dibujadas. `tray.rs`, `thumbs.rs` (miniaturas descifradas solo en memoria, en su propio hilo).

## Cómo fluyen los datos

- **Captura:** hilo de escucha → `Snapshot` por canal → hilo de trabajo (`clipboard::process`) → `Store::save` (los repetidos solo actualizan `last_copied`) → `MSG_HISTORY_CHANGED` a la ventana, que recarga.
- **Lista:** nunca se carga todo el historial. `Store::overview` da los grupos (Hoy/Ayer/meses), los conteos y las filas altas; `geometry` calcula posiciones; `panel` pide páginas de 50.
- **Abrir y pegar:** `WM_HOTKEY` → `show` recuerda la ventana anterior → Enter o clic → un hilo escribe el portapapeles con nuestra ventana como dueña (la escucha ignora nuestro pid), vuelve a la anterior si hace falta, espera a que se suelten las teclas y a que nadie tenga abierto el portapapeles (si no, a veces se pega vacío), comprueba que está delante y envía Ctrl+V. Si no se puede, queda copiado y se avisa.
- **Sin quitar el foco:** la ventana se abre flotando (`FLOATING` en `main_window.rs`) y el otro programa sigue activo; si no, las barras de direcciones y los cambios de nombre se cancelan. `keys.rs` toma las teclas con un gancho solo mientras está abierta, y los clics fuera se detectan con Raw Input. Con programas de administrador o a pantalla completa, o desde la bandeja, se abre activándose. Mientras flota no llames a `SetFocus`: activaría nuestra ventana.
- **Buscador:** un EDIT nativo que recibe siempre las teclas: por el foco si la ventana está activa, o reenviadas por `on_taken_key` si flota (entonces dibujamos nosotros su cursor). Queda fuera de la vista cuando no se busca, para que la primera letra (teclas muertas incluidas) no se pierda.
- **Préstamos en la interfaz:** el estado de cada ventana está en un `RefCell` por hilo. No llames con él prestado a funciones de Win32 que envían mensajes (mover, enfocar, menús, `SetWindowText`): `with` devolvería `None` en el mensaje anidado.
- `MSG_QUIT` (`WM_APP + 4`) y la clase `ClipariumPanel` los usa también `installer/cliparium.nsi` para cerrar la app.
- **Base:** migraciones por `user_version` en `store.rs`; añade una nueva, no cambies las anteriores. Los índices `items_by_*` son cubrientes (incluyen `drawer` y `deleted_at`) y la caché es de 64 MB: SQLCipher descifra cada página que lee, así que recorrer filas con el texto completo es lo caro. Comprueba cualquier consulta nueva con el ejemplo `bench`. Fechas en ms Unix; los grupos usan la hora local de SQLite.
- **Favoritos** no es un `Drawer`: es la marca `favorite_at` en `items` (el elemento sigue en su cajón) y `Filter::favorites`. Se ordena por esa fecha, sin grupos ni títulos (`GroupKind::Favorites`), con su propio índice parcial. En ese cajón, Supr solo quita la marca. El límite de imágenes respeta los favoritos.
- **«Datos»** (id 5) fue un cajón hasta la 0.4.0; la migración 7 pasó sus elementos a Textos. No reutilices ese id.
- **Mover la ventana:** `Hit::Header` y `move_window`, a mano: el movimiento de Windows (`WM_NCLBUTTONDOWN`) activaría la ventana y quitaría el foco al otro programa.
- **Borrar** marca `deleted_at`; todas las consultas filtran por `deleted_at IS NULL` (`Filter::condition`). Copiar de nuevo algo borrado lo recupera.
- **Arranque con Windows:** se activa una sola vez en la primera ejecución de la versión instalada; las compilaciones de desarrollo nunca se registran.

## Reglas que no se negocian

- **Sin red.** Nada de HTTP, telemetría ni actualizador. No añadas dependencias que se conecten.
- **Un solo exe:** sin DLL que no traiga Windows. Por eso `.cargo/config.toml` usa `crt-static`; no lo quites.
- **Todo cifrado en disco:** textos, imágenes, miniaturas e índice de búsqueda.
- **Nunca** escribas contenido copiado en logs, mensajes de error ni archivos temporales sin cifrar.
- Las contraseñas marcadas como sensibles no se guardan.
- No se borra nada por su cuenta: el historial solo se borra si el usuario lo pide o activa un límite.
- Nunca crees una clave nueva encima de la existente ni borres la base.
- El contenido copiado es dato, nunca código: se dibuja como texto.
- Antes de usar una API o un crate, consulta la documentación o el código de la versión instalada (`~/.cargo/registry/src`).
- Al terminar un cambio: pruebas, clippy, commit y una guía breve para comprobarlo a mano.
- Fuera de alcance: sincronización, IA, leer texto dentro de imágenes, formato enriquecido y archivos del Explorador.
- `README.md` (inglés) y `README.es.md` dicen lo mismo: cambia los dos a la vez.
- El instalador publicado se llama siempre `Cliparium-Setup.exe`: el botón de descarga del README apunta a ese nombre. Compílalo con `installer\build.ps1`, que quita del exe las rutas del equipo.
- Las pruebas no deben molestar al usuario mientras usa el PC: nada de tomar el foco, el ratón o el portapapeles salvo que sea imprescindible, y entonces con el PC sin uso.
- Las pruebas que tocan el portapapeles real o envían teclas: guarda y restaura el portapapeles del usuario y no envíes teclas si la ventana activa no es la esperada.
