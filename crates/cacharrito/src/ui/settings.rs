//! Native settings window sharing the live terminal configuration.
//! This module only paints. State changes, persistence (through
//! `cacharrito_config::save`, which preserves comments and unknown keys),
//! keyboard handling and the finished-command marks live in `app.rs`;
//! `settings_row_action` is the single entry point the rows call.

use std::time::Duration;

use cacharrito_config::{CacharritoConfig, Language, ThemeSelection, WorkingDirectory};
use rune::{Color, El, TextStyle, Tx, col, el, row, text};

use super::app::Cacharrito;
use super::appearance::Appearance;
use crate::i18n::{Message, Messages};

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
    pub(super) window: rune_settings::Window,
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
    let label = theme_name(current);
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

impl Look<'_> {
    fn colors(&self) -> rune_settings::Look {
        shared_look(self.appearance)
    }
}

/// The shared settings colours of one theme. Button tones take their paint from here.
fn shared_look(appearance: &Appearance) -> rune_settings::Look {
    let p = appearance.ui;
    rune_settings::Look {
        family: appearance.font.family,
        background: p.background,
        surface: p.surface,
        accent: p.accent,
        text: p.text,
        // Pressed quiet buttons and focused rows leave the theme's muted ink below 4.5:1.
        muted: p.text_muted.mix(p.text, 0.3),
        border: p.text.alpha(0.12),
        on_accent: on_accent(p.accent, p.background),
        // Crimson: apart from the orange accent of Ember Dark.
        danger: super::appearance::srgb(cacharrito_config::Rgb::new(0xB0, 0x18, 0x3D)),
    }
}

/// Ink over the accent: the theme background when it reads, else white or black.
/// Custom themes can bring any accent.
fn on_accent(accent: Color, background: Color) -> Color {
    let ratio = |ink: Color| {
        let (a, b) = (ink.luminance(), accent.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    };
    if ratio(background) >= 4.5 {
        background
    } else if ratio(Color::WHITE) >= ratio(Color::BLACK) {
        Color::WHITE
    } else {
        Color::BLACK
    }
}

/// Render the native settings window wrapped with Rune's integrated titlebar strip when active.
pub(super) fn window_view(state: &Cacharrito, cx: &mut rune::Cx<Cacharrito>) -> El {
    let look = Look {
        ui: &state.settings,
        appearance: &state.appearance,
        messages: state.messages,
    };
    let colors = look.colors();
    cx.caption_color(colors.text);
    let chrome = cx.chrome_insets();
    let title = state.messages.get(crate::i18n::Message::SettingsTitle);
    rune_settings::wrap_titlebar::<Cacharrito>(
        colors,
        chrome,
        rune_settings::show_controls(chrome, cx.is_full_screen()).then(|| cx.is_maximized()),
        title,
        include_bytes!("../../../../assets/icons/256x256/io.github.javicordero.Cacharrito.png"),
        view(state),
    )
}

/// Render the native settings window and its isolated screenshot scene.
pub(super) fn view(state: &Cacharrito) -> El {
    let look = Look {
        ui: &state.settings,
        appearance: &state.appearance,
        messages: state.messages,
    };
    let colors = look.colors();
    let mut form = rune_settings::Form::new(
        colors,
        state.settings.window.choice,
        |s: &mut Cacharrito| &mut s.settings.window.choice,
    );
    let es = state.messages.language() == Language::Es;
    let root = row()
        .h_full()
        .key("cacharrito.settings")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(state.appearance.ui.background)
        .child(sidebar(&look))
        .child(
            col()
                .w(0.)
                .grow(1.)
                .h_full()
                .padding(20.)
                .child(colors.immediate::<Cacharrito>(content(state, &look, &mut form), es)),
        );
    form.finish(root)
}

fn sidebar(look: &Look<'_>) -> El {
    let colors = look.colors();
    let palette = look.appearance.ui;
    let version_style = rune_settings::CAPTION.family(colors.family);
    let mut nav = col().w_full().gap(2.).px(8.);
    for section in PanelSection::ALL {
        let active = look.ui.section == section;
        let kind = match section {
            PanelSection::Appearance => rune_settings::Section::General,
            PanelSection::Terminal => rune_settings::Section::Terminal,
            PanelSection::Notifications => rune_settings::Section::Notifications,
            PanelSection::Updates => rune_settings::Section::Updates,
            PanelSection::ConfigFile => rune_settings::Section::ConfigFile,
        };
        let title = if section == PanelSection::ConfigFile {
            if look.messages.language() == Language::Es {
                "Archivo TOML"
            } else {
                "TOML file"
            }
        } else {
            section.title(look.messages)
        };
        let mut item = colors
            .nav_item(kind, title, active)
            .key(format!("cacharrito.settings.nav.{}", nav_key(section)))
            .help(section.title(look.messages))
            .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
                s.settings_select_section(section, tx)
            });
        if active && look.ui.focus == PanelFocus::Sidebar {
            item = item.fill(palette.accent.alpha(0.20))
        }
        nav = nav.child(item);
    }
    colors
        .side(look.messages.get(Message::SettingsTitle))
        .key("cacharrito.settings.sidebar")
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

fn content(state: &Cacharrito, look: &Look<'_>, form: &mut rune_settings::Form<Cacharrito>) -> El {
    let palette = look.appearance.ui;
    let config = &state.config;
    let section = look.ui.section;
    let title_style = rune_settings::TITLE.family(look.appearance.font.family);

    let mut body = col().w_full().gap(12.0).child(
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
        PanelSection::Appearance => appearance_section(look, config, body, form),
        PanelSection::Terminal => terminal_section(state, look, config, body, form),
        PanelSection::Notifications => notifications_section(look, config, body),
        PanelSection::Updates => updates_section(look, body),
        PanelSection::ConfigFile => config_file_section(state, look, body),
    };
    body = body.child(hint(look, look.messages.get(Message::SettingsRestartHint)));

    col()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.)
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
    let style = rune_settings::LABEL.family(look.appearance.font.family);
    el().key("cacharrito.settings.notice")
        .w_full()
        .px(10.0)
        .py(8.0)
        .radius(7.0)
        .fill(palette.accent.alpha(0.16))
        .child(text(notice.to_owned()).font(style).color(palette.text))
}

fn card_rows_list(look: &Look<'_>, body: El, rows: Vec<El>) -> El {
    let mut card_el = rune_settings::card(
        look.appearance.ui.surface,
        look.appearance.ui.text.alpha(0.12),
        1.,
    )
    .key("cacharrito.settings.card")
    .py(4.);
    for row_el in rows {
        card_el = card_el.child(row_el);
    }
    body.child(card_el)
}

fn row_shell(look: &Look<'_>, focused: bool, row_id: PanelRow, children: El) -> El {
    let palette = look.appearance.ui;
    rune_settings::field()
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
            .font(rune_settings::BODY.family(look.appearance.font.family))
            .color(look.appearance.ui.text)
            .max_lines(1)
            .truncate()
            .grow(1.0)
            .min_w(0.0),
    )
}

fn value_button(look: &Look<'_>, key: &str, label: String, action: PanelAction) -> El {
    look.colors()
        .button(&label, false)
        .key(key.to_owned())
        .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
            s.settings_row_action(action, tx);
        })
}
fn stepper(look: &Look<'_>, row_id: PanelRow, prefix: &str, value: String) -> El {
    let palette = look.appearance.ui;
    let style = TextStyle::new(12.5, 600.0).family(look.appearance.font.family);
    let step_button = |sign: &str, dir: i32| {
        look.colors()
            .step(sign)
            .key(format!(
                "cacharrito.settings.{prefix}.{}",
                if dir < 0 { "minus" } else { "plus" }
            ))
            .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
                s.settings_row_action(PanelAction::Step(row_id, dir), tx);
            })
    };
    row()
        .items_center()
        .gap(6.0)
        .child(step_button("−", -1))
        .child(text(value).font(style).color(palette.text).min_w(44.0))
        .child(step_button("+", 1))
}

fn focused_is(look: &Look<'_>, index: usize) -> bool {
    look.ui.focus == PanelFocus::Row(index)
}

fn theme_name(theme: &ThemeSelection) -> String {
    match theme {
        ThemeSelection::Auto => "auto".to_owned(),
        ThemeSelection::Named(name) => name.clone(),
        ThemeSelection::Path(path) => path_name(path),
    }
}
fn theme_position(options: &[String], label: &str) -> usize {
    options
        .iter()
        .position(|v| v == label)
        .unwrap_or(options.len())
}
pub(super) fn open_selector(state: &mut Cacharrito, row: PanelRow) {
    let config = &state.config;
    let (id, index) = match row {
        PanelRow::Theme => (
            "cacharrito.settings.theme",
            theme_position(&state.settings.theme_options, &theme_name(&config.ui.theme)),
        ),
        PanelRow::Language => (
            "cacharrito.settings.language",
            [Language::Auto, Language::En, Language::Es]
                .iter()
                .position(|v| *v == config.ui.language)
                .unwrap_or_default(),
        ),
        PanelRow::WorkingDirectory => (
            "cacharrito.settings.working-directory",
            [
                WorkingDirectory::Inherit,
                WorkingDirectory::Home,
                WorkingDirectory::Last,
            ]
            .iter()
            .position(|v| *v == config.general.working_directory)
            .unwrap_or_default(),
        ),
        _ => return,
    };
    state.settings.window.choice.open_at(id, index);
}
fn appearance_section(
    look: &Look<'_>,
    config: &CacharritoConfig,
    body: El,
    form: &mut rune_settings::Form<Cacharrito>,
) -> El {
    let messages = look.messages;
    let theme_label = theme_name(&config.ui.theme);
    let mut themes = look
        .ui
        .theme_options
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>();
    let theme_index = theme_position(&look.ui.theme_options, &theme_label);
    if theme_index == themes.len() {
        themes.push(&theme_label);
    }
    let languages = [Language::Auto, Language::En, Language::Es];
    let lang_index = languages
        .iter()
        .position(|v| *v == config.ui.language)
        .unwrap_or(0);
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
                    .child(form.select_tx(
                        "cacharrito.settings.theme",
                        messages.get(Message::SettingsTheme),
                        &themes,
                        theme_index,
                        move |s, i, tx| {
                            if i != theme_index {
                                s.settings_row_action(
                                    PanelAction::Cycle(
                                        PanelRow::Theme,
                                        i as i32 - theme_index as i32,
                                    ),
                                    tx,
                                );
                            }
                        },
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
                    .child(form.select_tx(
                        "cacharrito.settings.language",
                        messages.get(Message::SettingsLanguage),
                        &languages.map(|v| language_label(v, messages)),
                        lang_index,
                        move |s, i, tx| {
                            if i != lang_index {
                                s.settings_row_action(
                                    PanelAction::Cycle(
                                        PanelRow::Language,
                                        i as i32 - lang_index as i32,
                                    ),
                                    tx,
                                );
                            }
                        },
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
    form: &mut rune_settings::Form<Cacharrito>,
) -> El {
    let messages = look.messages;
    let dirs = [
        WorkingDirectory::Inherit,
        WorkingDirectory::Home,
        WorkingDirectory::Last,
    ];
    let dir_index = dirs
        .iter()
        .position(|v| *v == config.general.working_directory)
        .unwrap_or(0);
    let field_style = rune_settings::BODY.family(look.appearance.font.family);
    let shell_field = rune::text_input(&state.settings.shell_edit, field_style)
        .key("cacharrito.settings.shell.field")
        .single_line()
        .placeholder(
            config
                .general
                .shell
                .clone()
                .unwrap_or_else(|| String::from("…")),
            look.colors().muted,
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
                    .child(form.select_tx(
                        "cacharrito.settings.working-directory",
                        messages.get(Message::SettingsWorkingDirectory),
                        &dirs.map(working_directory_label),
                        dir_index,
                        move |s, i, tx| {
                            if i != dir_index {
                                s.settings_row_action(
                                    PanelAction::Cycle(
                                        PanelRow::WorkingDirectory,
                                        i as i32 - dir_index as i32,
                                    ),
                                    tx,
                                );
                            }
                        },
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
                    .child(
                        rune_settings::toggle(
                            &toggle_label(look, notifications.enabled),
                            notifications.enabled,
                            look.colors(),
                        )
                        .key("cacharrito.settings.notify.enabled")
                        .on_press(|s: &mut Cacharrito, tx: &mut Tx| {
                            s.settings_row_action(PanelAction::Toggle(PanelRow::NotifyEnabled), tx);
                        }),
                    ),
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
    let style = rune_settings::BODY.family(look.appearance.font.family);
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
                    .child(
                        rune_settings::toggle(
                            &toggle_label(look, status.automatic),
                            status.automatic,
                            look.colors(),
                        )
                        .key("cacharrito.settings.updates.auto")
                        .on_press(|s: &mut Cacharrito, tx: &mut Tx| {
                            s.settings_row_action(PanelAction::Toggle(PanelRow::UpdateAuto), tx);
                        }),
                    ),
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

    /// Paint `top` over `back`. Rune blends in encoded sRGB by default, not in linear light.
    fn over(top: Color, back: Color) -> Color {
        let encode = |c: f32| {
            if c <= 0.0031308 {
                12.92 * c
            } else {
                1.055 * c.powf(1. / 2.4) - 0.055
            }
        };
        let decode = |c: f32| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let mix = |t: f32, b: f32| decode(encode(t) * top.a + encode(b) * (1. - top.a));
        Color {
            r: mix(top.r, back.r),
            g: mix(top.g, back.g),
            b: mix(top.b, back.b),
            a: 1.,
        }
    }

    fn ratio(a: Color, b: Color) -> f32 {
        let (a, b) = (a.luminance(), b.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn muted_text_is_legible_in_every_theme() {
        use cacharrito_config::theme::ThemeRegistry;
        let registry = ThemeRegistry::bundled();
        let mut failures = Vec::new();
        for name in registry.names() {
            let theme = registry.get(name).expect("a bundled theme");
            let appearance = Appearance::from_config(&CacharritoConfig::default(), theme);
            let ui = appearance.ui;
            let look = shared_look(&appearance);
            for (place, ink, back) in [
                ("chrome", ui.text_muted, ui.background),
                ("terminal", ui.text_muted, appearance.background),
                ("card", ui.text_muted, ui.surface),
                (
                    "hovered tab",
                    ui.text_muted,
                    over(ui.surface.alpha(0.55), ui.background),
                ),
                (
                    "pressed tab",
                    ui.text_muted,
                    over(ui.accent.alpha(crate::ui::tabs::PRESS_ALPHA), ui.background),
                ),
                (
                    "focused settings row",
                    look.muted,
                    over(ui.accent.alpha(0.18), ui.surface),
                ),
            ] {
                let got = ratio(ink, back);
                if got < 4.5 {
                    failures.push(format!("{name} {place}: {got:.2}"));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn every_tone_keeps_its_label_legible() {
        use cacharrito_config::theme::ThemeRegistry;
        use rune_settings::Tone;
        let registry = ThemeRegistry::bundled();
        let mut failures = Vec::new();
        for name in registry.names() {
            let theme = registry.get(name).expect("a bundled theme");
            let appearance = Appearance::from_config(&CacharritoConfig::default(), theme);
            let look = shared_look(&appearance);
            // The footer, the cards and the row with keyboard focus.
            let focused = over(look.accent.alpha(0.18), look.surface);
            for tone in [Tone::Primary, Tone::Soft, Tone::Quiet, Tone::Destroy] {
                let paint = look.tone(tone);
                for (state, fill) in [paint.fill, paint.hover, paint.press]
                    .into_iter()
                    .enumerate()
                {
                    for (surface, back) in [look.background, look.surface, focused]
                        .into_iter()
                        .enumerate()
                    {
                        // Quiet only leaves a surface, so it never sits on a focused row.
                        if tone == Tone::Quiet && surface == 2 {
                            continue;
                        }
                        let back = over(fill, back);
                        let got = ratio(over(paint.ink, back), back);
                        if got < 4.5 {
                            failures.push(format!("{name} {tone:?} {state}/{surface}: {got:.2}"));
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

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
