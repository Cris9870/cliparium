//! Encrypted history database (SQLCipher). The search index lives in the same
//! encrypted file, so content and index are protected by the same key.
//! Images are encrypted files next to the database (see [`crate::crypto::FileCipher`]).

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::types::Value;
use rusqlite::{Connection, ErrorCode, OptionalExtension, params, params_from_iter};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use zeroize::Zeroizing;

use crate::classify::{self, Drawer};
use crate::crypto::{FileCipher, Key, KeyError, OpenFileError};

pub const DB_FILE: &str = "history.db";
pub const IMAGES_DIR: &str = "images";

/// Only the start of very long texts goes into the search index; the full text is kept.
pub const INDEX_MAX_BYTES: usize = 100 * 1024;

const SCHEMA_V1: &str = "
CREATE TABLE items (
    id            INTEGER PRIMARY KEY,
    drawer        INTEGER NOT NULL,
    content       TEXT    NOT NULL,      -- full text, or the image file id
    normalized    TEXT    NOT NULL,      -- lowercase, no accents, capped at INDEX_MAX_BYTES
    source_exe    TEXT,
    source_name   TEXT,
    width         INTEGER,
    height        INTEGER,
    hash          BLOB    NOT NULL UNIQUE,
    first_copied  INTEGER NOT NULL,      -- Unix ms, UTC
    last_copied   INTEGER NOT NULL,
    copy_count    INTEGER NOT NULL DEFAULT 1,
    manual_drawer INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX items_by_last ON items (last_copied DESC);
CREATE INDEX items_by_drawer_last ON items (drawer, last_copied DESC);

CREATE VIRTUAL TABLE items_fts USING fts5 (
    normalized, content = 'items', content_rowid = 'id', tokenize = 'trigram'
);
CREATE TRIGGER items_ai AFTER INSERT ON items BEGIN
    INSERT INTO items_fts (rowid, normalized) VALUES (new.id, new.normalized);
END;
CREATE TRIGGER items_ad AFTER DELETE ON items BEGIN
    INSERT INTO items_fts (items_fts, rowid, normalized) VALUES ('delete', old.id, old.normalized);
END;
CREATE TRIGGER items_au AFTER UPDATE OF normalized ON items BEGIN
    INSERT INTO items_fts (items_fts, rowid, normalized) VALUES ('delete', old.id, old.normalized);
    INSERT INTO items_fts (rowid, normalized) VALUES (new.id, new.normalized);
END;
";

const SCHEMA_V2: &str = "
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
";

/// Ties on `last_copied` are broken by id, so the list order is total and stable.
const SCHEMA_V3: &str = "
DROP INDEX items_by_last;
DROP INDEX items_by_drawer_last;
CREATE INDEX items_by_last ON items (last_copied DESC, id DESC);
CREATE INDEX items_by_drawer_last ON items (drawer, last_copied DESC, id DESC);
";

/// Deleting has two steps so it can be undone: the row is marked, and purged
/// (row and image files) once the undo time is over, or at the next start.
const SCHEMA_V4: &str = "
ALTER TABLE items ADD COLUMN deleted_at INTEGER;
";

/// Covering indexes: listing, grouping and counting read only the index, never
/// the rows with the full text (which SQLCipher would have to decrypt).
const SCHEMA_V5: &str = "
DROP INDEX items_by_last;
DROP INDEX items_by_drawer_last;
CREATE INDEX items_by_last ON items (last_copied DESC, id DESC, drawer, deleted_at);
CREATE INDEX items_by_drawer_last ON items (drawer, last_copied DESC, id DESC, deleted_at);
";

/// Favourites, in the order they were added. The index holds only them, so the
/// indexes of the whole history stay as they are.
const SCHEMA_V6: &str = "
ALTER TABLE items ADD COLUMN favorite_at INTEGER;
CREATE INDEX items_by_favorite ON items (favorite_at, id, drawer, deleted_at) WHERE favorite_at IS NOT NULL;
";

/// «Datos» (5) is no longer a drawer: its items become texts (2).
const SCHEMA_V7: &str = "UPDATE items SET drawer = 2 WHERE drawer = 5;";

const MIGRATIONS: &[&str] = &[SCHEMA_V1, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4, SCHEMA_V5, SCHEMA_V6, SCHEMA_V7];

/// Decrypted pages kept in memory (KiB, as SQLite expects it negative). Large enough
/// for a 100,000-item history, so searching does not decrypt the file again each time.
const CACHE_KIB: i64 = 64 * 1024;

/// Characters of an item sent to the interface; the list shows two lines at most.
const PREVIEW_CHARS: i64 = 400;

#[derive(Debug)]
pub enum StoreError {
    /// The file exists but this key does not open it.
    WrongKey,
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    Crypto,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::WrongKey => write!(
                f,
                "La clave no abre el historial. No se ha tocado ningún archivo."
            ),
            // SQLite and I/O error messages never include row content.
            StoreError::Sqlite(e) => write!(f, "Error de la base de datos: {e}"),
            StoreError::Io(e) => write!(f, "Error al leer o guardar un archivo: {e}"),
            StoreError::Crypto => write!(f, "No se pudo cifrar o descifrar un archivo."),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Sqlite(e)
    }
}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        StoreError::Io(e)
    }
}

impl From<KeyError> for StoreError {
    fn from(_: KeyError) -> Self {
        StoreError::Crypto
    }
}

impl From<OpenFileError> for StoreError {
    fn from(_: OpenFileError) -> Self {
        StoreError::Crypto
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

pub struct NewItem<'a> {
    pub drawer: Drawer,
    /// Full text, or the image file id returned by [`Store::write_image_files`].
    pub content: &'a str,
    /// Text that search matches against; already normalized with [`normalize`].
    pub normalized: &'a str,
    pub source_exe: Option<&'a str>,
    pub source_name: Option<&'a str>,
    pub size: Option<(u32, u32)>,
    pub hash: [u8; 32],
    pub copied_at: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    Inserted(i64),
    /// Already in the history: moved to the top and its counter increased.
    Repeated(i64),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub total: u64,
    /// Indexed like [`Drawer::ALL`].
    pub by_drawer: [u64; 5],
    /// Also counted in their own drawer.
    pub favorites: u64,
}

/// One row of the list, as the interface draws it.
#[derive(Debug)]
pub struct ItemView {
    pub id: i64,
    pub drawer: i64,
    /// Start of the text, trimmed; links without `http(s)://`. Empty for images.
    pub preview: String,
    /// Image file id, for [`Store::read_image`].
    pub image: Option<String>,
    /// «Captura», «Diseño», «Foto» or «Imagen».
    pub image_label: Option<&'static str>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// The preview is a CSS colour to show as a swatch.
    pub color: bool,
    pub last_copied: i64,
    pub favorite: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GroupKind {
    Today,
    Yesterday,
    Month { year: i32, month: u32 },
    /// The only group of «Favoritos», which has no title.
    Favorites,
}

#[derive(Debug)]
pub struct Group {
    pub kind: GroupKind,
    pub count: u64,
}

/// What the interface needs to size the virtual list without loading items.
#[derive(Debug, Default)]
pub struct Layout {
    pub total: u64,
    /// Newest first, local time; empty groups are left out. «Favoritos» is a single group.
    pub groups: Vec<Group>,
    /// Positions (in list order) of images shown in «Todo» and «Favoritos», which use taller rows.
    pub tall: Vec<u64>,
}

/// What the user typed in the search box, ready for SQL. Every word must appear,
/// in any part of a word: words of 3+ characters use the trigram index; shorter
/// ones (which trigrams cannot match) use `LIKE`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Search {
    /// FTS5 query: each long word as a quoted phrase, so nothing typed is FTS syntax.
    fts: Option<String>,
    /// `LIKE` patterns with `%`, `_` and `\` escaped.
    likes: Vec<String>,
}

impl Search {
    pub fn new(query: &str) -> Search {
        let normalized = normalize(query);
        let mut phrases = Vec::new();
        let mut likes = Vec::new();
        for word in normalized.split_whitespace() {
            if word.chars().count() >= 3 {
                phrases.push(format!("\"{}\"", word.replace('"', "\"\"")));
            } else {
                let escaped: String = word
                    .chars()
                    .flat_map(|c| match c {
                        '%' | '_' | '\\' => vec!['\\', c],
                        c => vec![c],
                    })
                    .collect();
                likes.push(format!("%{escaped}%"));
            }
        }
        Search { fts: (!phrases.is_empty()).then(|| phrases.join(" ")), likes }
    }

    pub fn is_empty(&self) -> bool {
        self.fts.is_none() && self.likes.is_empty()
    }
}

/// Which rows the list shows: a drawer (`None` is «Todo»), or only the favourites,
/// and an optional search.
#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub drawer: Option<Drawer>,
    /// Favourites are listed in the order they were added, so each keeps its place.
    pub favorites: bool,
    pub search: Search,
}

impl Filter {
    pub fn drawer(drawer: Option<Drawer>) -> Filter {
        Filter { drawer, ..Filter::default() }
    }

    pub fn favorites(search: Search) -> Filter {
        Filter { drawer: None, favorites: true, search }
    }

    fn order(&self) -> &'static str {
        if self.favorites { "favorite_at, id" } else { "last_copied DESC, id DESC" }
    }

    /// SQL condition on the `items` row aliased `alias`, and its parameters in order.
    fn condition(&self, alias: &str, params: &mut Vec<Value>) -> String {
        let mut parts = vec![format!("{alias}.deleted_at IS NULL")];
        if let Some(drawer) = self.drawer {
            parts.push(format!("{alias}.drawer = ?"));
            params.push(Value::Integer(drawer.id()));
        }
        if self.favorites {
            parts.push(format!("{alias}.favorite_at IS NOT NULL"));
        }
        if let Some(fts) = &self.search.fts {
            parts.push(format!("{alias}.id IN (SELECT rowid FROM items_fts WHERE items_fts MATCH ?)"));
            params.push(Value::Text(fts.clone()));
        }
        for like in &self.search.likes {
            parts.push(format!("{alias}.normalized LIKE ? ESCAPE '\\'"));
            params.push(Value::Text(like.clone()));
        }
        parts.join(" AND ")
    }
}

/// Everything the interface needs to draw a drawer, from one pass over the matches.
#[derive(Debug)]
pub struct Overview {
    pub layout: Layout,
    /// Matches per drawer (all items when not searching).
    pub counts: Counts,
    /// Items in the history, searching or not.
    pub history_total: u64,
}

#[derive(Clone, Copy)]
pub enum ImageVariant {
    Full,
    Thumb,
}

pub struct Store {
    conn: Connection,
    images_dir: PathBuf,
    files: FileCipher,
}

impl Store {
    /// Opens (or creates) the history in `dir`.
    pub fn open(dir: &Path, key: &Key) -> Result<Store> {
        let conn = Connection::open(dir.join(DB_FILE))?;
        // SQLCipher's own diagnostics go to stderr; keep the app silent.
        conn.execute_batch("PRAGMA cipher_log_level = NONE;")?;
        // A raw key skips SQLCipher's passphrase derivation; the key is already random.
        let pragma = Zeroizing::new(format!("PRAGMA key = \"x'{}'\";", key.hex().as_str()));
        conn.execute_batch(&pragma)?;
        match conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)) {
            Ok(_) => {}
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::NotADatabase) => {
                return Err(StoreError::WrongKey);
            }
            Err(e) => return Err(e.into()),
        }
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             PRAGMA secure_delete = ON;",
        )?;
        conn.execute_batch(&format!("PRAGMA cache_size = -{CACHE_KIB};"))?;
        let images_dir = dir.join(IMAGES_DIR);
        fs::create_dir_all(&images_dir)?;
        let store = Store { conn, images_dir, files: key.file_cipher() };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        let version: u32 = self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            self.conn
                .execute_batch(&format!("BEGIN; {sql} PRAGMA user_version = {}; COMMIT;", i + 1))?;
        }
        Ok(())
    }

    /// Saves a copy. A repeat keeps its drawer (including a manual correction),
    /// moves to the top and counts one more copy.
    pub fn save(&self, item: &NewItem<'_>) -> Result<Saved> {
        let (width, height) = item.size.unzip();
        let (id, count): (i64, i64) = self.conn.query_row(
            "INSERT INTO items (drawer, content, normalized, source_exe, source_name,
                                width, height, hash, first_copied, last_copied)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)
             ON CONFLICT (hash) DO UPDATE SET
                 last_copied = max(last_copied, excluded.last_copied),
                 copy_count = copy_count + 1,
                 deleted_at = NULL
             RETURNING id, copy_count",
            params![
                item.drawer.id(),
                item.content,
                item.normalized,
                item.source_exe,
                item.source_name,
                width,
                height,
                item.hash.as_slice(),
                item.copied_at,
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(if count == 1 { Saved::Inserted(id) } else { Saved::Repeated(id) })
    }

    /// Counts one more copy of an existing item, if there is one with this hash.
    /// Lets the capture skip expensive work (PNG encoding) for repeated images.
    pub fn repeat_if_exists(&self, hash: &[u8; 32], copied_at: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "UPDATE items SET last_copied = max(last_copied, ?2), copy_count = copy_count + 1,
                                  deleted_at = NULL
                 WHERE hash = ?1 RETURNING id",
                params![hash.as_slice(), copied_at],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn counts(&self) -> Result<Counts> {
        self.counts_matching(&Search::default())
    }

    /// Per-drawer counts of the items that match `search` (all items if it is empty).
    pub fn counts_matching(&self, search: &Search) -> Result<Counts> {
        let mut params = Vec::new();
        let filter = Filter { search: search.clone(), ..Filter::default() };
        let condition = filter.condition("items", &mut params);
        let mut stmt = self
            .conn
            .prepare_cached(&format!("SELECT drawer, count(*) FROM items WHERE {condition} GROUP BY drawer"))?;
        let mut counts = Counts::default();
        let rows = stmt.query_map(params_from_iter(params), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
        for row in rows {
            let (drawer, n) = row?;
            if let Some(i) = Drawer::ALL.iter().position(|d| d.id() == drawer) {
                counts.by_drawer[i] = n as u64;
                counts.total += n as u64;
            }
        }
        counts.favorites = self.favorites_layout(search)?.total;
        Ok(counts)
    }

    fn favorites_layout(&self, search: &Search) -> Result<Layout> {
        let filter = Filter::favorites(search.clone());
        let mut params = Vec::new();
        let condition = filter.condition("items", &mut params);
        let mut stmt = self
            .conn
            .prepare_cached(&format!("SELECT drawer FROM items WHERE {condition} ORDER BY {}", filter.order()))?;
        let mut rows = stmt.query(params_from_iter(params))?;
        let mut layout = Layout::default();
        while let Some(row) = rows.next()? {
            if row.get::<_, i64>(0)? == Drawer::Images.id() {
                layout.tall.push(layout.total);
            }
            layout.total += 1;
        }
        if layout.total > 0 {
            layout.groups.push(Group { kind: GroupKind::Favorites, count: layout.total });
        }
        Ok(layout)
    }

    /// Group sizes and tall rows of the list.
    pub fn layout(&self, filter: &Filter) -> Result<Layout> {
        Ok(self.overview(filter)?.layout)
    }

    /// Layout of the open drawer plus the counts of every drawer, from one scan of
    /// the items that match the search (the drawer is filtered here, not in SQL).
    pub fn overview(&self, filter: &Filter) -> Result<Overview> {
        let (today, yesterday): (i64, i64) = self.conn.query_row(
            "SELECT CAST(strftime('%s', 'now', 'localtime', 'start of day', 'utc') AS INTEGER) * 1000,
                    CAST(strftime('%s', 'now', 'localtime', 'start of day', '-1 day', 'utc') AS INTEGER) * 1000",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut params = Vec::new();
        let matching = Filter { search: filter.search.clone(), ..Filter::default() };
        let condition = matching.condition("items", &mut params);
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT last_copied, drawer FROM items WHERE {condition} ORDER BY last_copied DESC, id DESC"
        ))?;
        let mut rows = stmt.query(params_from_iter(params))?;

        let mut layout = Layout::default();
        let mut counts = Counts::default();
        // Rows come newest first, so the month only ever moves back.
        let mut back = 0;
        let mut month = self.month_start(back)?;
        while let Some(row) = rows.next()? {
            let (at, item_drawer): (i64, i64) = (row.get(0)?, row.get(1)?);
            if let Some(i) = Drawer::ALL.iter().position(|d| d.id() == item_drawer) {
                counts.by_drawer[i] += 1;
                counts.total += 1;
            }
            if filter.favorites || filter.drawer.is_some_and(|d| d.id() != item_drawer) {
                continue;
            }
            let kind = if at >= today {
                GroupKind::Today
            } else if at >= yesterday {
                GroupKind::Yesterday
            } else {
                while at < month.0 {
                    back += 1;
                    month = self.month_start(back)?;
                }
                GroupKind::Month { year: month.1, month: month.2 }
            };
            match layout.groups.last_mut() {
                Some(g) if g.kind == kind => g.count += 1,
                _ => layout.groups.push(Group { kind, count: 1 }),
            }
            if filter.drawer.is_none() && item_drawer == Drawer::Images.id() {
                layout.tall.push(layout.total);
            }
            layout.total += 1;
        }
        let favorites = self.favorites_layout(&filter.search)?;
        counts.favorites = favorites.total;
        if filter.favorites {
            layout = favorites;
        }
        let history_total = if filter.search.is_empty() {
            counts.total
        } else {
            self.conn.query_row("SELECT count(*) FROM items WHERE deleted_at IS NULL", [], |r| r.get::<_, i64>(0))?
                as u64
        };
        Ok(Overview { layout, counts, history_total })
    }

    /// Start (Unix ms), year and month of the local month `back` months before this one.
    fn month_start(&self, back: u32) -> Result<(i64, i32, u32)> {
        let offset = format!("-{back} months");
        Ok(self.conn.query_row(
            "SELECT CAST(strftime('%s', 'now', 'localtime', 'start of month', ?1, 'utc') AS INTEGER) * 1000,
                    CAST(strftime('%Y', 'now', 'localtime', 'start of month', ?1) AS INTEGER),
                    CAST(strftime('%m', 'now', 'localtime', 'start of month', ?1) AS INTEGER)",
            [offset],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?)
    }

    /// Rows `offset .. offset + limit` of the list, in its order.
    pub fn items(&self, filter: &Filter, offset: u64, limit: u64) -> Result<Vec<ItemView>> {
        let mut params = vec![Value::Integer(PREVIEW_CHARS)];
        let condition = filter.condition("items", &mut params);
        params.extend([Value::Integer(limit as i64), Value::Integer(offset as i64)]);
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT id, drawer, substr(content, 1, ?), width, height, source_exe, last_copied,
                    favorite_at IS NOT NULL
             FROM items
             WHERE {condition}
             ORDER BY {}
             LIMIT ? OFFSET ?",
            filter.order()
        ))?;
        let rows = stmt.query_map(
            params_from_iter(params),
            |r| {
                let drawer_id: i64 = r.get(1)?;
                let content: String = r.get(2)?;
                let source_exe: Option<String> = r.get(5)?;
                let view = item_view(
                    r.get(0)?,
                    drawer_id,
                    content,
                    (r.get(3)?, r.get(4)?),
                    source_exe.as_deref(),
                    r.get(6)?,
                );
                Ok(ItemView { favorite: r.get(7)?, ..view })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Drawer and full content (text, or image file id) of one item.
    pub fn content(&self, id: i64) -> Result<Option<(Drawer, String)>> {
        Ok(self
            .conn
            .query_row("SELECT drawer, content FROM items WHERE id = ?1 AND deleted_at IS NULL", [id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })
            .optional()?
            .and_then(|(drawer, content)| Some((Drawer::from_id(drawer)?, content))))
    }

    /// Position of item `id` in the filtered list, if it is there.
    pub fn index_of(&self, filter: &Filter, id: i64) -> Result<Option<u64>> {
        let mut params = Vec::new();
        let inner = filter.condition("o", &mut params);
        params.push(Value::Integer(id));
        let outer = filter.condition("i", &mut params);
        let before = if filter.favorites {
            "o.favorite_at < i.favorite_at OR (o.favorite_at = i.favorite_at AND o.id < i.id)"
        } else {
            "o.last_copied > i.last_copied OR (o.last_copied = i.last_copied AND o.id > i.id)"
        };
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT (SELECT count(*) FROM items o
                             WHERE {inner} AND ({before}))
                     FROM items i WHERE i.id = ? AND {outer}"
                ),
                params_from_iter(params),
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .map(|n| n as u64))
    }

    /// Reads the whole table once so its pages are decrypted into the cache before
    /// the first search, instead of during it.
    pub fn warm_up(&self) -> Result<()> {
        self.conn.query_row("SELECT max(length(normalized)) FROM items", [], |_| Ok(()))?;
        self.counts()?;
        Ok(())
    }

    // ------------------------------------------------------------ deleting

    /// Hides an item until [`Store::undo_delete`] or [`Store::purge_deleted`].
    pub fn delete(&self, id: i64, now: i64) -> Result<bool> {
        Ok(self
            .conn
            .execute("UPDATE items SET deleted_at = ?2 WHERE id = ?1 AND deleted_at IS NULL", params![id, now])?
            > 0)
    }

    pub fn undo_delete(&self, id: i64) -> Result<bool> {
        Ok(self
            .conn
            .execute("UPDATE items SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL", [id])?
            > 0)
    }

    /// The most recent item, for «Borrar lo último copiado».
    pub fn latest(&self) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM items WHERE deleted_at IS NULL ORDER BY last_copied DESC, id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Removes for good the items deleted at or before `before`, with their image files.
    pub fn purge_deleted(&self, before: i64) -> Result<usize> {
        self.remove_where("deleted_at IS NOT NULL AND deleted_at <= ?1", before)
    }

    // ------------------------------------------------------------ favourites

    /// When an item was added to «Favoritos», if it is there.
    pub fn favorite_at(&self, id: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row("SELECT favorite_at FROM items WHERE id = ?1", [id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    /// Adds an item at the end of «Favoritos», even if the clock has gone back.
    pub fn add_favorite(&self, id: i64, now: i64) -> Result<bool> {
        let last: Option<i64> = self.conn.query_row(
            "SELECT max(favorite_at) FROM items WHERE favorite_at IS NOT NULL",
            [],
            |r| r.get(0),
        )?;
        self.set_favorite(id, Some(last.map_or(now, |last| now.max(last + 1))))
    }

    /// Puts an item back in its place in «Favoritos» or takes it out (`None`).
    pub fn set_favorite(&self, id: i64, at: Option<i64>) -> Result<bool> {
        Ok(self
            .conn
            .execute("UPDATE items SET favorite_at = ?2 WHERE id = ?1 AND deleted_at IS NULL", params![id, at])?
            > 0)
    }

    // ------------------------------------------------------------ image limit

    /// Images last copied before `cutoff` (the image limit in settings). Favourites stay.
    pub fn count_images_before(&self, cutoff: i64) -> Result<u64> {
        Ok(self.conn.query_row(
            "SELECT count(*) FROM items WHERE drawer = ?1 AND last_copied < ?2 AND deleted_at IS NULL
                    AND favorite_at IS NULL",
            params![Drawer::Images.id(), cutoff],
            |r| r.get::<_, i64>(0),
        )? as u64)
    }

    /// Removes for good the images last copied before `cutoff`, except favourites.
    pub fn remove_images_before(&self, cutoff: i64) -> Result<usize> {
        self.remove_where(&format!("drawer = {} AND last_copied < ?1 AND favorite_at IS NULL", Drawer::Images.id()), cutoff)
    }

    fn remove_where(&self, condition: &str, param: i64) -> Result<usize> {
        let removed: Vec<(i64, String)> = {
            let mut stmt = self
                .conn
                .prepare(&format!("DELETE FROM items WHERE {condition} RETURNING drawer, content"))?;
            let rows = stmt.query_map([param], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for (drawer, content) in &removed {
            if *drawer == Drawer::Images.id() {
                self.remove_image_files(content);
            }
        }
        Ok(removed.len())
    }

    /// «Borrar todo el historial»: every item and image file. Settings and the key stay.
    pub fn clear_all(&self) -> Result<()> {
        self.conn.execute("DELETE FROM items", [])?;
        if let Ok(entries) = fs::read_dir(&self.images_dir) {
            for entry in entries.flatten() {
                let _ = fs::remove_file(entry.path());
            }
        }
        // Give the freed pages back and leave no old pages in the WAL.
        self.conn.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    /// Bytes on disk: database, its WAL and the image files.
    pub fn disk_usage(&self) -> u64 {
        let size = |p: &Path| fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let dir = self.images_dir.parent().unwrap_or(Path::new("."));
        let db: u64 = ["", "-wal", "-shm"].iter().map(|suffix| size(&dir.join(format!("{DB_FILE}{suffix}")))).sum();
        let images: u64 = fs::read_dir(&self.images_dir)
            .map(|entries| entries.flatten().map(|e| size(&e.path())).sum())
            .unwrap_or(0);
        db + images
    }

    // ------------------------------------------------------------ drawers

    /// «Mover a…»: a manual correction, which reclassifying never overrides.
    /// Images stay images and texts never become images.
    pub fn move_to(&self, id: i64, drawer: Drawer) -> Result<bool> {
        if drawer == Drawer::Images {
            return Ok(false);
        }
        Ok(self.conn.execute(
            "UPDATE items SET drawer = ?2, manual_drawer = 1
             WHERE id = ?1 AND drawer != ?3 AND deleted_at IS NULL",
            params![id, drawer.id(), Drawer::Images.id()],
        )? > 0)
    }

    /// Classifies again up to `limit` texts with id above `after` that were not
    /// corrected by hand. Returns the last id seen (`None` when there are no more)
    /// and how many changed drawer. Batches keep the database free for captures.
    pub fn reclassify_batch(
        &self,
        after: i64,
        limit: u64,
        classify: impl Fn(&str, Option<&str>) -> Drawer,
    ) -> Result<(Option<i64>, u64)> {
        let rows: Vec<(i64, i64, String, Option<String>)> = {
            let mut stmt = self.conn.prepare_cached(
                "SELECT id, drawer, content, source_exe FROM items
                 WHERE id > ?1 AND manual_drawer = 0 AND drawer != ?2
                 ORDER BY id LIMIT ?3",
            )?;
            let rows = stmt.query_map(params![after, Drawer::Images.id(), limit as i64], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut changed = 0;
        for (id, drawer, content, source_exe) in &rows {
            let new = classify(content, source_exe.as_deref());
            if new.id() != *drawer && new != Drawer::Images {
                self.conn.execute("UPDATE items SET drawer = ?2 WHERE id = ?1", params![id, new.id()])?;
                changed += 1;
            }
        }
        Ok((rows.last().map(|r| r.0), changed))
    }

    /// Encrypts and writes an image and its thumbnail; returns the new file id.
    /// Call [`Store::save`] next with that id as `content`, and
    /// [`Store::remove_image_files`] if saving fails.
    pub fn write_image_files(&self, png: &[u8], thumb_png: &[u8]) -> Result<String> {
        let mut raw = [0u8; 16];
        getrandom::fill(&mut raw).map_err(|_| StoreError::Crypto)?;
        let id: String = raw.iter().map(|b| format!("{b:02x}")).collect();
        let written = self
            .write_sealed(&image_file_name(&id, ImageVariant::Full), png)
            .and_then(|_| self.write_sealed(&image_file_name(&id, ImageVariant::Thumb), thumb_png));
        if let Err(e) = written {
            self.remove_image_files(&id);
            return Err(e);
        }
        Ok(id)
    }

    pub fn read_image(&self, id: &str, variant: ImageVariant) -> Result<Zeroizing<Vec<u8>>> {
        let name = image_file_name(id, variant);
        let sealed = fs::read(self.images_dir.join(&name))?;
        Ok(self.files.open(&name, &sealed)?)
    }

    pub fn remove_image_files(&self, id: &str) {
        for variant in [ImageVariant::Full, ImageVariant::Thumb] {
            // Missing files are fine: this also cleans up after a partial write.
            let _ = fs::remove_file(self.images_dir.join(image_file_name(id, variant)));
        }
    }

    fn write_sealed(&self, name: &str, plain: &[u8]) -> Result<()> {
        let sealed = self.files.seal(name, plain)?;
        // Only ciphertext ever touches the disk, including the temporary file.
        let tmp = self.images_dir.join(format!("{name}.tmp"));
        fs::write(&tmp, &sealed)?;
        fs::rename(&tmp, self.images_dir.join(name)).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })?;
        Ok(())
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

fn item_view(
    id: i64,
    drawer: i64,
    content: String,
    (width, height): (Option<u32>, Option<u32>),
    source_exe: Option<&str>,
    last_copied: i64,
) -> ItemView {
    if drawer == Drawer::Images.id() {
        return ItemView {
            id,
            drawer,
            preview: String::new(),
            image: Some(content),
            image_label: Some(crate::source::image_label(source_exe)),
            width,
            height,
            color: false,
            last_copied,
            favorite: false,
        };
    }
    let mut preview = content.trim();
    if drawer == Drawer::Links.id() {
        for scheme in ["https://", "http://"] {
            // `get`: the text may have a multi-byte character right at that point.
            if preview.get(..scheme.len()).is_some_and(|start| start.eq_ignore_ascii_case(scheme)) {
                preview = &preview[scheme.len()..];
            }
        }
    }
    ItemView {
        id,
        drawer,
        color: drawer == Drawer::Code.id() && classify::is_color(preview),
        preview: preview.to_string(),
        image: None,
        image_label: None,
        width,
        height,
        last_copied,
        favorite: false,
    }
}

fn image_file_name(id: &str, variant: ImageVariant) -> String {
    match variant {
        ImageVariant::Full => format!("{id}.png.enc"),
        ImageVariant::Thumb => format!("{id}.thumb.enc"),
    }
}

/// Lowercase, without accents, capped at [`INDEX_MAX_BYTES`] on a char boundary.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len().min(INDEX_MAX_BYTES));
    for c in text.nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase) {
        if out.len() + c.len_utf8() > INDEX_MAX_BYTES {
            break;
        }
        out.push(c);
    }
    out
}

/// Identity used to detect repeats. The kind tag keeps a text from ever
/// colliding with an image that happens to have the same bytes.
pub fn content_hash(kind: ContentKind, bytes: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update([kind as u8]);
    h.update(bytes);
    h.finalize().into()
}

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum ContentKind {
    Text = 1,
    Image = 2,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto;

    const SECRET: &str = "texto-secreto-cafe-andino-9f3k";

    fn open_temp() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let key = crypto::load_or_create(dir.path(), false).unwrap();
        let store = Store::open(dir.path(), &key).unwrap();
        (dir, store)
    }

    fn text_item<'a>(text: &'a str, normalized: &'a str, at: i64) -> NewItem<'a> {
        NewItem {
            drawer: Drawer::Texts,
            content: text,
            normalized,
            source_exe: Some("notepad.exe"),
            source_name: Some("Bloc de notas"),
            size: None,
            hash: content_hash(ContentKind::Text, text.as_bytes()),
            copied_at: at,
        }
    }

    fn row(store: &Store, id: i64) -> (i64, i64, i64) {
        store
            .conn
            .query_row(
                "SELECT first_copied, last_copied, copy_count FROM items WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
    }

    #[test]
    fn repeat_is_not_duplicated() {
        let (_dir, store) = open_temp();
        let n = normalize("Hola");
        let Saved::Inserted(id) = store.save(&text_item("Hola", &n, 1_000)).unwrap() else {
            panic!("first save must insert");
        };
        assert_eq!(store.save(&text_item("Hola", &n, 5_000)).unwrap(), Saved::Repeated(id));
        assert_eq!(row(&store, id), (1_000, 5_000, 2));
        assert_eq!(store.counts().unwrap().total, 1);
    }

    #[test]
    fn repeat_if_exists_bumps_only_known_hashes() {
        let (_dir, store) = open_temp();
        let n = normalize("Hola");
        let item = text_item("Hola", &n, 1);
        assert_eq!(store.repeat_if_exists(&item.hash, 1).unwrap(), None);
        let Saved::Inserted(id) = store.save(&item).unwrap() else { panic!() };
        assert_eq!(store.repeat_if_exists(&item.hash, 9).unwrap(), Some(id));
        assert_eq!(row(&store, id), (1, 9, 2));
    }

    #[test]
    fn repeat_keeps_manual_drawer() {
        let (_dir, store) = open_temp();
        let n = normalize("Hola");
        let Saved::Inserted(id) = store.save(&text_item("Hola", &n, 1)).unwrap() else {
            panic!()
        };
        store
            .conn
            .execute("UPDATE items SET drawer = 3, manual_drawer = 1 WHERE id = ?1", [id])
            .unwrap();
        store.save(&text_item("Hola", &n, 2)).unwrap();
        let drawer: i64 =
            store.conn.query_row("SELECT drawer FROM items WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        assert_eq!(drawer, Drawer::Code.id());
    }

    #[test]
    fn counts_by_drawer() {
        let (_dir, store) = open_temp();
        for (i, t) in ["a", "b", "c"].iter().enumerate() {
            let n = normalize(t);
            let mut item = text_item(t, &n, i as i64);
            if *t == "c" {
                item.drawer = Drawer::Links;
            }
            store.save(&item).unwrap();
        }
        let counts = store.counts().unwrap();
        assert_eq!(counts.total, 3);
        assert_eq!(counts.by_drawer, [1, 2, 0, 0, 0]);
    }

    #[test]
    fn trigram_index_finds_part_of_a_word() {
        let (_dir, store) = open_temp();
        let text = "Pedidos en Café-Andino.com";
        let n = normalize(text);
        store.save(&text_item(text, &n, 1)).unwrap();
        let hits: i64 = store
            .conn
            .query_row("SELECT count(*) FROM items_fts WHERE items_fts MATCH '\"andino\"'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(hits, 1);
    }

    #[test]
    fn file_on_disk_is_unreadable() {
        let dir = tempfile::tempdir().unwrap();
        {
            let key = crypto::load_or_create(dir.path(), false).unwrap();
            let store = Store::open(dir.path(), &key).unwrap();
            let n = normalize(SECRET);
            store.save(&text_item(SECRET, &n, 1)).unwrap();
            // Before checkpoint the text sits in the WAL file, which must be encrypted too.
            let wal = fs::read(dir.path().join(format!("{DB_FILE}-wal"))).unwrap();
            assert!(!contains(&wal, SECRET.as_bytes()));
            store.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
        }
        let bytes = fs::read(dir.path().join(DB_FILE)).unwrap();
        assert!(!bytes.starts_with(b"SQLite format 3"));
        assert!(!contains(&bytes, SECRET.as_bytes()));
        assert!(!contains(&bytes, b"secreto"));
        assert!(!contains(&bytes, b"CREATE TABLE"));
    }

    #[test]
    fn other_key_cannot_open() {
        let dir = tempfile::tempdir().unwrap();
        let key = crypto::load_or_create(dir.path(), false).unwrap();
        drop(Store::open(dir.path(), &key).unwrap());
        let other_dir = tempfile::tempdir().unwrap();
        let other = crypto::load_or_create(other_dir.path(), false).unwrap();
        assert!(matches!(Store::open(dir.path(), &other), Err(StoreError::WrongKey)));
        // And the right key still works afterwards.
        assert!(Store::open(dir.path(), &key).is_ok());
    }

    #[test]
    fn reopening_keeps_history_and_settings() {
        let dir = tempfile::tempdir().unwrap();
        let key = crypto::load_or_create(dir.path(), false).unwrap();
        {
            let store = Store::open(dir.path(), &key).unwrap();
            let n = normalize("uno");
            store.save(&text_item("uno", &n, 1)).unwrap();
            store.set_setting("k", "v1").unwrap();
            store.set_setting("k", "v2").unwrap();
        }
        let store = Store::open(dir.path(), &key).unwrap();
        assert_eq!(store.counts().unwrap().total, 1);
        assert_eq!(store.setting("k").unwrap().as_deref(), Some("v2"));
        assert_eq!(store.setting("missing").unwrap(), None);
    }

    #[test]
    fn image_files_are_encrypted_and_readable() {
        let (dir, store) = open_temp();
        let png = b"\x89PNG\r\n\x1a\n full image with secret pixels";
        let thumb = b"\x89PNG\r\n\x1a\n thumb";
        let id = store.write_image_files(png, thumb).unwrap();
        assert_eq!(store.read_image(&id, ImageVariant::Full).unwrap().as_slice(), png);
        assert_eq!(store.read_image(&id, ImageVariant::Thumb).unwrap().as_slice(), thumb);

        let entries: Vec<_> = fs::read_dir(dir.path().join(IMAGES_DIR)).unwrap().collect();
        assert_eq!(entries.len(), 2, "no temporary files left behind");
        for entry in entries {
            let bytes = fs::read(entry.unwrap().path()).unwrap();
            assert!(!contains(&bytes, b"PNG"));
            assert!(!contains(&bytes, b"secret"));
        }

        store.remove_image_files(&id);
        assert!(store.read_image(&id, ImageVariant::Full).is_err());
    }

    fn save_as(store: &Store, text: &str, drawer: Drawer, at: i64) -> i64 {
        let n = normalize(text);
        let mut item = text_item(text, &n, at);
        item.drawer = drawer;
        match store.save(&item).unwrap() {
            Saved::Inserted(id) | Saved::Repeated(id) => id,
        }
    }

    fn local_starts(store: &Store) -> (i64, i64) {
        store
            .conn
            .query_row(
                "SELECT CAST(strftime('%s', 'now', 'localtime', 'start of day', 'utc') AS INTEGER) * 1000,
                        CAST(strftime('%s', 'now', 'localtime', 'start of day', '-1 day', 'utc') AS INTEGER) * 1000",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
    }

    #[test]
    fn layout_groups_by_today_yesterday_and_month() {
        let (_dir, store) = open_temp();
        let (today, yesterday) = local_starts(&store);
        let (two_months_ago, year, month) = store.month_start(2).unwrap();
        let (fourteen_ago, ..) = store.month_start(14).unwrap();
        save_as(&store, "hoy 1", Drawer::Texts, today + 1_000);
        save_as(&store, "hoy 2", Drawer::Links, today + 2_000);
        save_as(&store, "ayer", Drawer::Texts, yesterday + 1_000);
        save_as(&store, "hace dos meses", Drawer::Texts, two_months_ago + 1_000);
        save_as(&store, "hace dos meses b", Drawer::Texts, two_months_ago + 2_000);
        save_as(&store, "hace un año", Drawer::Texts, fourteen_ago + 1_000);

        let layout = store.layout(&Filter::drawer(None)).unwrap();
        assert_eq!(layout.total, 6);
        let groups: Vec<(&GroupKind, u64)> = layout.groups.iter().map(|g| (&g.kind, g.count)).collect();
        assert_eq!(groups.len(), 4);
        assert_eq!(groups[0], (&GroupKind::Today, 2));
        assert_eq!(groups[1], (&GroupKind::Yesterday, 1));
        assert_eq!(groups[2], (&GroupKind::Month { year, month }, 2));
        assert_eq!(groups[3].1, 1);

        let texts = store.layout(&Filter::drawer(Some(Drawer::Texts))).unwrap();
        assert_eq!(texts.total, 5);
        assert_eq!(texts.groups[0].count, 1);
    }

    #[test]
    fn layout_marks_images_in_todo_as_tall() {
        let (_dir, store) = open_temp();
        save_as(&store, "a", Drawer::Texts, 1);
        save_as(&store, "img", Drawer::Images, 2);
        save_as(&store, "b", Drawer::Texts, 3);
        assert_eq!(store.layout(&Filter::drawer(None)).unwrap().tall, vec![1]);
        assert!(store.layout(&Filter::drawer(Some(Drawer::Images))).unwrap().tall.is_empty());
    }

    #[test]
    fn items_are_newest_first_with_previews() {
        let (_dir, store) = open_temp();
        save_as(&store, "  https://Ejemplo.com/ruta  ", Drawer::Links, 10);
        save_as(&store, "#0b6e4f", Drawer::Code, 20);
        let tie_a = save_as(&store, "empate a", Drawer::Texts, 30);
        let tie_b = save_as(&store, "empate b", Drawer::Texts, 30);
        let long = "x".repeat(1_000);
        save_as(&store, &long, Drawer::Texts, 5);

        let items = store.items(&Filter::drawer(None), 0, 10).unwrap();
        let ids: Vec<i64> = items.iter().map(|i| i.id).collect();
        assert_eq!(&ids[..2], &[tie_b, tie_a], "ties: newest id first");
        assert_eq!(items[2].preview, "#0b6e4f");
        assert!(items[2].color);
        assert_eq!(items[3].preview, "Ejemplo.com/ruta");
        assert!(!items[3].color);
        assert_eq!(items[4].preview.chars().count(), PREVIEW_CHARS as usize);

        let page = store.items(&Filter::drawer(None), 1, 2).unwrap();
        assert_eq!(page.iter().map(|i| i.id).collect::<Vec<_>>(), &ids[1..3]);
        assert_eq!(store.items(&Filter::drawer(Some(Drawer::Links)), 0, 10).unwrap().len(), 1);
    }

    #[test]
    fn index_of_follows_list_order() {
        let (_dir, store) = open_temp();
        let old = save_as(&store, "viejo", Drawer::Texts, 1);
        let link = save_as(&store, "ejemplo.com", Drawer::Links, 2);
        save_as(&store, "nuevo", Drawer::Texts, 3);
        assert_eq!(store.index_of(&Filter::drawer(None), old).unwrap(), Some(2));
        assert_eq!(store.index_of(&Filter::drawer(Some(Drawer::Texts)), old).unwrap(), Some(1));
        assert_eq!(store.index_of(&Filter::drawer(Some(Drawer::Links)), link).unwrap(), Some(0));
        assert_eq!(store.index_of(&Filter::drawer(Some(Drawer::Links)), old).unwrap(), None);
    }

    fn found(store: &Store, query: &str) -> Vec<String> {
        let filter = Filter { search: Search::new(query), ..Filter::default() };
        store.items(&filter, 0, 50).unwrap().into_iter().map(|i| i.preview).collect()
    }

    fn search_fixture() -> (tempfile::TempDir, Store) {
        let (dir, store) = open_temp();
        save_as(&store, "https://cafe-andino.com/envios", Drawer::Links, 1);
        save_as(&store, "Reunión con el CAFÉ del centro", Drawer::Texts, 2);
        save_as(&store, "Descuento del 50% en todo", Drawer::Texts, 3);
        save_as(&store, "mi_variable = 1", Drawer::Code, 4);
        save_as(&store, "git status", Drawer::Commands, 5);
        (dir, store)
    }

    #[test]
    fn search_matches_any_part_of_a_word_without_case_or_accents() {
        let (_dir, store) = search_fixture();
        assert_eq!(found(&store, "andino"), vec!["cafe-andino.com/envios"]);
        assert_eq!(found(&store, "REUNION"), vec!["Reunión con el CAFÉ del centro"]);
        assert_eq!(found(&store, "café").len(), 2, "accent typed or not");
        assert_eq!(found(&store, "atus"), vec!["git status"]);
        assert!(found(&store, "inexistente").is_empty());
    }

    #[test]
    fn every_word_must_appear_in_any_order() {
        let (_dir, store) = search_fixture();
        assert_eq!(found(&store, "centro cafe"), vec!["Reunión con el CAFÉ del centro"]);
        assert!(found(&store, "centro andino").is_empty());
    }

    #[test]
    fn short_words_use_like_with_wildcards_escaped() {
        let (_dir, store) = search_fixture();
        assert_eq!(found(&store, "gi"), vec!["git status"]);
        assert_eq!(found(&store, "0%"), vec!["Descuento del 50% en todo"]);
        assert_eq!(found(&store, "_v"), vec!["mi_variable = 1"]);
        assert!(found(&store, "%").len() == 1, "a lone % is literal, not «everything»");
        assert_eq!(found(&store, "gi status"), vec!["git status"], "short and long words together");
    }

    #[test]
    fn search_syntax_is_treated_as_text() {
        let (_dir, store) = search_fixture();
        for query in ["\"", "\"\"\"", "AND", "a OR b", "-git", "git*", "NEAR(a b)", "col:val", "'; DROP", "^st", "(", "\\"] {
            let _ = found(&store, query); // must not fail
        }
        assert_eq!(found(&store, "status\""), Vec::<String>::new());
        assert!(found(&store, "   ").len() == 5, "only spaces means no search");
    }

    #[test]
    fn counts_layout_and_index_follow_the_search() {
        let (_dir, store) = search_fixture();
        let search = Search::new("cafe");
        let counts = store.counts_matching(&search).unwrap();
        assert_eq!(counts.total, 2);
        assert_eq!(counts.by_drawer, [1, 1, 0, 0, 0]);

        let texts = Filter { search: search.clone(), ..Filter::drawer(Some(Drawer::Texts)) };
        assert_eq!(store.layout(&texts).unwrap().total, 1);
        let all = Filter { search, ..Filter::default() };
        assert_eq!(store.layout(&all).unwrap().total, 2);
        let link = store.items(&all, 1, 1).unwrap()[0].id;
        assert_eq!(store.index_of(&all, link).unwrap(), Some(1));
        assert_eq!(store.index_of(&texts, link).unwrap(), None);
    }

    #[test]
    fn overview_counts_every_drawer_but_lays_out_only_the_open_one() {
        let (_dir, store) = search_fixture();
        let search = Search::new("cafe");
        let texts = Filter { search: search.clone(), ..Filter::drawer(Some(Drawer::Texts)) };
        let o = store.overview(&texts).unwrap();
        assert_eq!(o.layout.total, 1);
        assert_eq!(o.counts, store.counts_matching(&search).unwrap());
        assert_eq!(o.history_total, 5, "the whole history, not the matches");
        let plain = store.overview(&Filter::drawer(Some(Drawer::Code))).unwrap();
        assert_eq!(plain.layout.total, 1);
        assert_eq!(plain.counts.total, 5);
        assert_eq!(plain.history_total, 5);
    }

    #[test]
    fn images_are_found_by_kind_and_program() {
        let (_dir, store) = open_temp();
        let n = normalize("imagen Diseño Figma figma.exe");
        let mut item = text_item("abc123", &n, 1);
        item.drawer = Drawer::Images;
        store.save(&item).unwrap();
        for query in ["imagen", "diseño", "DISENO", "figma"] {
            assert_eq!(store.counts_matching(&Search::new(query)).unwrap().by_drawer[4], 1, "{query}");
        }
        assert_eq!(store.counts_matching(&Search::new("captura")).unwrap().total, 0);
    }

    #[test]
    fn normalize_strips_accents_and_case() {
        assert_eq!(normalize("Café DISEÑO Ñandú"), "cafe diseno nandu");
        assert_eq!(normalize("ÁÉÍÓÚ ü"), "aeiou u");
    }

    #[test]
    fn normalize_caps_long_text_on_char_boundary() {
        let long = "é".repeat(INDEX_MAX_BYTES);
        let n = normalize(&long);
        assert_eq!(n.len(), INDEX_MAX_BYTES);
        assert!(n.chars().all(|c| c == 'e'));
        let emoji = "😀".repeat(INDEX_MAX_BYTES / 4 + 1);
        let n = normalize(&emoji);
        assert!(n.len() <= INDEX_MAX_BYTES && n.len() % 4 == 0);
    }

    #[test]
    fn text_and_image_hashes_differ() {
        assert_ne!(
            content_hash(ContentKind::Text, b"x"),
            content_hash(ContentKind::Image, b"x")
        );
    }

    fn save_image(store: &Store, at: i64) -> (i64, String) {
        let file = store.write_image_files(b"png", b"thumb").unwrap();
        let n = normalize("imagen captura");
        let mut item = text_item(&file, &n, at);
        item.drawer = Drawer::Images;
        match store.save(&item).unwrap() {
            Saved::Inserted(id) | Saved::Repeated(id) => (id, file),
        }
    }

    fn visible_total(store: &Store) -> u64 {
        store.layout(&Filter::drawer(None)).unwrap().total
    }

    #[test]
    fn deleted_items_disappear_and_can_come_back() {
        let (_dir, store) = open_temp();
        let a = save_as(&store, "uno", Drawer::Texts, 1);
        save_as(&store, "dos", Drawer::Texts, 2);
        assert!(store.delete(a, 100).unwrap());
        assert_eq!(visible_total(&store), 1);
        assert_eq!(store.counts().unwrap().total, 1);
        assert_eq!(store.counts_matching(&Search::new("uno")).unwrap().total, 0);
        assert!(store.content(a).unwrap().is_none());
        assert_eq!(store.index_of(&Filter::drawer(None), a).unwrap(), None);
        assert!(store.undo_delete(a).unwrap());
        assert_eq!(visible_total(&store), 2);
        assert_eq!(store.index_of(&Filter::drawer(None), a).unwrap(), Some(1), "back in its place");
    }

    #[test]
    fn purge_removes_rows_and_image_files_after_the_undo_time() {
        let (dir, store) = open_temp();
        let text = save_as(&store, "uno", Drawer::Texts, 1);
        let (image, file) = save_image(&store, 2);
        store.delete(text, 100).unwrap();
        store.delete(image, 200).unwrap();
        assert_eq!(store.purge_deleted(150).unwrap(), 1, "only what is past the undo time");
        assert!(store.read_image(&file, ImageVariant::Thumb).is_ok());
        assert_eq!(store.purge_deleted(i64::MAX).unwrap(), 1);
        assert!(store.read_image(&file, ImageVariant::Full).is_err());
        assert_eq!(fs::read_dir(dir.path().join(IMAGES_DIR)).unwrap().count(), 0);
        assert!(!store.undo_delete(text).unwrap(), "purged is gone for good");
    }

    #[test]
    fn copying_a_deleted_item_again_brings_it_back() {
        let (_dir, store) = open_temp();
        let id = save_as(&store, "uno", Drawer::Texts, 1);
        store.delete(id, 100).unwrap();
        assert_eq!(save_as(&store, "uno", Drawer::Texts, 200), id);
        assert_eq!(store.purge_deleted(i64::MAX).unwrap(), 0);
        assert_eq!(visible_total(&store), 1);
    }

    #[test]
    fn latest_is_the_most_recent_visible_item() {
        let (_dir, store) = open_temp();
        assert_eq!(store.latest().unwrap(), None);
        let old = save_as(&store, "viejo", Drawer::Texts, 1);
        let new = save_as(&store, "nuevo", Drawer::Texts, 2);
        assert_eq!(store.latest().unwrap(), Some(new));
        store.delete(new, 10).unwrap();
        assert_eq!(store.latest().unwrap(), Some(old));
    }

    #[test]
    fn image_limit_removes_only_old_images() {
        let (_dir, store) = open_temp();
        save_as(&store, "texto viejo", Drawer::Texts, 1);
        let (_, old_file) = save_image(&store, 2);
        let (new_image, _) = save_image(&store, 1_000);
        assert_eq!(store.count_images_before(500).unwrap(), 1);
        assert_eq!(store.remove_images_before(500).unwrap(), 1);
        assert!(store.read_image(&old_file, ImageVariant::Full).is_err());
        assert_eq!(visible_total(&store), 2, "texts are never removed by the image limit");
        assert!(store.content(new_image).unwrap().is_some());
    }

    #[test]
    fn move_to_is_manual_and_survives_reclassifying() {
        let (_dir, store) = open_temp();
        let moved = save_as(&store, "git status", Drawer::Texts, 1);
        let other = save_as(&store, "npm install", Drawer::Texts, 2);
        let (image, _) = save_image(&store, 3);
        assert!(store.move_to(moved, Drawer::Code).unwrap());
        assert!(!store.move_to(image, Drawer::Texts).unwrap(), "images stay images");
        assert!(!store.move_to(other, Drawer::Images).unwrap(), "texts never become images");

        let mut after = 0;
        let mut changed = 0;
        while let (Some(last), n) = store.reclassify_batch(after, 1, |_, _| Drawer::Commands).unwrap() {
            after = last;
            changed += n;
        }
        assert_eq!(changed, 1, "only the item not corrected by hand");
        assert_eq!(store.content(moved).unwrap().unwrap().0, Drawer::Code);
        assert_eq!(store.content(other).unwrap().unwrap().0, Drawer::Commands);
        assert_eq!(store.content(image).unwrap().unwrap().0, Drawer::Images);
    }

    #[test]
    fn favorites_keep_the_order_they_were_added() {
        let (_dir, store) = open_temp();
        let a = save_as(&store, "cuenta del banco", Drawer::Code, 1);
        save_as(&store, "otro", Drawer::Texts, 2);
        let c = save_as(&store, "cuenta de correo", Drawer::Texts, 3);
        let (image, _) = save_image(&store, 4);
        let all = Filter::favorites(Search::default());
        assert_eq!(store.overview(&all).unwrap().layout.total, 0);
        for (id, now) in [(c, 10), (image, 10), (a, 5)] {
            assert!(store.add_favorite(id, now).unwrap());
        }
        let ids = |f: &Filter| store.items(f, 0, 10).unwrap().iter().map(|i| i.id).collect::<Vec<_>>();
        assert_eq!(ids(&all), [c, image, a]);
        // Copying one again does not move it.
        save_as(&store, "cuenta del banco", Drawer::Code, 100);
        assert_eq!(ids(&all), [c, image, a]);
        assert_eq!(store.index_of(&all, a).unwrap(), Some(2));

        let o = store.overview(&all).unwrap();
        assert_eq!((o.layout.total, o.layout.groups.len(), o.layout.tall), (3, 1, vec![1]));
        assert_eq!((o.counts.favorites, o.counts.total), (3, 4), "they stay in their own drawer too");
        let marks: Vec<bool> = store.items(&Filter::default(), 0, 10).unwrap().iter().map(|i| i.favorite).collect();
        assert_eq!(marks, [true, true, true, false]);

        let search = Search::new("cuenta");
        assert_eq!(ids(&Filter::favorites(search.clone())), [c, a]);
        assert_eq!(store.counts_matching(&search).unwrap().favorites, 2);

        store.delete(c, 200).unwrap();
        assert_eq!(ids(&all), [image, a]);
        store.undo_delete(c).unwrap();
        assert_eq!(ids(&all), [c, image, a], "undoing brings it back to its place");
        store.set_favorite(image, None).unwrap();
        assert_eq!((ids(&all), store.favorite_at(image).unwrap()), (vec![c, a], None));
    }

    #[test]
    fn image_limit_spares_favorites() {
        let (_dir, store) = open_temp();
        let (kept, _) = save_image(&store, 1);
        save_image(&store, 2);
        store.set_favorite(kept, Some(5)).unwrap();
        assert_eq!(store.count_images_before(500).unwrap(), 1);
        assert_eq!(store.remove_images_before(500).unwrap(), 1);
        assert!(store.content(kept).unwrap().is_some());
    }

    #[test]
    fn a_history_from_before_favorites_is_migrated() {
        let (_dir, store) = open_temp();
        let id = save_as(&store, "uno", Drawer::Texts, 1);
        store
            .conn
            .execute_batch(
                "DROP INDEX items_by_favorite; ALTER TABLE items DROP COLUMN favorite_at; PRAGMA user_version = 5;",
            )
            .unwrap();
        store.migrate().unwrap();
        assert_eq!((visible_total(&store), store.counts().unwrap().favorites), (1, 0));
        assert!(store.set_favorite(id, Some(1)).unwrap());
    }

    #[test]
    fn items_of_the_old_data_drawer_become_texts() {
        let (_dir, store) = open_temp();
        let id = save_as(&store, "ana@ejemplo.com", Drawer::Commands, 1);
        store.set_favorite(id, Some(1)).unwrap();
        store.conn.execute_batch("UPDATE items SET drawer = 5; PRAGMA user_version = 6;").unwrap();
        store.migrate().unwrap();
        assert_eq!(store.content(id).unwrap().unwrap(), (Drawer::Texts, "ana@ejemplo.com".into()));
        let counts = store.counts().unwrap();
        assert_eq!((counts.by_drawer, counts.favorites), ([0, 1, 0, 0, 0], 1));
        assert_eq!(found(&store, "ana"), ["ana@ejemplo.com"]);
    }

    #[test]
    fn clear_all_empties_history_and_image_folder_but_keeps_settings() {
        let (dir, store) = open_temp();
        save_as(&store, "uno", Drawer::Texts, 1);
        save_image(&store, 2);
        store.set_setting("x", "y").unwrap();
        let before = store.disk_usage();
        assert!(before > 0);
        store.clear_all().unwrap();
        assert_eq!(store.counts().unwrap().total, 0);
        assert_eq!(fs::read_dir(dir.path().join(IMAGES_DIR)).unwrap().count(), 0);
        assert_eq!(store.setting("x").unwrap().as_deref(), Some("y"));
        save_as(&store, "uno", Drawer::Texts, 3);
        assert_eq!(store.counts().unwrap().total, 1, "still usable afterwards");
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack.windows(needle.len()).any(|w| w == needle)
    }
}
