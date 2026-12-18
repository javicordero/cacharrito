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
    }
}
