//! In-window settings panel (M9 MVP), modelled on Capturador's settings:
//! a 190 px sidebar of sections, grouped cards and compact rows with the
//! value on the right. Capturador opens a separate Rune window; Cacharrito
//! has one window, so the panel takes over the body below the tab bar while
//! it is open and the shell keeps running underneath.
//!
//! This module only paints. State changes, persistence (through
//! `cacharrito_config::save`, which preserves comments and unknown keys),
//! keyboard handling and the finished-command marks live in `app.rs`;
//! `settings_row_action` is the single entry point the rows call.

use std::time::Duration;

use cacharrito_config::{CacharritoConfig, Language, ThemeSelection, WorkingDirectory};
use rune::{Color, Cursor, El, TextStyle, Tx, col, el, row, text};

use super::app::Cacharrito;
use super::appearance::Appearance;
use crate::i18n::{Message, Messages};

/// Sidebar width, the same measure Capturador's settings use.
const SIDEBAR_WIDTH: f32 = 190.0;

/// Panel sections, in sidebar order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PanelSection {
    #[default]
    Appearance,
    Terminal,
    Notifications,
    Updates,
    ConfigFile,
}

impl PanelSection {
    pub(super) const ALL: [Self; 5] = [
        Self::Appearance,
        Self::Terminal,
        Self::Notifications,
        Self::Updates,
        Self::ConfigFile,
    ];

    pub(super) fn offset(self, delta: isize) -> Self {
        let index = Self::ALL.iter().position(|s| *s == self).unwrap_or(0) as isize;
        let next = (index + delta).rem_euclid(Self::ALL.len() as isize) as usize;
        Self::ALL[next]
    }

    fn title(self, messages: Messages) -> &'static str {
        match self {
            Self::Appearance => messages.get(Message::SettingsAppearance),
            Self::Terminal => messages.get(Message::SettingsTerminal),
            Self::Notifications => messages.get(Message::SettingsNotifications),
            Self::Updates => messages.get(Message::SettingsUpdates),
            Self::ConfigFile => messages.get(Message::SettingsConfigFile),
        }
    }
}

/// Keyboard focus inside the panel: the sidebar, or one row of the section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum PanelFocus {
    #[default]
    Sidebar,
    Row(usize),
}

/// Mutable panel state. Nothing here is persisted; the config file is the
/// single source of truth and every row edits it through `app.rs`.
#[derive(Default)]
pub(super) struct SettingsUi {
    pub(super) open: bool,
    pub(super) section: PanelSection,
    pub(super) focus: PanelFocus,
    pub(super) notice: Option<String>,
    /// Editor for `[general] shell`; seeded from the config on open.
    pub(super) shell_edit: rune::TextEdit,
    /// Theme choices offered by the Appearance row (`"auto"` first).
    pub(super) theme_options: Vec<String>,
}

impl SettingsUi {
    /// Focusable rows of a section. Updates has rows only on a managed
    /// install, where the updater can be driven; a source build shows
    /// explanatory text instead.
    pub(super) fn row_count(&self, section: PanelSection, managed: bool) -> usize {
        match section {
            PanelSection::Appearance => 3,
            PanelSection::Terminal => 2,
            PanelSection::Notifications => 2,
            PanelSection::Updates => {
                if managed {
                    2
                } else {
                    0
                }
            }
            PanelSection::ConfigFile => 1,
        }
    }
}

/// What a row press asks the app to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PanelAction {
    Cycle(PanelRow, i32),
    Step(PanelRow, i32),
    Toggle(PanelRow),
    Press(PanelRow),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PanelRow {
    Theme,
    Language,
    FontSize,
    Shell,
    WorkingDirectory,
    NotifyEnabled,
    NotifyAfter,
    UpdateCheck,
    UpdateAuto,
    OpenConfig,
}

/// Whether a finished command should mark its hidden tab. Pure so the
/// thresholds stay testable without a PTY or a window.
pub(super) fn long_command_finished(
    enabled: bool,
    elapsed: Duration,
    after_seconds: u32,
    tab_active: bool,
) -> bool {
    enabled && !tab_active && elapsed >= Duration::from_secs(u64::from(after_seconds))
}

/// Theme choices for the panel: `auto` plus every discovered theme name
/// (bundled first, then user themes, which shadow bundled ones).
pub(super) fn theme_options(paths: &cacharrito_config::ConfigPaths) -> Vec<String> {
    let mut options = vec![String::from("auto")];
    for name in cacharrito_config::ThemeRegistry::discover(paths).names() {
        options.push(name.to_owned());
    }
    options
}

/// The theme label a cycle should land on, wrapping at both ends.
pub(super) fn cycled_theme(options: &[String], current: &ThemeSelection, dir: i32) -> String {
    let label = match current {
        ThemeSelection::Auto => "auto".to_owned(),
        ThemeSelection::Named(name) => name.clone(),
        ThemeSelection::Path(path) => path_name(path),
    };
    let index = options.iter().position(|o| o == &label).unwrap_or(0) as isize;
    let next = (index + dir as isize).rem_euclid(options.len() as isize) as usize;
    options[next].clone()
}

fn path_name(path: &std::path::Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Font size after a `-`/`+` step, clamped to the validated range.
pub(super) fn stepped_font_size(current: f32, dir: i32) -> f32 {
    (current + dir as f32).clamp(6.0, 72.0)
}

/// `after-seconds` after a step: 5-second steps inside the validated range.
pub(super) fn stepped_after_seconds(current: u32, dir: i32) -> u32 {
    let next = i64::from(current) + i64::from(dir) * 5;
    next.clamp(1, 3600) as u32
}

fn language_label(language: Language, messages: Messages) -> &'static str {
    match language {
        Language::Auto => messages.get(Message::SettingsLanguageAuto),
        Language::En => messages.get(Message::SettingsLanguageEn),
        Language::Es => messages.get(Message::SettingsLanguageEs),
    }
}

pub(super) fn cycled_language(current: Language, dir: i32) -> Language {
    let all = [Language::Auto, Language::En, Language::Es];
    let index = all.iter().position(|l| *l == current).unwrap_or(0) as isize;
    all[(index + dir as isize).rem_euclid(all.len() as isize) as usize]
}

fn working_directory_label(value: WorkingDirectory) -> &'static str {
    match value {
        WorkingDirectory::Inherit => "inherit",
        WorkingDirectory::Home => "home",
        WorkingDirectory::Last => "last",
    }
}

pub(super) fn cycled_working_directory(current: WorkingDirectory, dir: i32) -> WorkingDirectory {
    let all = [
        WorkingDirectory::Inherit,
        WorkingDirectory::Home,
        WorkingDirectory::Last,
    ];
    let index = all.iter().position(|v| *v == current).unwrap_or(0) as isize;
    all[(index + dir as isize).rem_euclid(all.len() as isize) as usize]
}

struct Look<'a> {
    ui: &'a SettingsUi,
    appearance: &'a Appearance,
    messages: Messages,
}

/// Paint the whole panel body (below the tab bar and the update pill).
pub(super) fn view(state: &Cacharrito) -> El {
    let look = Look {
        ui: &state.settings,
        appearance: &state.appearance,
        messages: state.messages,
    };
    row()
        .key("cacharrito.settings")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(state.appearance.ui.background)
        .child(sidebar(&look))
        .child(content(state, &look))
}

fn sidebar(look: &Look<'_>) -> El {
    let palette = look.appearance.ui;
    let title_style = TextStyle::new(13.0, 600.0).family(look.appearance.font.family);
    let item_style = TextStyle::new(12.5, 500.0).family(look.appearance.font.family);
    let active_style = TextStyle {
        weight: 600.0,
        ..item_style
    };
    let version_style = TextStyle::new(11.0, 400.0).family(look.appearance.font.family);

    let mut nav = col().w_full().gap(2.0).px(8.0);
    for section in PanelSection::ALL {
        let active = look.ui.section == section;
        let focused = look.ui.focus == PanelFocus::Sidebar && active;
        let label = section.title(look.messages).to_owned();
        let item = row()
            .key(format!("cacharrito.settings.nav.{}", nav_key(section)))
            .w_full()
            .h(30.0)
            .px(10.0)
            .items_center()
            .radius(7.0)
            .fill(if focused {
                palette.accent.alpha(0.24)
            } else if active {
                palette.accent.alpha(0.16)
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(palette.surface.alpha(0.7))
            .cursor(Cursor::Pointer)
            .role("button")
            .label(label.clone())
            .help(label.clone())
            .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
                s.settings_select_section(section, tx);
            })
            .child(
                text(label)
                    .font(if active { active_style } else { item_style })
                    .color(if active {
                        palette.text
                    } else {
                        palette.text_muted
                    })
                    .max_lines(1)
                    .truncate(),
            );
        nav = nav.child(item);
    }

    col()
        .key("cacharrito.settings.sidebar")
        .w(SIDEBAR_WIDTH)
        .h_full()
        .fill(palette.surface)
        .child(
            row()
                .w_full()
                .px(14.0)
                .py(14.0)
                .gap(8.0)
                .items_center()
                .child(text("⚙").font(title_style).color(palette.text_muted))
                .child(
                    text(look.messages.get(Message::SettingsTitle))
                        .font(title_style)
                        .color(palette.text),
                ),
        )
        .child(nav)
        .child(el().grow(1.0).min_h(0.0))
        .child(
            col().w_full().px(14.0).py(12.0).child(
                text(format!(
                    "{} {}",
                    look.messages.get(Message::About),
                    env!("CARGO_PKG_VERSION")
                ))
                .font(version_style)
                .color(palette.text_muted),
            ),
        )
}

fn nav_key(section: PanelSection) -> &'static str {
    match section {
        PanelSection::Appearance => "appearance",
        PanelSection::Terminal => "terminal",
        PanelSection::Notifications => "notifications",
        PanelSection::Updates => "updates",
        PanelSection::ConfigFile => "config-file",
    }
}

fn content(state: &Cacharrito, look: &Look<'_>) -> El {
    let palette = look.appearance.ui;
    let config = &state.config;
    let section = look.ui.section;
    let title_style = TextStyle::new(16.0, 600.0).family(look.appearance.font.family);

    let mut body = col().w_full().px(16.0).py(14.0).gap(12.0).child(
        text(section.title(look.messages))
            .font(title_style)
            .color(palette.text),
    );

    if state.config_read_only {
        body = body.child(hint(look, look.messages.get(Message::SettingsReadOnly)));
    }
    if let Some(notice) = &look.ui.notice {
        body = body.child(notice_bar(look, notice));
    }

    body = match section {
        PanelSection::Appearance => appearance_section(look, config, body),
        PanelSection::Terminal => terminal_section(state, look, config, body),
        PanelSection::Notifications => notifications_section(look, config, body),
        PanelSection::Updates => updates_section(look, body),
        PanelSection::ConfigFile => config_file_section(state, look, body),
    };
    body = body.child(hint(look, look.messages.get(Message::SettingsRestartHint)));

    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(body)
}

fn hint(look: &Look<'_>, value: &str) -> El {
    let style = TextStyle::new(11.5, 400.0).family(look.appearance.font.family);
    el().w_full().child(
        text(wrap_hint(value, 76))
            .font(style)
            .color(look.appearance.ui.text_muted),
    )
}

/// Word-wrap helper: scroll content sizes to its widest child, so long
/// hints must carry their own line breaks instead of relying on the
/// container width.
fn wrap_hint(value: &str, width: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in value.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.chars().count() + 1 + word.chars().count() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines.join("\n")
}

fn notice_bar(look: &Look<'_>, notice: &str) -> El {
    let palette = look.appearance.ui;
    let style = TextStyle::new(12.0, 500.0).family(look.appearance.font.family);
    el().key("cacharrito.settings.notice")
        .w_full()
        .px(10.0)
        .py(8.0)
        .radius(7.0)
        .fill(palette.accent.alpha(0.16))
        .child(text(notice.to_owned()).font(style).color(palette.text))
}

fn card_rows_list(look: &Look<'_>, body: El, rows: Vec<El>) -> El {
    let mut card_el = col()
        .key("cacharrito.settings.card")
        .w_full()
        .radius(8.0)
        .fill(look.appearance.ui.surface)
        .px(12.0)
        .py(4.0);
    for row_el in rows {
        card_el = card_el.child(row_el);
    }
    body.child(card_el)
}

fn row_shell(look: &Look<'_>, focused: bool, row_id: PanelRow, children: El) -> El {
    let palette = look.appearance.ui;
    row()
        .key(format!("cacharrito.settings.row.{row_id:?}"))
        .w_full()
        .min_h(36.0)
        .py(6.0)
        .items_center()
        .gap(8.0)
        .radius(6.0)
        .fill(if focused {
            palette.accent.alpha(0.18)
        } else {
            Color::TRANSPARENT
        })
        .child(children)
}

fn label_el(look: &Look<'_>, label: &str) -> El {
    row().grow(1.0).min_w(0.0).items_center().child(
        text(label.to_owned())
            .font(TextStyle::new(12.5, 500.0).family(look.appearance.font.family))
            .color(look.appearance.ui.text)
            .max_lines(1)
            .truncate()
            .grow(1.0)
            .min_w(0.0),
    )
}

fn value_button(look: &Look<'_>, key: &str, label: String, action: PanelAction) -> El {
    let palette = look.appearance.ui;
    let style = TextStyle::new(12.0, 500.0).family(look.appearance.font.family);
    el().key(key.to_owned())
        .h(28.0)
        .px(10.0)
        .center()
        .radius(6.0)
        .fill(palette.accent.alpha(0.12))
        .hover_fill(palette.accent.alpha(0.22))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.clone())
        .help(label.clone())
        .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
            s.settings_row_action(action, tx);
        })
        .child(text(label).font(style).color(palette.text))
}

fn stepper(look: &Look<'_>, row_id: PanelRow, prefix: &str, value: String) -> El {
    let palette = look.appearance.ui;
    let style = TextStyle::new(12.5, 600.0).family(look.appearance.font.family);
    let glyph = TextStyle::new(14.0, 500.0).family(look.appearance.font.family);
    let step_button = |sign: &str, dir: i32| {
        el().key(format!(
            "cacharrito.settings.{prefix}.{}",
            if dir < 0 { "minus" } else { "plus" }
        ))
        .w(28.0)
        .h(28.0)
        .center()
        .radius(6.0)
        .fill(palette.accent.alpha(0.12))
        .hover_fill(palette.accent.alpha(0.22))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(sign.to_owned())
        .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
            s.settings_row_action(PanelAction::Step(row_id, dir), tx);
        })
        .child(text(sign.to_owned()).font(glyph).color(palette.text))
    };
    row()
        .items_center()
        .gap(6.0)
        .child(step_button("-", -1))
        .child(text(value).font(style).color(palette.text).min_w(44.0))
        .child(step_button("+", 1))
}

fn focused_is(look: &Look<'_>, index: usize) -> bool {
    look.ui.focus == PanelFocus::Row(index)
}

fn appearance_section(look: &Look<'_>, config: &CacharritoConfig, body: El) -> El {
    let messages = look.messages;
    let theme_label = match &config.ui.theme {
        ThemeSelection::Auto => "auto".to_owned(),
        ThemeSelection::Named(name) => name.clone(),
        ThemeSelection::Path(path) => path_name(path),
    };
    let language = language_label(config.ui.language, messages).to_owned();
    card_rows_list(
        look,
        body,
        vec![
            row_shell(
                look,
                focused_is(look, 0),
                PanelRow::Theme,
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(label_el(look, messages.get(Message::SettingsTheme)))
                    .child(value_button(
                        look,
                        "cacharrito.settings.theme.cycle",
                        format!("{theme_label}  ›"),
                        PanelAction::Cycle(PanelRow::Theme, 1),
                    )),
            ),
            row_shell(
                look,
                focused_is(look, 1),
                PanelRow::Language,
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(label_el(look, messages.get(Message::SettingsLanguage)))
                    .child(value_button(
                        look,
                        "cacharrito.settings.language.cycle",
                        format!("{language}  ›"),
                        PanelAction::Cycle(PanelRow::Language, 1),
                    )),
            ),
            row_shell(
                look,
                focused_is(look, 2),
                PanelRow::FontSize,
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(label_el(look, messages.get(Message::SettingsFontSize)))
                    .child(stepper(
                        look,
                        PanelRow::FontSize,
                        "font-size",
                        format!("{:.0}", config.font.size),
                    )),
            ),
        ],
    )
}

fn terminal_section(
    state: &Cacharrito,
    look: &Look<'_>,
    config: &CacharritoConfig,
    body: El,
) -> El {
    let messages = look.messages;
    let field_style = TextStyle::new(12.5, 500.0).family(look.appearance.font.family);
    let shell_field = rune::text_input(&state.settings.shell_edit, field_style)
        .key("cacharrito.settings.shell.field")
        .single_line()
        .placeholder(
            config
                .general
                .shell
                .clone()
                .unwrap_or_else(|| String::from("…")),
            look.appearance.ui.text_muted,
        )
        .label(messages.get(Message::SettingsShell).to_owned())
        .help(messages.get(Message::SettingsShell).to_owned())
        .color(look.appearance.ui.text)
        .on_edit(|s: &mut Cacharrito| &mut s.settings.shell_edit)
        .on_input_key(|s: &mut Cacharrito, event: &rune::KeyEvent, tx: &mut Tx| {
            s.settings_shell_field_key(event, tx)
        });
    let body = card_rows_list(
        look,
        body,
        vec![
            row_shell(
                look,
                focused_is(look, 0),
                PanelRow::Shell,
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(label_el(look, messages.get(Message::SettingsShell)))
                    .child(el().w(220.0).child(shell_field)),
            ),
            row_shell(
                look,
                focused_is(look, 1),
                PanelRow::WorkingDirectory,
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(label_el(
                        look,
                        messages.get(Message::SettingsWorkingDirectory),
                    ))
                    .child(value_button(
                        look,
                        "cacharrito.settings.working-directory.cycle",
                        format!(
                            "{}  ›",
                            working_directory_label(config.general.working_directory)
                        ),
                        PanelAction::Cycle(PanelRow::WorkingDirectory, 1),
                    )),
            ),
        ],
    );
    body.child(hint(look, messages.get(Message::SettingsShellHint)))
}

fn toggle_label(look: &Look<'_>, on: bool) -> String {
    look.messages
        .get(if on {
            Message::SettingsOn
        } else {
            Message::SettingsOff
        })
        .to_owned()
}

fn notifications_section(look: &Look<'_>, config: &CacharritoConfig, body: El) -> El {
    let messages = look.messages;
    let notifications = config.notifications;
    let body = card_rows_list(
        look,
        body,
        vec![
            row_shell(
                look,
                focused_is(look, 0),
                PanelRow::NotifyEnabled,
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(label_el(look, messages.get(Message::SettingsNotifyEnabled)))
                    .child(value_button(
                        look,
                        "cacharrito.settings.notify.enabled",
                        toggle_label(look, notifications.enabled),
                        PanelAction::Toggle(PanelRow::NotifyEnabled),
                    )),
            ),
            row_shell(
                look,
                focused_is(look, 1),
                PanelRow::NotifyAfter,
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(label_el(
                        look,
                        &format!(
                            "{} {}",
                            messages.get(Message::SettingsNotifyAfter),
                            messages.get(Message::SettingsSeconds)
                        ),
                    ))
                    .child(stepper(
                        look,
                        PanelRow::NotifyAfter,
                        "notify-after",
                        format!("{}s", notifications.after_seconds),
                    )),
            ),
        ],
    );
    // System notifications are saved but inert in this phase: shown muted,
    // with the current value, and no working control.
    let palette = look.appearance.ui;
    let style = TextStyle::new(12.5, 500.0).family(look.appearance.font.family);
    let row_el = row()
        .key("cacharrito.settings.notify.system")
        .w_full()
        .min_h(36.0)
        .py(6.0)
        .items_center()
        .gap(8.0)
        .px(12.0)
        .child(
            text(messages.get(Message::SettingsNotifySystem).to_owned())
                .font(style)
                .color(palette.text_muted)
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            text(toggle_label(look, notifications.system))
                .font(style)
                .color(palette.text_muted),
        );
    body.child(row_el)
        .child(hint(look, messages.get(Message::SettingsNotifySystemHint)))
}

fn updates_section(look: &Look<'_>, body: El) -> El {
    let messages = look.messages;
    let Some(status) = rune_updater::status() else {
        return body.child(hint(look, messages.get(Message::SettingsUpdatesSource)));
    };
    use rune_updater::Phase;
    let phase = match status.phase {
        Phase::Idle => messages.get(Message::SettingsUpdates),
        Phase::Checking => "…",
        Phase::Current => "✓",
        Phase::Ready => "⬆",
        Phase::Error => "!",
    };
    let version = rune_updater::ready()
        .map(|v| v.to_string())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    card_rows_list(
        look,
        body,
        vec![
            row_shell(
                look,
                focused_is(look, 0),
                PanelRow::UpdateCheck,
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(label_el(look, &format!("{phase} · {version}")))
                    .child(value_button(
                        look,
                        "cacharrito.settings.updates.check",
                        messages.get(Message::SettingsUpdatesCheck).to_owned(),
                        PanelAction::Press(PanelRow::UpdateCheck),
                    )),
            ),
            row_shell(
                look,
                focused_is(look, 1),
                PanelRow::UpdateAuto,
                row()
                    .w_full()
                    .items_center()
                    .gap(8.0)
                    .child(label_el(look, messages.get(Message::SettingsUpdatesAuto)))
                    .child(value_button(
                        look,
                        "cacharrito.settings.updates.auto",
                        toggle_label(look, status.automatic),
                        PanelAction::Toggle(PanelRow::UpdateAuto),
                    )),
            ),
        ],
    )
}

fn config_file_section(state: &Cacharrito, look: &Look<'_>, body: El) -> El {
    let messages = look.messages;
    let path_text = state
        .paths
        .as_ref()
        .map(|paths| paths.config_file.display().to_string())
        .unwrap_or_default();
    card_rows_list(
        look,
        body,
        vec![row_shell(
            look,
            focused_is(look, 0),
            PanelRow::OpenConfig,
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    text(path_text)
                        .font(TextStyle::new(12.0, 400.0).family(look.appearance.font.family))
                        .color(look.appearance.ui.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .max_lines(2),
                )
                .child(value_button(
                    look,
                    "cacharrito.settings.config-file.open",
                    messages.get(Message::SettingsOpenConfig).to_owned(),
                    PanelAction::Press(PanelRow::OpenConfig),
                )),
        )],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_commands_mark_only_hidden_tabs_when_enabled() {
        let long = Duration::from_secs(15);
        assert!(long_command_finished(true, long, 10, false));
        assert!(!long_command_finished(true, long, 10, true));
        assert!(!long_command_finished(false, long, 10, false));
        assert!(!long_command_finished(
            true,
            Duration::from_secs(3),
            10,
            false
        ));
        assert!(long_command_finished(
            true,
            Duration::from_secs(10),
            10,
            false
        ));
    }

    #[test]
    fn steps_clamp_to_the_validated_ranges() {
        assert_eq!(stepped_font_size(72.0, 1), 72.0);
        assert_eq!(stepped_font_size(6.0, -1), 6.0);
        assert_eq!(stepped_after_seconds(3600, 1), 3600);
        assert_eq!(stepped_after_seconds(3, -1), 1);
        assert_eq!(stepped_after_seconds(10, 1), 15);
    }

    #[test]
    fn cycles_wrap_at_both_ends() {
        assert_eq!(cycled_language(Language::Es, 1), Language::Auto);
        assert_eq!(cycled_language(Language::Auto, -1), Language::Es);
        assert_eq!(
            cycled_working_directory(WorkingDirectory::Home, 1),
            WorkingDirectory::Last
        );
        let options = vec!["auto".to_owned(), "a".to_owned(), "b".to_owned()];
        assert_eq!(
            cycled_theme(&options, &ThemeSelection::Named("b".to_owned()), 1),
            "auto"
        );
    }
}
