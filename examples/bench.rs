//! Development only: times what the interface asks for, on a made-up history.
//!
//!   cargo run --release --example seed -- C:\dev\cliparium-100k 100000
//!   cargo run --release --example bench -- C:\dev\cliparium-100k
//!
//! Prints timings only, never content. Refuses the real data folder.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use cliparium_lib::classify::Drawer;
use cliparium_lib::crypto;
use cliparium_lib::store::{Filter, Search, Store};

const RUNS: usize = 15;

/// Median of `RUNS` timings, after one warm-up.
fn time<T>(mut f: impl FnMut() -> T) -> Duration {
    f();
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            std::hint::black_box(f());
            start.elapsed()
        })
        .collect();
    times.sort();
    times[RUNS / 2]
}

fn row(label: &str, d: Duration) {
    println!("{label:<52} {:>8.2} ms", d.as_secs_f64() * 1000.0);
}

fn main() {
    let Some(dir) = std::env::args().nth(1).map(PathBuf::from) else {
        return eprintln!("Uso: cargo run --release --example bench -- <carpeta con historial>");
    };
    let real = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("com.cajones.app"));
    if real.is_some_and(|r| r.canonicalize().ok() == dir.canonicalize().ok()) {
        return eprintln!("Esa es la carpeta del historial real. Usa una de prueba.");
    }
    let key = crypto::load_or_create(&dir, true).expect("key");
    let opened = Instant::now();
    let store = Store::open(&dir, &key).expect("store");
    let total = store.counts().unwrap().total;
    println!("{total} elementos; abrir la base: {:.1} ms\n", opened.elapsed().as_secs_f64() * 1000.0);

    let all = Filter::drawer(None);
    println!("-- Abrir la ventana / cambiar de cajón");
    row("conteos de la columna", time(|| store.counts().unwrap()));
    row("grupos de «Todo»", time(|| store.layout(&all).unwrap()));
    for drawer in [Drawer::Texts, Drawer::Code, Drawer::Images] {
        let f = Filter::drawer(Some(drawer));
        row(&format!("grupos de {drawer:?}"), time(|| store.layout(&f).unwrap()));
    }
    row("página de 50, arriba", time(|| store.items(&all, 0, 50).unwrap()));
    row("página de 50, a mitad", time(|| store.items(&all, total / 2, 50).unwrap()));
    row("página de 50, al final", time(|| store.items(&all, total.saturating_sub(50), 50).unwrap()));
    let middle = store.items(&all, total / 2, 1).unwrap()[0].id;
    row("posición de un elemento (mantener selección)", time(|| store.index_of(&all, middle).unwrap()));

    row("abrir la ventana: grupos y conteos de «Todo»", time(|| store.overview(&all).unwrap()));
    println!("\n-- Favoritos (200, repartidos por todo el historial)");
    for i in 0..200.min(total) {
        let id = store.items(&all, i * (total / 200).max(1), 1).unwrap()[0].id;
        store.set_favorite(id, Some(i as i64)).unwrap();
    }
    for query in ["", "ca", "andino"] {
        let f = Filter::favorites(Search::new(query));
        let label = format!("abrir «Favoritos», buscando «{query}»");
        row(&label, time(|| (store.overview(&f).unwrap(), store.items(&f, 0, 50).unwrap())));
    }

    println!("\n-- Buscar (lo que pide cada tecla: grupos y conteos + primera página)");
    for query in ["a", "ca", "caf", "andino", "café andino", "git pull", "captura", "zqxw", "987 654"] {
        let search = Search::new(query);
        let f = Filter { search: search.clone(), ..Filter::default() };
        let matches = store.counts_matching(&search).unwrap().total;
        let keystroke = time(|| (store.overview(&f).unwrap(), store.items(&f, 0, 50).unwrap()));
        row(&format!("«{query}» ({matches} resultados)"), keystroke);
    }
    let texts = Filter { search: Search::new("andino"), ..Filter::drawer(Some(Drawer::Texts)) };
    row("«andino» en Textos", time(|| (store.layout(&texts).unwrap(), store.items(&texts, 0, 50).unwrap())));
}
