//! Development only: draws the states of the window to PNG files, without
//! opening any window, from a made-up history (see the `seed` example).
//!
//!   cargo run --example shots -- <folder with a made-up history> <output folder> [scale, 1.5] [en|es] [readme]
//!
//! With `readme`, the ones that `docs/make_images.py` puts together.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use cliparium_lib::clipboard::now_ms;
use cliparium_lib::{crypto, lang};
use cliparium_lib::store::Store;
use cliparium_lib::ui::format::LocalTime;
use cliparium_lib::ui::paint;
use cliparium_lib::ui::panel::{HEADER_HEIGHT, HEIGHT, Key, Panel, RAIL_WIDTH, Toast, WIDTH};
use cliparium_lib::ui::render::{Align, Font, Renderer, Surface, rgba};
use cliparium_lib::ui::{theme, thumbs};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, out, ..] = args.as_slice() else {
        return eprintln!("Uso: cargo run --example shots -- <historial ficticio> <carpeta de salida> [escala] [en|es] [readme]");
    };
    let (dir, out) = (PathBuf::from(dir), PathBuf::from(out));
    // The pictures are not encrypted, so never from the real history.
    let real = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("com.cajones.app"));
    if real.and_then(|r| r.canonicalize().ok()) == dir.canonicalize().ok() {
        return eprintln!("Esa es la carpeta del historial real. Usa otra.");
    }
    let scale: f64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1.5);
    // Without a language, the one of Windows.
    if let Some(code) = args.get(3) {
        assert!(lang::choose(code), "language: {code}");
    }
    std::fs::create_dir_all(&out).expect("output folder");
    let key = crypto::load_or_create(&dir, true).expect("key");
    let store = Arc::new(Mutex::new(Store::open(&dir, &key).expect("store")));
    let renderer = Renderer::new(false).expect("Direct2D");

    let shot = |name: &str, prepare: &dyn Fn(&mut Panel)| {
        let mut panel = Panel::new(store.clone());
        panel.reset();
        prepare(&mut panel);
        panel.fetch_visible();
        let surface = Surface::new((WIDTH * scale) as i32, (HEIGHT * scale) as i32).expect("surface");
        let area = (0, 0, surface.width, surface.height);
        let started = std::time::Instant::now();
        renderer
            .draw(surface.dc, area, (96.0 * scale) as u32, |r| {
                let now = LocalTime::from_ms(now_ms());
                paint::paint(r, &panel, now, &|id| {
                    let p = thumbs::load(&store, id)?;
                    r.bitmap(p.width, p.height, &p.data).ok()
                });
                if panel.search_open {
                    // In the app this is a native text box.
                    let area = paint::search_text_area(r.text_width(&paint::result_count(&panel), Font::Range));
                    r.text(panel.query(), Font::Search, area, 1, Align::Left, rgba(panel.theme.drawers[panel.current].ink, 1.0));
                }
            })
            .expect("draw");
        println!("{name}: {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
        let rgba: Vec<u8> = surface.pixels().as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], 255]).collect();
        image::RgbaImage::from_raw(surface.width as u32, surface.height as u32, rgba)
            .expect("size")
            .save(out.join(format!("{name}.png")))
            .expect("save");
    };
    // A click on the title of the first group.
    let open_months = |p: &mut Panel| {
        p.press(RAIL_WIDTH + 30.0, HEADER_HEIGHT + 12.0);
        p.release(RAIL_WIDTH + 30.0, HEADER_HEIGHT + 12.0);
    };
    if args.get(4).is_some_and(|a| a == "readme") {
        return for_readme(&shot, &open_months);
    }
    shot("1-todo", &|_| {});
    shot("2-textos", &|p| p.open_drawer(3));
    shot("3-codigo", &|p| p.open_drawer(4));
    shot("4-imagenes", &|p| p.open_drawer(6));
    shot("5-meses", &|p| {
        p.open_drawer(6);
        open_months(p);
    });
    shot("6-salto", &|p| {
        p.open_drawer(6);
        for _ in 0..4 {
            p.key(Key::PageDown);
        }
    });
    shot("7-buscar", &|p| {
        p.typed("andino");
        p.open_drawer(3);
    });
    shot("8-buscar-meses", &|p| {
        p.typed("andino");
        p.open_drawer(3);
        open_months(p);
    });
    shot("10-favoritos-vacio", &|p| p.open_drawer(1));
    // Adds some favourites for the picture and takes them out again.
    let favorites = |p: &mut Panel| {
        for _ in 0..6 {
            p.key(Key::Favorite);
            p.key(Key::Down);
        }
        p.toast = None;
    };
    shot("11-todo-con-favoritos", &favorites);
    shot("12-favoritos", &|p| p.open_drawer(1));
    shot("13-quitar-favoritos", &|p| {
        p.open_drawer(1);
        for _ in 0..6 {
            p.key(Key::Delete);
        }
    });
    for (id, _) in theme::choices().skip(1) {
        let shot = |name: &str, prepare: &dyn Fn(&mut Panel)| {
            shot(&format!("tema-{id}-{name}"), &|p| {
                p.theme = theme::find(id);
                prepare(p);
            });
        };
        shot("1", &|_| {});
        shot("2", &|p| p.open_drawer(4));
        shot("3", &|p| p.open_drawer(6));
        shot("4", &|p| {
            p.open_drawer(3);
            open_months(p);
        });
        shot("5", &|p| {
            p.typed("andino");
            p.open_drawer(2);
            p.toast = Some(Toast::notice(lang::text().deleted));
        });
    }
    shot("9-sin-resultados", &|p| {
        p.typed("zqxw");
    });
}

type Prepare<'a> = &'a dyn Fn(&mut Panel);

fn for_readme(shot: &dyn Fn(&str, Prepare), open_months: Prepare) {
    let themed = |name: &str, id: &str, prepare: Prepare| {
        shot(name, &|p| {
            p.theme = theme::find(id);
            prepare(p);
        });
    };
    // Favourites stay in the made-up history for the other pictures.
    shot("favorites", &|p| {
        if p.count(1) == 0 {
            for downs in [1, 2, 1, 2, 3, 2] {
                for _ in 0..downs {
                    p.key(Key::Down);
                }
                p.key(Key::Favorite);
            }
        }
        p.toast = None;
        p.open_drawer(1);
    });
    for (id, _) in theme::choices().skip(1) {
        themed(&format!("theme-{id}"), id, &|p| p.open_drawer(if id == "original" { 0 } else { 4 }));
        themed(&format!("theme-{id}-images"), id, &|p| p.open_drawer(6));
        themed(&format!("theme-{id}-all"), id, &|_| {});
    }
    shot("search", &|p| {
        p.typed("cafe");
    });
    shot("months", &|p| {
        p.open_drawer(3);
        open_months(p);
    });
    // The animation, frame by frame.
    let downs = |p: &mut Panel, n: usize| (0..n).for_each(|_| _ = p.key(Key::Down));
    for n in 0..4 {
        shot(&format!("anim-1{n}"), &|p| downs(p, n));
    }
    for (i, typed) in ["c", "ca", "caf", "cafe"].into_iter().enumerate() {
        shot(&format!("anim-2{i}"), &|p| {
            p.typed(typed);
        });
    }
    shot("anim-24", &|p| {
        p.typed("cafe");
        downs(p, 1);
    });
    for (i, drawer) in [2, 4, 5, 6].into_iter().enumerate() {
        shot(&format!("anim-3{i}"), &|p| p.open_drawer(drawer));
    }
    for (i, id) in ["noche", "lienzo", "vivo", "contraste", "tintes"].into_iter().enumerate() {
        themed(&format!("anim-4{i}"), id, &|p| p.open_drawer(6));
    }
}
