//! Background housekeeping: finishing deletes once undo is no longer possible,
//! the optional image limit, and classifying again when the rules change.
//! Nothing here removes history unless the user deleted it or set a limit.

use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::Duration;

use crate::classify::{self, Content, RULES_VERSION};
use crate::clipboard::now_ms;
use crate::settings::Settings;
use crate::store::{self, Store};

/// How long «Deshacer» is offered after deleting.
pub const UNDO_MS: i64 = 5_000;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const IMAGE_LIMIT_CHECK: Duration = Duration::from_secs(60 * 60);
const RECLASSIFY_BATCH: u64 = 500;
const RULES_VERSION_KEY: &str = "rules_version";

fn lock(store: &Mutex<Store>) -> std::sync::MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs once at start, then keeps applying the image limit every hour.
pub fn start(
    store: Arc<Mutex<Store>>,
    settings: Arc<RwLock<Settings>>,
    on_changed: impl Fn() + Send + 'static,
) {
    // Deletes left pending when the app closed can no longer be undone.
    let _ = lock(&store).purge_deleted(i64::MAX);
    let _ = thread::Builder::new().name("maintenance".into()).spawn(move || {
        let _ = lock(&store).warm_up();
        if reclassify_if_rules_changed(&store).unwrap_or(0) > 0 {
            on_changed();
        }
        loop {
            let limit = settings.read().unwrap_or_else(|e| e.into_inner()).image_limit_days;
            if apply_image_limit(&store, limit).unwrap_or(0) > 0 {
                on_changed();
            }
            thread::sleep(IMAGE_LIMIT_CHECK);
        }
    });
}

/// After a delete: removes it for good once the undo time is over (unless undone).
pub fn purge_later(store: Arc<Mutex<Store>>) {
    let _ = thread::Builder::new().name("purge".into()).spawn(move || {
        thread::sleep(Duration::from_millis(UNDO_MS as u64 + 500));
        let _ = lock(&store).purge_deleted(now_ms() - UNDO_MS);
    });
}

/// Before quitting: pending deletes are made final now.
pub fn purge_now(store: &Mutex<Store>) {
    let _ = lock(store).purge_deleted(i64::MAX);
}

pub fn image_cutoff(days: u32) -> i64 {
    now_ms() - days as i64 * DAY_MS
}

pub fn apply_image_limit(store: &Mutex<Store>, days: Option<u32>) -> store::Result<usize> {
    match days {
        Some(days) => lock(store).remove_images_before(image_cutoff(days)),
        None => Ok(0),
    }
}

/// Returns how many items changed drawer.
fn reclassify_if_rules_changed(store: &Mutex<Store>) -> store::Result<u64> {
    let stored = lock(store).setting(RULES_VERSION_KEY)?.and_then(|v| v.parse::<u32>().ok());
    let changed = match stored {
        Some(v) if v >= RULES_VERSION => return Ok(0),
        // A new history, or one classified before versions existed: already current.
        None => 0,
        Some(_) => reclassify_all(store)?,
    };
    lock(store).set_setting(RULES_VERSION_KEY, &RULES_VERSION.to_string())?;
    Ok(changed)
}

/// Classifies every text again, in batches so captures are not held up.
pub fn reclassify_all(store: &Mutex<Store>) -> store::Result<u64> {
    let mut after = 0;
    let mut changed = 0;
    loop {
        let (last, n) = lock(store).reclassify_batch(after, RECLASSIFY_BATCH, |text, exe| {
            classify::classify(Content::Text(text), exe)
        })?;
        changed += n;
        match last {
            Some(last) => after = last,
            None => return Ok(changed),
        }
    }
}
