//! Right-click context menu for the terminal surface and the tab bar.
//!
//! The menu is a modal Rune overlay positioned at the pointer (clamped to the
//! window) and drawn with the same palette as the rest of the chrome. Keyboard
//! navigation lives in `app.rs`: Up/Down/Tab move the highlight, Enter/Space
//! runs the selected entry and Escape closes the menu. A primary click outside
//! is dismissed by Rune's modal handler.

use cacharrito_core::TabId;
use rune::{Color, Cursor, El, TextStyle, Tx, col, el, row, text};

use crate::i18n::{Message, Messages};

use super::app::Cacharrito;
use super::appearance::Appearance;

/// Menu width in window points, matching the desktop context-menu measure.
pub(super) const MENU_WIDTH: f32 = 240.0;
const MENU_PADDING: f32 = 4.0;
const MENU_GAP: f32 = 1.0;
const ITEM_HEIGHT: f32 = 28.0;
const SEPARATOR_HEIGHT: f32 = 9.0;

/// What a menu entry does when activated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MenuAction {
    NewTab,
    SplitRight,
    SplitDown,
    CloseTab,
    ClosePane,
    Copy,
    Paste,
    SelectAll,
    Find,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Settings,
    ReloadConfig,
    RenameTab,
}

/// One menu entry (or separator).
#[derive(Clone, Debug)]
pub(super) struct MenuItem {
    /// Stable id used in the element key.
    pub(super) key: &'static str,
    /// Already-translated label.
    pub(super) label: String,
    /// Right-aligned shortcut hint from the configured bindings.
    pub(super) shortcut: Option<String>,
    /// Whether the entry can run in the current state.
    pub(super) enabled: bool,
    /// Action dispatched on activation; `None` marks a separator.
    pub(super) action: Option<MenuAction>,
    /// Tab the action targets (tab-bar menu); `None` means the focused tab.
    pub(super) target: Option<TabId>,
}

impl MenuItem {
    /// A non-interactive separator between groups.
    pub(super) fn separator() -> Self {
        Self {
            key: "",
            label: String::new(),
            shortcut: None,
            enabled: false,
            action: None,
            target: None,
        }
    }

    fn selectable(&self) -> bool {
        self.action.is_some() && self.enabled
    }
}

/// Open menu state: items, anchor point in window coordinates and the
/// keyboard-highlighted entry.
#[derive(Clone, Debug)]
pub(super) struct Menu {
    pub(super) items: Vec<MenuItem>,
    pub(super) point: (f32, f32),
    pub(super) selected: Option<usize>,
}

impl Menu {
    pub(super) fn new(items: Vec<MenuItem>, point: (f32, f32)) -> Self {
        let selected = items.iter().position(MenuItem::selectable);
        Self {
            items,
            point,
            selected,
        }
    }

    /// Total height in points, used to clamp the popup inside the window.
    pub(super) fn height(&self) -> f32 {
        let content: f32 = self
            .items
            .iter()
            .map(|item| {
                if item.action.is_some() {
                    ITEM_HEIGHT
                } else {
                    SEPARATOR_HEIGHT
                }
            })
            .sum();
        let gaps = MENU_GAP * self.items.len().saturating_sub(1) as f32;
        MENU_PADDING * 2.0 + content + gaps
    }

    /// Move the keyboard highlight to the next/previous selectable entry.
    /// Returns whether the selection changed.
    pub(super) fn step(&mut self, forward: bool) -> bool {
        let len = self.items.len();
        if len == 0 {
            return false;
        }
        let Some(current) = self.selected else {
            let next = if forward {
                self.items.iter().position(MenuItem::selectable)
            } else {
                self.items.iter().rposition(MenuItem::selectable)
            };
            if let Some(next) = next {
                self.selected = Some(next);
                return true;
            }
            return false;
        };
        for offset in 1..=len {
            let index = if forward {
                (current + offset) % len
            } else {
                (current + len - offset % len) % len
            };
            if self.items[index].selectable() {
                if index == current {
                    return false;
                }
                self.selected = Some(index);
                return true;
            }
        }
        false
    }

    /// Jump to the first or last selectable entry (Home/End).
    pub(super) fn select_edge(&mut self, first: bool) -> bool {
        let next = if first {
            self.items.iter().position(MenuItem::selectable)
        } else {
            self.items.iter().rposition(MenuItem::selectable)
        };
        if next == self.selected {
            return false;
        }
        self.selected = next;
        next.is_some()
    }

    /// Action and target of the highlighted entry, if it can run.
    pub(super) fn selected_action(&self) -> Option<(MenuAction, Option<TabId>)> {
        let item = self.items.get(self.selected?)?;
        if !item.selectable() {
            return None;
        }
        item.action.map(|action| (action, item.target))
    }
}

/// Paint the open context menu, anchored at its pointer and clamped to the
/// window bounds so it never clips off-screen.
pub(super) fn view(
    menu: &Menu,
    appearance: &Appearance,
    messages: Messages,
    width: f32,
    height: f32,
) -> El {
    let ui = appearance.ui;
    let label_font = TextStyle::new(12.0, 400.0).family(appearance.font.family);
    let shortcut_font = TextStyle::new(11.0, 400.0).family(appearance.font.family);

    let x = menu.point.0.clamp(0.0, (width - MENU_WIDTH).max(0.0));
    let y = menu.point.1.clamp(0.0, (height - menu.height()).max(0.0));

    let items = menu.items.iter().enumerate().map(|(index, item)| {
        if item.action.is_none() {
            return row()
                .key(format!("cacharrito.menu.sep-{index}"))
                .w_full()
                .h(SEPARATOR_HEIGHT)
                .px(8.0)
                .items_center()
                .child(el().w_full().h(1.0).fill(ui.border.alpha(0.75)));
        }
        let selected = menu.selected == Some(index);
        let enabled = item.enabled;
        let foreground = if enabled {
            ui.text
        } else {
            ui.text_muted.alpha(0.55)
        };
        let mut entry = row()
            .key(format!("cacharrito.menu.{}", item.key))
            .w_full()
            .h(ITEM_HEIGHT)
            .px(8.0)
            .gap(8.0)
            .items_center()
            .radius(5.0)
            .fill(if selected {
                ui.accent.alpha(0.22)
            } else {
                Color::TRANSPARENT
            })
            .hover_fill(ui.accent.alpha(0.14))
            .role("menuitem")
            .label(item.label.clone())
            .help(item.label.clone());
        if enabled {
            let action = item.action.expect("selectable entries carry an action");
            let target = item.target;
            entry = entry
                .cursor(Cursor::Pointer)
                .on_hover_change(move |s: &mut Cacharrito, inside, tx| {
                    let changed = inside
                        && s.menu.as_mut().is_some_and(|menu| {
                            if menu.selected == Some(index) {
                                false
                            } else {
                                menu.selected = Some(index);
                                true
                            }
                        });
                    if !changed {
                        tx.live_only();
                    }
                })
                .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
                    s.run_menu_action(action, target, tx);
                });
        } else {
            entry = entry.disabled(true);
        }
        entry = entry.child(
            text(item.label.clone())
                .font(label_font)
                .color(foreground)
                .grow(1.0)
                .min_w(0.0)
                .max_lines(1)
                .truncate(),
        );
        if let Some(shortcut) = &item.shortcut {
            entry = entry.child(text(shortcut.clone()).font(shortcut_font).color(
                if enabled && selected {
                    // The accent fill leaves muted text below 4.5:1.
                    ui.text
                } else if enabled {
                    ui.text_muted
                } else {
                    ui.text_muted.alpha(0.55)
                },
            ));
        }
        entry
    });

    col()
        .key("cacharrito.menu")
        .w(MENU_WIDTH)
        .padding(MENU_PADDING)
        .gap(MENU_GAP)
        .radius(8.0)
        .fill(ui.surface)
        .border(1.0, ui.border)
        .cursor(Cursor::Default)
        .role("menu")
        .label(messages.get(Message::MenuTerminal))
        .absolute(x, y)
        .modal(true, |s: &mut Cacharrito| s.menu = None)
        .children(items)
}
