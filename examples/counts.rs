//! Development only: prints how many items each drawer holds, in the real history or
//! in another folder. Never prints content. Run: `cargo run --example counts [-- <folder>]`

use cliparium_lib::classify::Drawer;
use cliparium_lib::{crypto, store};

fn main() {
    let dir = std::env::args_os().nth(1).map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::path::PathBuf::from(std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA")).join("com.cajones.app")
    });
    let key = match crypto::load_or_create(&dir, true) {
        Ok(key) => key,
        Err(e) => return eprintln!("{e}"),
    };
    let store = match store::Store::open(&dir, &key) {
        Ok(store) => store,
        Err(e) => return eprintln!("{e}"),
    };
    let counts = store.counts().expect("counts");
    println!("Todo      {:>6}", counts.total);
    println!("Favoritos {:>6}", counts.favorites);
    for (drawer, n) in Drawer::ALL.iter().zip(counts.by_drawer) {
        let name = match drawer {
            Drawer::Links => "Enlaces",
            Drawer::Texts => "Textos",
            Drawer::Code => "Código",
            Drawer::Commands => "Comandos",
            Drawer::Images => "Imágenes",
        };
        println!("{name:<9} {n:>6}");
    }
}
