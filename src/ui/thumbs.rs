//! Thumbnails on screen, decrypted and decoded in memory by a background thread so
//! scrolling never waits for them. A limited number is kept.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use super::render::Renderer;
use crate::clipboard::image::decode_png;
use crate::store::{ImageVariant, Store};

/// About 200 KB each; one screen shows ten at most.
const MAX_KEPT: usize = 60;

pub struct Pixels {
    pub width: u32,
    pub height: u32,
    /// Premultiplied BGRA.
    pub data: Vec<u8>,
}

struct Kept {
    /// `None`: the file is missing or damaged; it is not asked for again.
    bitmap: Option<ID2D1Bitmap>,
    used: u64,
}

pub struct Thumbs {
    wanted: Sender<Vec<String>>,
    decoded: Receiver<(String, Option<Pixels>)>,
    asked: Vec<String>,
    kept: HashMap<String, Kept>,
    clock: u64,
}

impl Thumbs {
    /// `on_ready` runs in the background thread after each picture.
    pub fn new(store: Arc<Mutex<Store>>, on_ready: impl Fn() + Send + 'static) -> Thumbs {
        let (wanted, wanted_rx) = mpsc::channel::<Vec<String>>();
        let (decoded_tx, decoded) = mpsc::channel();
        let _ = thread::Builder::new().name("thumbnails".into()).spawn(move || {
            let mut next = wanted_rx.recv();
            while let Ok(ids) = next {
                next = Err(mpsc::RecvError);
                for id in ids {
                    let pixels = load(&store, &id);
                    if decoded_tx.send((id, pixels)).is_err() {
                        return;
                    }
                    on_ready();
                    // Scrolled on meanwhile: forget the rest and take the newest request.
                    if let Some(newer) = wanted_rx.try_iter().last() {
                        next = Ok(newer);
                        break;
                    }
                }
                if next.is_err() {
                    next = wanted_rx.recv();
                }
            }
        });
        Thumbs { wanted, decoded, asked: Vec::new(), kept: HashMap::new(), clock: 0 }
    }

    /// Asks for the pictures on screen that are not decoded yet.
    pub fn request(&mut self, on_screen: Vec<String>) {
        self.clock += 1;
        let mut missing = Vec::new();
        for id in on_screen {
            match self.kept.get_mut(&id) {
                Some(kept) => kept.used = self.clock,
                None => missing.push(id),
            }
        }
        if !missing.is_empty() && !missing.iter().all(|id| self.asked.contains(id)) {
            self.asked = missing.clone();
            let _ = self.wanted.send(missing);
        }
    }

    /// Takes what the background thread finished. Returns whether there was anything.
    pub fn receive(&mut self, renderer: &Renderer) -> bool {
        let mut any = false;
        while let Ok((id, pixels)) = self.decoded.try_recv() {
            let bitmap = pixels.and_then(|p| renderer.bitmap(p.width, p.height, &p.data).ok());
            self.asked.retain(|a| *a != id);
            self.kept.insert(id, Kept { bitmap, used: self.clock });
            any = true;
        }
        while self.kept.len() > MAX_KEPT {
            let Some(oldest) = self.kept.iter().min_by_key(|(_, k)| k.used).map(|(id, _)| id.clone()) else { break };
            self.kept.remove(&oldest);
        }
        any
    }

    pub fn get(&self, id: &str) -> Option<ID2D1Bitmap> {
        self.kept.get(id)?.bitmap.clone()
    }
}

/// Decrypts and decodes one thumbnail.
pub fn load(store: &Mutex<Store>, id: &str) -> Option<Pixels> {
    let png = store.lock().unwrap_or_else(|e| e.into_inner()).read_image(id, ImageVariant::Thumb).ok()?;
    let image = decode_png(&png)?;
    let (width, height) = image.dimensions();
    let mut data = image.into_raw();
    for pixel in data.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *pixel;
        let premultiply = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
        *pixel = [premultiply(b), premultiply(g), premultiply(r), a];
    }
    Some(Pixels { width, height, data })
}
