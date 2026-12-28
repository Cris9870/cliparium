//! Rule-based drawer assignment. Pure: no Windows access, no I/O.
//! Rules run in order and the first match wins.

use std::sync::LazyLock;

use regex::Regex;

/// Raise this whenever the rules change: at the next start the history is
/// classified again (items corrected by hand are left alone).
pub const RULES_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Drawer {
    Links,
    Texts,
    Code,
    Commands,
    Images,
}

impl Drawer {
    pub const ALL: [Drawer; 5] = [
        Drawer::Links,
        Drawer::Texts,
        Drawer::Code,
        Drawer::Commands,
        Drawer::Images,
    ];

    /// Stable id stored in the database. Never renumber.
    /// 5 was «Datos», removed in 0.4.0; its items are now texts.
    pub fn id(self) -> i64 {
        match self {
            Drawer::Links => 1,
            Drawer::Texts => 2,
            Drawer::Code => 3,
            Drawer::Commands => 4,
            Drawer::Images => 6,
        }
    }

    pub fn from_id(id: i64) -> Option<Drawer> {
        Drawer::ALL.into_iter().find(|d| d.id() == id)
    }
}

pub enum Content<'a> {
    Text(&'a str),
    Image,
}

/// `source_exe` is the executable file name (e.g. `Code.exe`) when known.
pub fn classify(content: Content<'_>, source_exe: Option<&str>) -> Drawer {
    let text = match content {
        Content::Image => return Drawer::Images,
        Content::Text(text) => text.trim(),
    };
    if is_link(text) {
        Drawer::Links
    } else if is_color(text) {
        Drawer::Code
    } else if is_command(text) {
        Drawer::Commands
    } else if code_signals(text) >= code_threshold(source_exe) {
        Drawer::Code
    } else {
        Drawer::Texts
    }
}

const CODE_EDITORS: &[&str] = &[
    "code.exe",
    "cursor.exe",
    "phpstorm.exe",
    "phpstorm64.exe",
    "sublime_text.exe",
    "notepad++.exe",
];

pub fn is_code_editor(exe: &str) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
    CODE_EDITORS.contains(&name.as_str())
}

fn code_threshold(source_exe: Option<&str>) -> usize {
    if source_exe.is_some_and(is_code_editor) { 1 } else { 2 }
}

// ---------------------------------------------------------------- links

/// Accepted without a path only when the domain ends in one of these.
const KNOWN_TLDS: &[&str] = &[
    "com", "net", "org", "pe", "io", "dev", "app", "co", "es", "mx", "ar", "cl", "info", "biz",
    "me", "ai", "xyz", "site", "online", "store", "tech", "edu", "gov", "uk", "us", "de", "fr",
    "it", "br", "ca", "au", "eu", "tv", "cloud", "digital", "agency", "studio", "design", "shop",
    "blog", "page", "link", "ly", "so", "gg", "to", "ws", "rs",
];

/// File extensions that look like a TLD; `config.json` is a file, not a site.
const FILE_EXTENSIONS: &[&str] = &[
    "php", "js", "mjs", "cjs", "ts", "tsx", "jsx", "json", "html", "htm", "css", "scss", "sass",
    "less", "txt", "log", "xml", "yml", "yaml", "toml", "ini", "lock", "exe", "dll", "bat", "sh",
    "ps1", "jpg", "jpeg", "png", "gif", "svg", "webp", "pdf", "zip", "rar", "csv", "xls", "xlsx",
    "doc", "docx", "md", "py", "rb", "java", "vue", "sql", "env", "conf", "bak", "tmp",
];

fn is_link(text: &str) -> bool {
    if text.is_empty() || text.contains(char::is_whitespace) {
        return false;
    }
    let lower = text.to_lowercase();
    for scheme in ["http://", "https://"] {
        if let Some(rest) = lower.strip_prefix(scheme) {
            return !rest.is_empty() && !rest.starts_with('/');
        }
    }
    if lower.contains('@') {
        return false;
    }
    let (authority, has_path) = match lower.find(['/', '?', '#']) {
        Some(i) => (&lower[..i], true),
        None => (lower.as_str(), false),
    };
    let (host, has_port) = match authority.split_once(':') {
        Some((host, port)) => {
            if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
                return false;
            }
            (host, true)
        }
        None => (authority, false),
    };
    let Some(tld) = valid_domain_tld(host) else {
        return false;
    };
    if FILE_EXTENSIONS.contains(&tld) {
        return false;
    }
    host.starts_with("www.") || has_path || has_port || KNOWN_TLDS.contains(&tld)
}

/// Returns the TLD if `host` is a plausible domain name.
fn valid_domain_tld(host: &str) -> Option<&str> {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return None;
    }
    let label_ok = |l: &&str| {
        !l.is_empty()
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if !labels.iter().all(label_ok) {
        return None;
    }
    let tld = *labels.last()?;
    let tld_ok = (2..=24).contains(&tld.len()) && tld.bytes().all(|b| b.is_ascii_alphabetic());
    tld_ok.then_some(tld)
}

// ---------------------------------------------------------------- colors

static COLOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(?:#(?:[0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})|(?:rgba?|hsl|oklch)\(\s*[0-9a-z.%,/\s+-]+\))$",
    )
    .unwrap()
});

pub fn is_color(text: &str) -> bool {
    COLOR.is_match(text)
}

// ---------------------------------------------------------------- commands

const COMMANDS: &[&str] = &[
    "wp", "git", "npm", "npx", "pnpm", "composer", "cargo", "ssh", "scp", "rsync", "docker",
    "sudo", "apt", "systemctl", "cd", "ls", "tail", "grep", "chmod", "chown", "curl", "winget",
];

/// Also everyday English: only a command when followed by a path or an option.
const AMBIGUOUS_COMMANDS: &[&str] = &["find", "make", "cat"];

static PROMPT_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:PS [^>\n]*>\s*|\$\s+|>\s+)").unwrap());

fn is_command(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    if lines.is_empty() || lines.iter().any(|l| l.is_empty()) {
        return false;
    }
    for pair in lines.windows(2) {
        let joined = pair[0].ends_with('\\')
            || pair[0].ends_with("&&")
            || pair[0].ends_with('|')
            || pair[1].starts_with("&&")
            || pair[1].starts_with('|');
        if !joined {
            return false;
        }
    }
    let first_line = PROMPT_PREFIX.replace(lines[0], "");
    let mut words = first_line.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    let next = words.next();
    if first == "php" {
        return next == Some("artisan");
    }
    if COMMANDS.contains(&first) {
        return true;
    }
    AMBIGUOUS_COMMANDS.contains(&first) && next.is_some_and(|w| is_path(w) || is_option(w))
}

static FILE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\w-]+\.[A-Za-z0-9]{1,5}$").unwrap());

fn is_path(word: &str) -> bool {
    let word = word.trim_matches(['"', '\'']);
    word.starts_with(['/', '.', '~'])
        || word.contains(['/', '\\'])
        || FILE_NAME.is_match(word)
}

fn is_option(word: &str) -> bool {
    let rest = word.trim_start_matches('-');
    (1..=2).contains(&(word.len() - rest.len()))
        && rest.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
}

// ---------------------------------------------------------------- code

static PHP_OPEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<\?(?:php\b|=)").unwrap());
static HTML_OPEN_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<([A-Za-z][A-Za-z0-9-]*)(?:\s[^<>]*)?(/?)>").unwrap());
static VARIABLE_OR_OPERATOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\$[A-Za-z_]\w*|->|=>|::").unwrap());
static CODE_KEYWORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\bfunction\b\s*[\w$]*\s*\(|\bconst\s+[\w$\[{][^=\n]*=|\breturn\b[^\n]*;|\badd_(?:action|filter)\s*\(",
    )
    .unwrap()
});
static CSS_RULE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[^\s{}][^{}]*\{\s*(?:--)?[a-z][a-z0-9-]*\s*:[^{}]*\}").unwrap()
});
static CSS_DECLARATION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(--[a-z0-9-]+|[a-z][a-z0-9-]*)\s*:\s*[^;{}]+;\s*$").unwrap());

/// Single-word CSS properties; hyphenated and custom (`--x`) ones are always accepted.
/// Keeps prose like "hola: te escribo;" from counting as CSS.
const CSS_PROPERTIES: &[&str] = &[
    "color", "background", "margin", "padding", "border", "display", "position", "top", "left",
    "right", "bottom", "width", "height", "gap", "flex", "grid", "float", "clear", "opacity",
    "overflow", "content", "cursor", "filter", "transform", "transition", "animation", "outline",
    "font", "inset", "order", "resize", "isolation", "contain", "appearance", "visibility",
    "direction", "src", "fill", "stroke",
];

fn code_signals(text: &str) -> usize {
    let signals = [
        PHP_OPEN.is_match(text) || has_closed_html_tag(text),
        VARIABLE_OR_OPERATOR.is_match(text),
        CODE_KEYWORD.is_match(text),
        CSS_RULE.is_match(text) || text.lines().any(is_css_declaration),
        text.lines().any(|l| l.trim_end().ends_with([';', '{', '}'])),
        is_json_structure(text),
    ];
    signals.into_iter().filter(|&s| s).count()
}

fn has_closed_html_tag(text: &str) -> bool {
    let lower = text.to_lowercase();
    HTML_OPEN_TAG.captures_iter(text).any(|c| {
        c[2].eq("/") || lower.contains(&format!("</{}>", c[1].to_lowercase()))
    })
}

fn is_css_declaration(line: &str) -> bool {
    CSS_DECLARATION.captures(line).is_some_and(|c| {
        let prop = &c[1];
        prop.contains('-') || CSS_PROPERTIES.contains(&prop)
    })
}

fn is_json_structure(text: &str) -> bool {
    text.starts_with(['{', '['])
        && serde_json::from_str::<serde_json::Value>(text)
            .is_ok_and(|v| v.is_object() || v.is_array())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Drawer {
        classify(Content::Text(t), None)
    }

    fn text_from(t: &str, exe: &str) -> Drawer {
        classify(Content::Text(t), Some(exe))
    }

    fn assert_all(drawer: Drawer, cases: &[&str]) {
        for case in cases {
            assert_eq!(text(case), drawer, "case: {case:?}");
        }
    }

    // Cases that are easy to get wrong.
    #[test]
    fn hard_cases() {
        assert_eq!(text("Revisa https://ejemplo.com cuando puedas"), Drawer::Texts);
        assert_eq!(text_from("gap: clamp(1rem, 2vw, 2rem);", "Code.exe"), Drawer::Code);
        assert_eq!(text("make sure to call me"), Drawer::Texts);
        assert_eq!(text("wp cache flush"), Drawer::Commands);
        assert_eq!(text("Ana Luna, ana@ejemplo.com"), Drawer::Texts);
        let long_email = "Hola Rosa,\n\nTe escribo por la web de Café Andino.\nYa subimos las fotos nuevas.\n\
            Falta revisar el menú de la portada.\nTambién cambiamos los horarios.\n\
            Mañana probamos los pagos.\nAvísame si ves algo raro.\n\nGracias,\n\nAna Luna\nDiseñadora web\n\
            Tel. 987 654 321\nana@ejemplo.com";
        assert_eq!(long_email.lines().count(), 15);
        assert_eq!(text(long_email), Drawer::Texts);
        assert_eq!(text("#1234"), Drawer::Texts);
    }

    #[test]
    fn links() {
        assert_all(
            Drawer::Links,
            &[
                "https://ejemplo.com",
                "http://localhost:3000/api",
                "cafe-andino.example/envios",
                "www.ejemplo.pe",
                "midominio.com/ruta?x=1",
                "ejemplo.com",
                "  https://github.com/rust-lang/rust/issues/1  \n",
                "docs.rs/serde",
                "sub.dominio.gob.pe",
                "HTTPS://EJEMPLO.COM/Mayusculas",
                "tienda.example:8080",
            ],
        );
    }

    #[test]
    fn not_links() {
        assert_eq!(text("ana@ejemplo.com"), Drawer::Texts);
        assert_eq!(text("config.json"), Drawer::Texts);
        assert_eq!(text("index.php/foo"), Drawer::Texts);
        assert_eq!(text("ejemplo.example"), Drawer::Texts);
        assert_eq!(text("https://"), Drawer::Texts);
        assert_eq!(text("v1.2.3"), Drawer::Texts);
    }

    #[test]
    fn texts() {
        assert_all(
            Drawer::Texts,
            &[
                "Envíos a todo Lima en 24 horas",
                "Hola, ya está lista la página de Café Luna. La revisas y me dices.",
                "Your hosting plan renews on 14 January.",
                "find out more about our plans",
                "cat lovers unite",
                "Nota: llámame;",
                "hola: te escribo;",
                "123456789",
                "Could you send me the new photos for the homepage?",
                "Horario de atención: lunes a viernes, de 9 a 18",
                "git status\ngit push",
                "   ",
            ],
        );
    }

    #[test]
    fn colors_go_to_code() {
        assert_all(
            Drawer::Code,
            &[
                "#0b6e4f",
                "#fff",
                "#0B6E4F80",
                "rgb(217, 113, 60)",
                "rgba(0, 0, 0, .5)",
                "hsl(210 40% 50%)",
                "oklch(70% 0.1 200)",
                " #d9713c ",
            ],
        );
        assert_eq!(text("#12345"), Drawer::Texts);
        assert_eq!(text("rgb()"), Drawer::Texts);
    }

    #[test]
    fn code() {
        assert_all(
            Drawer::Code,
            &[
                "gap: clamp(1rem, 2vw, 2rem);",
                ".btn:hover { filter: brightness(1.1); }",
                "<?php echo $title; ?>",
                "function hola() {\n  return 1;\n}",
                "{\"name\": \"cliparium\", \"version\": 1}",
                "add_filter( 'excerpt_length', fn() => 20 );",
                "aspect-ratio: 4 / 3;",
                "const total = items.length;",
                "<p class=\"nota\">Hola</p>\n<style>p { color: red; }</style>",
                "--brand: #23222b;",
            ],
        );
    }

    #[test]
    fn code_editor_needs_one_signal() {
        let line = "wp_enqueue_style( 'tema', get_stylesheet_uri() );";
        assert_eq!(text(line), Drawer::Texts);
        assert_eq!(text_from(line, "Code.exe"), Drawer::Code);
        assert_eq!(text_from(line, r"C:\Program Files\Sublime Text\sublime_text.exe"), Drawer::Code);
        assert_eq!(text_from("<div class=\"card\">Hola</div>", "Cursor.exe"), Drawer::Code);
        assert_eq!(text_from("if ( ! defined( 'ABSPATH' ) ) exit;", "phpstorm64.exe"), Drawer::Code);
        assert_eq!(text_from(line, "notepad.exe"), Drawer::Texts);
        // Plain prose stays text even from an editor.
        assert_eq!(text_from("Revisar el menú mañana", "Code.exe"), Drawer::Texts);
    }

    #[test]
    fn commands() {
        assert_all(
            Drawer::Commands,
            &[
                "wp cache flush",
                "tail -f wp-content/debug.log",
                "$ git status",
                r"PS C:\Users\ana> winget install Rustlang.Rustup",
                "npm install && npm run build",
                "docker compose up -d \\\n  --build",
                "php artisan migrate",
                "find . -name \"*.log\"",
                "make -j4",
                "cat /etc/hosts",
                "git add . &&\ngit commit -m listo",
                "ls -la | grep cliparium",
                "> cd proyectos",
            ],
        );
        assert_eq!(text("php is fine"), Drawer::Texts);
    }

    #[test]
    fn contact_data_is_text() {
        assert_all(
            Drawer::Texts,
            &[
                "Ana Luna, ana@ejemplo.com",
                "987 654 321",
                "+51 987654321",
                "RUC 20100070970",
                "Rosa Quispe\nrosa@cafe-andino.example\n987 654 321",
                "Contacto: +1 415 555 0100",
                "Horario: lunes a viernes. Teléfono 912345678",
                "info@empresa.pe",
                "10123456781",
            ],
        );
    }

    #[test]
    fn images() {
        let sources = [
            None,
            Some("SnippingTool.exe"),
            Some("ScreenClippingHost.exe"),
            Some("Figma.exe"),
            Some("Photoshop.exe"),
            Some("chrome.exe"),
            Some("msedge.exe"),
            Some("Code.exe"),
        ];
        for source in sources {
            assert_eq!(classify(Content::Image, source), Drawer::Images, "source: {source:?}");
        }
    }

    #[test]
    fn drawer_ids_round_trip() {
        for d in Drawer::ALL {
            assert_eq!(Drawer::from_id(d.id()), Some(d));
        }
        assert_eq!(Drawer::from_id(0), None);
        assert_eq!(Drawer::from_id(5), None, "never used again");
    }
}
