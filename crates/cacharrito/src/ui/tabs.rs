//! The 32 px tab bar drawn with Rune primitives (no rune-kit dependency).
//!
//! Pointer presses activate/close/create tabs, while `Cx::keyboard_focus_only` in the root
//! view keeps keyboard focus on the terminal so Tab, arrows and letters keep reaching the PTY.

use cacharrito_core::TabId;
use rune::{Color, Cursor, El, TextStyle, Tx, col, el, row, text};

use super::app::{Cacharrito, TabEntry};
use super::appearance::Appearance;
use crate::i18n::{Message, Messages};

/// Height of the bar, including its 1 px bottom separator.
pub(super) const BAR_HEIGHT: f32 = 32.0;
const STRIP_HEIGHT: f32 = BAR_HEIGHT - 1.0;
const TAB_MIN_WIDTH: f32 = 96.0;
const TAB_MAX_WIDTH: f32 = 220.0;
const NEW_TAB_WIDTH: f32 = 28.0;
const GAP: f32 = 4.0;
/// Accent fill while a control of the bar is pressed: light enough for a muted label over it.
pub(super) const PRESS_ALPHA: f32 = 0.10;

/// Fixed width reserved for the update pill in the right-hand group, so
/// tab widths shrink instead of pushing it (or the gear) off the bar. The
/// visible pill text is one of four short localized labels ("Update ↓"/
/// "Actualizar ↓"/"Pending ↓"/"Pendiente ↓"); the version only appears
/// in its help text, so the reserve no longer grows with the label.
const UPDATE_PILL_WIDTH: f32 = 108.0;

/// Build the bar when the configured visibility rule allows it.
///
/// Order: tabs, then the new-tab button inside the scrolling strip (so it
/// stays glued to the last tab and scrolls with the tab sequence), then the
/// remaining space, then the optional update pill and the settings gear.
pub(super) fn view(
    entries: &[TabEntry],
    width: f32,
    appearance: &Appearance,
    messages: Messages,
    editing: Option<(TabId, &rune::TextEdit)>,
    settings_open: bool,
    update: Option<(&str, &str, bool)>,
) -> Option<El> {
    let ui = appearance.ui;
    let font = TextStyle::new(12.0, 500.0).family(appearance.font.family);
    let bold = TextStyle {
        weight: 600.0,
        ..font
    };
    let icon_font = TextStyle::new(15.0, 500.0).family(appearance.font.family);

    let count = entries.len() as f32;
    let pill_reserve = update.map(|_| UPDATE_PILL_WIDTH + GAP).unwrap_or(0.0);
    let available =
        (width - 8.0 - 2.0 * (NEW_TAB_WIDTH + GAP) - pill_reserve - GAP * count).max(0.0);
    let tab_width = if entries.is_empty() {
        TAB_MIN_WIDTH
    } else {
        (available / count).clamp(TAB_MIN_WIDTH, TAB_MAX_WIDTH)
    };

    let mut strip = row()
        .key("cacharrito.tabstrip")
        .grow(1.0)
        .min_w(0.0)
        .h(STRIP_HEIGHT)
        .gap(GAP)
        .items_center()
        .scroll_x();

    for entry in entries {
        let id = entry.id;
        let active = entry.active;
        let label_color = if active { ui.text } else { ui.text_muted };
        let fill = if active {
            ui.surface
        } else {
            Color::TRANSPARENT
        };

        // While renaming, the field replaces the label in place. Its
        // placeholder is the automatic name, so confirming untouched
        // (empty seed) clears/keeps automatic instead of pinning it.
        let title = match editing {
            Some((edit_id, edit)) if edit_id == id => {
                rune::text_input(edit, if active { bold } else { font })
                    .key(format!("cacharrito.tab.rename.{}", id.value()))
                    .single_line()
                    .placeholder(entry.label.clone(), ui.text_muted)
                    .label(entry.label.clone())
                    .help(entry.label.clone())
                    .color(label_color)
                    .focus_on_press()
                    .grow(1.0)
                    .min_w(0.0)
                    .on_edit(|s: &mut Cacharrito| &mut s.rename_edit)
                    .on_input_key(|s: &mut Cacharrito, event: &rune::KeyEvent, tx: &mut Tx| {
                        s.rename_field_key(event, tx)
                    })
            }
            _ => text(entry.label.clone())
                .font(if active { bold } else { font })
                .color(label_color)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        };

        let mut content = row()
            .w_full()
            .h(STRIP_HEIGHT - 2.0)
            .items_center()
            .px(8.0)
            .gap(4.0);
        if entry.finished && !entry.active {
            content = content.child(
                text("●")
                    .font(TextStyle::new(8.0, 600.0).family(appearance.font.family))
                    .color(ui.accent),
            );
        }
        content = content.child(title);

        if entry.close_visible {
            let close = el()
                .key(format!("cacharrito.tab.close.{}", id.value()))
                .w(24.0)
                .h(24.0)
                .center()
                .radius(4.0)
                .fill(Color::TRANSPARENT)
                .hover_fill(ui.border.alpha(0.7))
                .press_fill(ui.accent.alpha(0.25))
                .cursor(Cursor::Pointer)
                .role("button")
                .label(messages.get(Message::TabClose))
                .help(messages.get(Message::TabClose))
                .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
                    s.close_tab_from_ui(id, tx);
                })
                .child(text("×").font(icon_font).color(if active {
                    ui.text
                } else {
                    ui.text_muted
                }));
            content = content.child(close);
        }

        let tab = col()
            .key(format!("cacharrito.tab.{}", id.value()))
            .w(tab_width)
            .h(STRIP_HEIGHT)
            .radius(4.0)
            .fill(fill)
            .hover_fill(if active {
                ui.surface
            } else {
                ui.surface.alpha(0.55)
            })
            .press_fill(ui.accent.alpha(PRESS_ALPHA))
            .cursor(Cursor::Pointer)
            .role("tab")
            .label(if entry.finished && !entry.active {
                format!("{} · {}", entry.label, messages.get(Message::TabFinished))
            } else {
                entry.label.clone()
            })
            .help(entry.label.clone())
            .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
                if !s.select_tab(id, tx) {
                    tx.live_only();
                }
            })
            .on_double_press(move |s: &mut Cacharrito, tx: &mut Tx| {
                s.begin_tab_rename(id, tx);
            })
            .on_middle_press(move |s: &mut Cacharrito, tx: &mut Tx| {
                s.close_tab_from_ui(id, tx);
            })
            .on_secondary_press(move |s: &mut Cacharrito, press, _tx| {
                s.open_tab_menu(id, (press.x, press.y));
            })
            .on_hover_change(move |s: &mut Cacharrito, inside, tx| {
                let next = if inside { Some(id) } else { None };
                if !s.set_hovered_tab(next) {
                    tx.live_only();
                }
            })
            .child(content)
            .child(el().w_full().h(2.0).fill(if active {
                ui.accent
            } else {
                Color::TRANSPARENT
            }));
        strip = strip.child(tab);
    }

    let new_tab = el()
        .key("cacharrito.tab.new")
        .w(NEW_TAB_WIDTH)
        .h(NEW_TAB_WIDTH)
        .center()
        .radius(4.0)
        .fill(Color::TRANSPARENT)
        .hover_fill(ui.surface.alpha(0.55))
        .press_fill(ui.accent.alpha(PRESS_ALPHA))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(messages.get(Message::TabNew))
        .help(messages.get(Message::TabNew))
        .on_press(|s: &mut Cacharrito, tx: &mut Tx| {
            s.new_tab_from_ui(tx);
        })
        .child(text("+").font(icon_font).color(ui.text_muted));
    // Inside the strip, immediately after the last tab: it scrolls with the
    // tab sequence instead of staying anchored next to the gear.
    strip = strip.child(new_tab);
    let settings_button = el()
        .key("cacharrito.settings.button")
        .w(NEW_TAB_WIDTH)
        .h(NEW_TAB_WIDTH)
        .center()
        .radius(4.0)
        .fill(if settings_open {
            ui.accent.alpha(0.25)
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(ui.surface.alpha(0.55))
        .press_fill(ui.accent.alpha(PRESS_ALPHA))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(messages.get(Message::MenuSettings))
        .help(messages.get(Message::MenuSettings))
        .on_press(|s: &mut Cacharrito, tx: &mut Tx| {
            s.toggle_settings(tx);
        })
        .child(text("⚙").font(icon_font).color(if settings_open {
            ui.accent
        } else {
            ui.text_muted
        }));
    let mut controls = row()
        .w_full()
        .h(STRIP_HEIGHT)
        .px(4.0)
        .gap(GAP)
        .items_center()
        .child(strip);
    if let Some((label, help, pending)) = update {
        controls = controls.child(super::app::update_pill_button(
            ui.accent, label, help, pending, 23.0,
        ));
    }
    let controls = controls.child(settings_button);

    Some(
        col()
            .key("cacharrito.tabbar")
            .w_full()
            .h(BAR_HEIGHT)
            .fill(ui.background)
            .role("tablist")
            .label(messages.get(Message::TabBar))
            .child(controls)
            .child(el().w_full().h(1.0).fill(ui.border)),
    )
}

#[cfg(test)]
mod tests {
    use super::UPDATE_PILL_WIDTH;

    #[test]
    fn update_pill_reserve_is_fixed() {
        // The visible label carries no version, so the reserve is one
        // constant sized for the longest short label ("Actualizar").
        const { assert!(UPDATE_PILL_WIDTH >= 100.0) }
    }
}
