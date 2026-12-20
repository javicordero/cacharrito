//! Spanish catalog (`es`).

use super::Message;

/// Translate one message. Exhaustive on purpose: a new [`Message`] must be translated here.
pub(super) fn lookup(message: Message) -> &'static str {
    match message {
        // ui
        Message::AppTitle => "Cacharrito",
        Message::About => "Acerca de Cacharrito",
        Message::Quit => "Salir",
        // menu
        Message::MenuFile => "Archivo",
        Message::MenuEdit => "Editar",
        Message::MenuView => "Ver",
        Message::MenuTerminal => "Terminal",
        Message::MenuHelp => "Ayuda",
        Message::MenuNewTab => "Nueva pestaña",
        Message::MenuNewWindow => "Nueva ventana",
        Message::MenuSplitRight => "Dividir a la derecha",
        Message::MenuSplitDown => "Dividir abajo",
        Message::MenuCloseTab => "Cerrar pestaña",
        Message::MenuClosePane => "Cerrar panel",
        Message::MenuCopy => "Copiar",
        Message::MenuPaste => "Pegar",
        Message::MenuSelectAll => "Seleccionar todo",
        Message::MenuFind => "Buscar",
        Message::MenuZoomIn => "Acercar",
        Message::MenuZoomOut => "Alejar",
        Message::MenuZoomReset => "Restablecer zoom",
        Message::MenuSettings => "Ajustes",
        Message::MenuReloadConfig => "Recargar configuración",
        Message::MenuRenameTab => "Cambiar nombre de pestaña",
        // settings
        Message::SettingsTitle => "Ajustes",
        Message::SettingsAppearance => "Apariencia",
        Message::SettingsLanguage => "Idioma",
        Message::SettingsLanguageAuto => "Automático",
        Message::SettingsLanguageEn => "Inglés",
        Message::SettingsLanguageEs => "Español",
        Message::SettingsKeybindings => "Atajos de teclado",
        Message::SettingsAdvanced => "Avanzado",
        Message::SettingsClose => "Cerrar",
        Message::SettingsCancel => "Cancelar",
        Message::SettingsApply => "Aplicar",
        Message::SettingsTerminal => "Terminal",
        Message::SettingsNotifications => "Notificaciones",
        Message::SettingsUpdates => "Actualizaciones",
        Message::SettingsConfigFile => "Archivo de configuración",
        Message::SettingsTheme => "Tema",
        Message::SettingsFontSize => "Tamaño de fuente",
        Message::SettingsShell => "Shell por defecto",
        Message::SettingsShellHint => {
            "Se aplica a pestañas y paneles nuevos; lo ya abierto conserva su shell. Vacío conserva el valor actual: borra la línea a mano para usar el shell del sistema."
        }
        Message::SettingsWorkingDirectory => "Las pestañas nuevas empiezan en",
        Message::SettingsNotifyEnabled => "Marcar pestañas terminadas",
        Message::SettingsNotifyAfter => "Si un comando dura al menos",
        Message::SettingsNotifySystem => "Notificaciones del sistema",
        Message::SettingsNotifySystemHint => {
            "Todavía no: hoy solo funciona la marca en la pestaña. Este interruptor se guarda, pero aún sin efecto."
        }
        Message::SettingsUpdatesCheck => "Buscar ahora",
        Message::SettingsUpdatesAuto => "Buscar automáticamente",
        Message::SettingsUpdatesSource => {
            "Esta compilación no tiene canal de actualización: es desde código fuente, así que actualiza con 'git pull' y recompila. Cuando exista un paquete publicado, los avisos aparecerán aquí y en la barra de pestañas."
        }
        Message::UpdatePill => "Actualizar",
        Message::UpdatePending => "Pendiente",
        Message::SettingsOpenConfig => "Abrir con el editor del sistema",
        Message::SettingsRestartHint => {
            "El tema, la fuente, el idioma y estos interruptores se aplican al momento. El shell, a las pestañas nuevas. Decoraciones y modo de arranque siguen necesitando reiniciar."
        }
        Message::SettingsReadOnly => {
            "El archivo usa una versión de esquema más nueva y se carga en solo lectura; no se pueden guardar ajustes."
        }
        Message::SettingsOn => "Sí",
        Message::SettingsOff => "No",
        Message::SettingsSeconds => "segundos",
        Message::SettingsNoFile => {
            "Todavía no hay archivo de configuración: cualquier ajuste lo crea."
        }
        Message::TabFinished => "terminada",
        // terminal
        Message::TerminalEmptyTitle => "No hay ninguna terminal activa",
        Message::TerminalEmptyHint => "Abre una pestaña nueva para iniciar una sesión.",
        Message::TerminalStarting => "Iniciando el shell…",
        Message::TerminalExited => "El shell se cerró.",
        Message::TerminalExitedHint => "Pulsa Intro para reiniciarlo o cierra este panel.",
        Message::TerminalNoSession => "No hay ninguna sesión conectada",
        // tabs
        Message::TabBar => "Pestañas",
        Message::TabNew => "Nueva pestaña",
        Message::TabClose => "Cerrar pestaña",
        Message::TabUntitled => "Terminal",
        // search
        Message::SearchPlaceholder => "Buscar en el historial",
        Message::SearchNoResults => "Sin resultados",
        Message::SearchNext => "Siguiente coincidencia",
        Message::SearchPrevious => "Coincidencia anterior",
        Message::SearchClose => "Cerrar búsqueda",
    }
}
