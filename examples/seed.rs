//! Development only: fills a separate history with made-up items.
//!
//!   cargo run --release --example seed -- <empty folder> [count] [folder with PNG pictures]
//!   $env:CLIPARIUM_DATA_DIR = "<folder>"; cargo run
//!
//! Refuses to touch the real data folder or a folder that already has a history.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use cliparium_lib::classify::{self, Content, Drawer};
use cliparium_lib::clipboard::image::{encode_png, pixel_hash, thumbnail};
use cliparium_lib::store::{self, ContentKind, NewItem, Store};
use cliparium_lib::crypto;
use image::{Rgba, RgbaImage};

const TEXTS: &[(&str, &str)] = &[
    ("https://cafe-andino.example/envios", "chrome.exe"),
    ("npm run build && npm test", "WindowsTerminal.exe"),
    ("Envíos a todo el país en 24 horas", "chrome.exe"),
    ("const total = items.reduce((sum, i) => sum + i.price, 0);", "Code.exe"),
    ("#0b6e4f", "Figma.exe"),
    ("The new homepage is live. Tell me if anything looks off.", "OUTLOOK.EXE"),
    (".btn:hover { filter: brightness(1.1); }", "Code.exe"),
    ("git switch -c new-header", "WindowsTerminal.exe"),
    ("Rosa Quispe, rosa@cafe-andino.example", "OUTLOOK.EXE"),
    ("docs.rs/serde", "chrome.exe"),
    ("#d9713c", "Figma.exe"),
    ("Horario de atención: lunes a viernes, de 9 a 18", "WINWORD.EXE"),
    ("SELECT name, email FROM users WHERE active = 1;", "Code.exe"),
    ("Could you send me the new photos for the homepage?", "OUTLOOK.EXE"),
    ("docker compose up -d", "WindowsTerminal.exe"),
    ("https://luna-studio.example/portfolio?lang=en", "chrome.exe"),
    ("gap: clamp(1rem, 2vw, 2rem);", "Code.exe"),
    ("Hola, ya está lista la página de Café Luna. La revisas y me dices si cambiamos algo.", "OUTLOOK.EXE"),
    ("tail -f wp-content/debug.log", "WindowsTerminal.exe"),
    ("Your hosting plan renews on 14 January.", "chrome.exe"),
    ("add_filter( 'excerpt_length', fn() => 20 );", "Code.exe"),
    ("www.bakery.example/menu", "chrome.exe"),
    ("Meeting notes: launch on Thursday, photos by Tuesday", "WINWORD.EXE"),
    ("if ( ! defined( 'ABSPATH' ) ) exit;", "Code.exe"),
    ("ssh deploy@cafe-andino.example", "WindowsTerminal.exe"),
    ("#6d44b8", "Figma.exe"),
    ("Reunión con Café Andino el jueves a las 10.", "OUTLOOK.EXE"),
    ("aspect-ratio: 4 / 3;", "Code.exe"),
    ("cargo test --release", "WindowsTerminal.exe"),
    ("Thanks for your order! It ships tomorrow morning.", "chrome.exe"),
    ("wp cache flush", "WindowsTerminal.exe"),
];

const IMAGE_SOURCES: &[&str] = &["chrome.exe", "SnippingTool.exe", "Figma.exe", "mspaint.exe"];
const PHOTO_SOURCES: &[&str] = &["chrome.exe", "chrome.exe", "Photoshop.exe", "chrome.exe", "OUTLOOK.EXE"];

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        return eprintln!("Uso: cargo run --release --example seed -- <carpeta vacía> [cantidad] [carpeta con imágenes PNG]");
    };
    let count: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(300);
    // In order of name, from the newest copy. Without them, drawn landscapes.
    let mut photos: Vec<PathBuf> = args.next().map_or(Vec::new(), |dir| {
        std::fs::read_dir(dir).expect("pictures").map(|entry| entry.unwrap().path()).collect()
    });
    photos.sort();

    let real = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("com.cajones.app"));
    if real.is_some_and(|real| same_path(&real, &dir)) {
        return eprintln!("Esa es la carpeta del historial real. Usa otra.");
    }
    if dir.join(store::DB_FILE).exists() {
        return eprintln!("La carpeta ya tiene un historial. Usa una vacía.");
    }
    let key = crypto::load_or_create(&dir, false).expect("key");
    let store = Store::open(&dir, &key).expect("store");

    let started = std::time::Instant::now();
    let mut images = HashMap::new();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
    let minute = 60_000;
    let day = 24 * 60 * minute;
    for i in 0..count {
        // A handful today and yesterday, the rest spread over about 18 months.
        let at = match i {
            0..=7 => now - i as i64 * 23 * minute,
            8..=15 => now - day - (i as i64 - 8) * 41 * minute,
            _ => now - 2 * day - ((i - 16) as i64 * 540 * day) / count.max(17) as i64,
        };
        if i % 9 == 2 {
            save_image(&store, &mut images, &photos, i, at);
        } else {
            let (text, exe) = TEXTS[i % TEXTS.len()];
            save_text(&store, text, exe, i, at);
        }
    }
    println!(
        "{} elementos en {} ({:.1} s)",
        store.counts().unwrap().total,
        dir.display(),
        started.elapsed().as_secs_f64()
    );
}

fn save_text(store: &Store, text: &str, exe: &str, i: usize, at: i64) {
    let normalized = store::normalize(text);
    store
        .save(&NewItem {
            drawer: classify::classify(Content::Text(text), Some(exe)),
            content: text,
            normalized: &normalized,
            source_exe: Some(exe),
            source_name: Some(exe.trim_end_matches(".exe")),
            size: None,
            // Made-up history: the same text may appear many times.
            hash: store::content_hash(ContentKind::Text, format!("{i}\0{text}").as_bytes()),
            copied_at: at,
        })
        .unwrap();
}

/// PNG, thumbnail and pixel hash of one made-up picture.
type Picture = (Vec<u8>, Vec<u8>, [u8; 32], (u32, u32));

fn picture(img: &RgbaImage) -> Picture {
    (encode_png(img).unwrap(), encode_png(&thumbnail(img)).unwrap(), pixel_hash(img), img.dimensions())
}

fn save_image(
    store: &Store,
    cache: &mut HashMap<(usize, usize, usize), Picture>,
    photos: &[PathBuf],
    i: usize,
    at: i64,
) {
    const SIZES: [(u32, u32); 4] = [(1440, 960), (1200, 800), (900, 1200), (1600, 900)];
    const PALETTE: [[u8; 3]; 5] = [[193, 95, 60], [62, 120, 110], [110, 90, 170], [222, 180, 80], [70, 110, 180]];
    let photo = (!photos.is_empty()).then(|| i / 9 % photos.len());
    let key = photo.map_or((i % 4, i % PALETTE.len(), (i / 3 + 2) % PALETTE.len()), |n| (n, 0, 0));
    // Only 100 different pictures exist; encoding each once keeps big histories quick to make.
    let (png, thumb, pixels, (w, h)) = cache.entry(key).or_insert_with(|| {
        if let Some(n) = photo {
            let img = image::open(&photos[n]).expect("picture").to_rgba8();
            return picture(&img);
        }
        let (w, h) = SIZES[key.0];
        // A sun over two rows of hills.
        let (sky, sun, near) = (PALETTE[key.1], PALETTE[key.2], PALETTE[(key.1 + 3) % PALETTE.len()]);
        let mix = |a: [u8; 3], b: [u8; 3], t: f32| {
            [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t.clamp(0.0, 1.0)) as u8)
        };
        let img = RgbaImage::from_fn(w, h, |x, y| {
            let (u, v) = (x as f32 / h as f32, y as f32 / h as f32);
            let phase = (key.0 * 2 + key.1 * 3 + key.2) as f32;
            let far_hill = 0.62 + 0.07 * (u * 3.1 + phase).sin() + 0.03 * (u * 7.3 + phase).sin();
            let near_hill = 0.80 + 0.08 * (u * 2.3 + phase * 1.7).sin();
            let (dx, dy) = (u - 0.35 * w as f32 / h as f32 - 0.06 * phase % 0.4, v - 0.38);
            let c = if v > near_hill {
                mix(near, [20, 24, 40], 0.45)
            } else if v > far_hill {
                mix(near, [255, 245, 230], 0.18)
            } else if dx * dx + dy * dy < 0.024 {
                mix(sun, [255, 244, 214], 0.65)
            } else {
                mix(sky, [255, 236, 214], v * 1.1)
            };
            Rgba([c[0], c[1], c[2], 255])
        });
        picture(&img)
    });
    let (w, h) = (*w, *h);
    let sources = if photo.is_some() { PHOTO_SOURCES } else { IMAGE_SOURCES };
    let exe = sources[i / 9 % sources.len()];
    let file_id = store.write_image_files(png, thumb).unwrap();
    let normalized = store::normalize(&format!("{} {exe}", cliparium_lib::source::image_words(Some(exe))));
    let mut hash = *pixels;
    hash[0] ^= (i % 256) as u8;
    hash[1] ^= (i / 256) as u8;
    hash[2] ^= (i / 65536) as u8;
    store
        .save(&NewItem {
            drawer: Drawer::Images,
            content: &file_id,
            normalized: &normalized,
            source_exe: Some(exe),
            source_name: Some(exe.trim_end_matches(".exe")),
            size: Some((w, h)),
            hash,
            copied_at: at,
        })
        .unwrap();
}

fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}
