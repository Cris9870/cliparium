use super::Texts;

pub static TEXTS: Texts = Texts {
    windows_id: 0x0a,
    code: "es",

    drawers: [
        ("Todo", ""),
        ("Favoritos", "Aún no tienes favoritos. Para añadir uno, haz clic derecho sobre cualquier elemento, o selecciónalo y pulsa Ctrl+D."),
        ("Enlaces", "Todavía no has copiado enlaces."),
        ("Textos", "Todavía no has copiado textos."),
        ("Código", "Todavía no has copiado código."),
        ("Comandos", "Todavía no has copiado comandos."),
        ("Imágenes", "Todavía no has copiado imágenes."),
    ],
    search_in: |drawer| format!("Buscar en {drawer}"),
    no_results: "Nada coincide en este cajón. Mira los números de la izquierda.",
    history_empty: "Aún no hay nada guardado. Copia algo y aparecerá aquí.",
    history_unreadable: "No se pudo leer el historial.",
    range: |first, last| format!("{first} a {last}"),
    deleted: "Elemento borrado",
    favorite_added: "Añadido a Favoritos",
    favorite_removed: "Quitado de Favoritos",
    undo: "Deshacer",
    copied_only: "Copiado. Pégalo con Ctrl+V",
    copy_failed: "No se pudo copiar. Prueba otra vez.",
    image_kinds: ["Captura", "Diseño", "Foto", "Imagen"],
    search: "Buscar",
    close_search: "Cerrar búsqueda",

    today: "Hoy",
    yesterday: "Ayer",
    yesterday_short: "ayer",
    recent: "Reciente",
    months: [
        "Enero", "Febrero", "Marzo", "Abril", "Mayo", "Junio", "Julio", "Agosto", "Septiembre", "Octubre",
        "Noviembre", "Diciembre",
    ],
    months_short: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"],
    month_of_year: |month, year| format!("{month} de {year}"),

    menu_add_favorite: "Añadir a Favoritos\tCtrl+D",
    menu_remove_favorite: "Quitar de Favoritos\tCtrl+D",
    menu_remove_favorite_here: "Quitar de Favoritos\tSupr",
    menu_move_to: "Mover a…",
    menu_delete: "Borrar\tSupr",
    menu_delete_here: "Borrar del historial",

    tray_paused: "Cliparium (captura en pausa)",
    tray_open: "Abrir",
    tray_pause: "Pausar captura",
    tray_delete_last: "Borrar lo último copiado",
    tray_settings: "Ajustes",
    tray_quit: "Salir",

    settings_title: "Ajustes de Cliparium",
    settings: "Ajustes",
    shortcut: "Atajo para abrir",
    shortcut_waiting: "Pulsa la combinación…",
    shortcut_change: "Cambiar",
    cancel: "Cancelar",
    shortcut_needs_modifier: "Usa al menos Ctrl, Alt, Mayús o Windows.",
    shortcut_bad_key: "Esa tecla no se puede usar.",
    shortcut_taken: "Ese atajo ya lo usa otro programa. Prueba otro.",
    start: "Inicio",
    autostart: "Arrancar con Windows, oculto en la bandeja",
    limit: "Límite para imágenes",
    limit_help: "Borra las imágenes copiadas hace más tiempo. Los textos y los favoritos no se tocan.",
    never: "Nunca",
    days: |days| format!("{days} días"),
    limit_confirm: |count, days| {
        format!(
            "Se borrarán ahora {count} imágenes de hace más de {days} días. No se puede deshacer.\n\n¿Borrar y aplicar el límite?"
        )
    },
    history: "Historial",
    disk_used: |size| format!("Espacio ocupado: {size}"),
    clear: "Borrar todo el historial",
    clear_confirm: "Se borrarán todos los textos e imágenes guardados, también los favoritos. No se puede deshacer.\n\n¿Borrar todo el historial?",
    excluded: "Programas excluidos",
    excluded_help: "Lo que copies en estos programas no se guarda.",
    excluded_example: "MiBoveda.exe",
    remove: "Quitar",
    add: "Añadir",
    theme: "Tema",
    theme_help: "Automático usa Noche si Windows está en modo oscuro.",
    theme_automatic: "Automático",
    themes: ["Original", "Noche", "Lienzo", "Vivo", "Contraste", "Tintes"],
    theme_chosen: |name| format!("{name}, elegido"),

    keys: &[
        ("Shift", "Mayús"),
        ("Space", "Espacio"),
        ("Enter", "Entrar"),
        ("Backspace", "Retroceso"),
        ("Delete", "Supr"),
        ("Home", "Inicio"),
        ("End", "Fin"),
        ("PageUp", "Re Pág"),
        ("PageDown", "Av Pág"),
        ("PrintScreen", "Impr Pant"),
        ("Pause", "Pausa"),
        ("ScrollLock", "Bloq Despl"),
    ],

    start_shortcut_taken: |shortcut| {
        format!(
            "El atajo {shortcut} ya lo usa otro programa, así que Cliparium no puede usarlo.\n\nElige otro en Ajustes."
        )
    },
    start_failed: |error, folder| format!("{error}\n\nCarpeta de datos: {folder}."),
    no_data_folder: "Falta la variable LOCALAPPDATA.",
    welcome: |shortcut| {
        format!(
            "Cliparium está en marcha y guarda lo que copias.\n\nPulsa {shortcut} donde quieras pegar.\n\nSu icono está junto al reloj. Si no lo ves, pulsa la flecha ^ de la barra de tareas. Puedes arrastrarlo fuera de ahí para tenerlo siempre a la vista."
        )
    },
    other_stuck: "Cliparium ya está abierto, pero no responde.\n\nFinalízalo en el Administrador de tareas (Ctrl + Mayús + Esc), o reinicia el equipo, y ábrelo de nuevo.",
    crashed: |place| {
        format!(
            "Cliparium se ha cerrado por un error. Tu historial sigue guardado.\n\nSi se repite, avísanos en github.com/Cris9870/cliparium/issues con este dato:\n\n{place}"
        )
    },
    window_failed: |error| format!("No se pudo crear la ventana: {error}"),
    autostart_failed: "Windows no dejó cambiar el arranque automático.",
    limit_invalid: "Límite no válido.",
    listen_failed: |error| format!("No se pudo escuchar el portapapeles: {error}"),
    listen_window_failed: |error| format!("No se pudo crear la ventana del portapapeles: {error}"),
    image_damaged: "La imagen guardada está dañada.",
    clipboard_busy: "Otro programa está usando el portapapeles.",
    clipboard_memory: "No hay memoria para el portapapeles.",
    key_unreadable: "No se pudo abrir la clave del historial. Solo puede abrirla el usuario de Windows que la creó, en este mismo equipo.",
    key_missing: "Falta el archivo de la clave, pero el historial existe. No se creará una clave nueva para no perderlo.",
    key_corrupt: "El archivo de la clave está dañado.",
    key_io: |error| format!("No se pudo leer o guardar la clave: {error}"),
    key_random: "Windows no pudo generar números aleatorios.",
    key_protect: "Windows no pudo proteger la clave.",
    file_damaged: "El archivo cifrado está dañado o no es de este historial.",
    store_wrong_key: "La clave no abre el historial. No se ha tocado ningún archivo.",
    store_database: |error| format!("Error de la base de datos: {error}"),
    store_io: |error| format!("Error al leer o guardar un archivo: {error}"),
    store_crypto: "No se pudo cifrar o descifrar un archivo.",
};
