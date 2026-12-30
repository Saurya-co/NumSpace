//! NumSpace component kit. Widgets draw with tokens from `theme` only.

use crate::theme::*;
use egui::{
    pos2, vec2, Color32, CornerRadius, CursorIcon, Frame, Rect, Response, RichText, Sense, Stroke,
    Role, StrokeKind, TextEdit, Ui, WidgetInfo,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Quiet,
    Ghost,
    Danger,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    None,
    Select(usize),
    Close(usize),
    Add,
}

fn paint_focus(ui: &Ui, rect: Rect, radius: u8, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(radius.saturating_add(2)),
            Stroke::new(2.0, accent()),
            StrokeKind::Outside,
        );
    }
}

/// Action button. Primary is reserved for the one main task on a screen.
pub fn button(ui: &mut Ui, label: &str, kind: Kind) -> Response {
    let enabled = ui.is_enabled();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), sans_medium(TS_BASE), ink());
    let size = vec2((galley.size().x + SP24).max(64.0), SP32);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered() && enabled;
    let pressed = resp.is_pointer_button_down_on() && enabled;

    let radius = CornerRadius::same(R_CONTROL);
    let (fill, fg, stroke) = if !enabled {
        (well(), disabled(), Stroke::new(1.0, border()))
    } else {
        match kind {
            Kind::Primary => (
                if pressed {
                    accent_press()
                } else if hovered {
                    accent_hover()
                } else {
                    accent()
                },
                on_accent(),
                Stroke::NONE,
            ),
            Kind::Quiet => (
                if pressed {
                    active_bg()
                } else if hovered {
                    hover_bg()
                } else {
                    surface()
                },
                ink(),
                Stroke::new(1.0, if hovered { border_strong() } else { border() }),
            ),
            Kind::Ghost => (
                if pressed {
                    active_bg()
                } else if hovered {
                    hover_bg()
                } else {
                    Color32::TRANSPARENT
                },
                if hovered { ink() } else { muted() },
                Stroke::NONE,
            ),
            Kind::Danger => (
                if pressed {
                    active_bg()
                } else {
                    red_bg()
                },
                red_fg(),
                Stroke::new(1.0, red_fg()),
            ),
        }
    };

    let p = ui.painter();
    if fill != Color32::TRANSPARENT || stroke != Stroke::NONE {
        p.rect(rect, radius, fill, stroke, StrokeKind::Inside);
    }
    p.galley(rect.center() - galley.size() / 2.0, galley, fg);
    paint_focus(ui, rect, R_CONTROL, &resp);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Toggle or navigation item. Active state uses the accent tint, border, and text.
pub fn toggle(ui: &mut Ui, label: &str, active: bool) -> Response {
    let enabled = ui.is_enabled();
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), sans_medium(TS_BASE), ink());
    let size = vec2((galley.size().x + SP24).max(56.0), SP32);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered() && enabled;
    let radius = CornerRadius::same(R_CONTROL);

    let (fill, fg, stroke) = if !enabled {
        (well(), disabled(), Stroke::NONE)
    } else if active {
        (accent_soft(), accent_text(), Stroke::new(1.0, accent_border()))
    } else if hovered {
        (hover_bg(), ink(), Stroke::new(1.0, border()))
    } else {
        (Color32::TRANSPARENT, muted(), Stroke::NONE)
    };
    let p = ui.painter();
    if fill != Color32::TRANSPARENT || stroke != Stroke::NONE {
        p.rect(rect, radius, fill, stroke, StrokeKind::Inside);
    }
    p.galley(rect.center() - galley.size() / 2.0, galley, fg);
    paint_focus(ui, rect, R_CONTROL, &resp);
    resp.widget_info(|| {
        WidgetInfo::selected(Role::Button, enabled, active, label)
    });
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Compact text link for secondary row actions.
pub fn link_button(ui: &mut Ui, label: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), sans_medium(TS_SM), accent_text());
    let size = vec2(galley.size().x + SP8, SP24);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(R_XS), accent_soft());
    }
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, accent_text());
    paint_focus(ui, rect, R_XS, &resp);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Compact list row used by sidebars, palettes, Reference, and Toolboxes.
pub fn list_row(ui: &mut Ui, title: &str, meta: &str, active: bool) -> Response {
    let full = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(full, SP32), Sense::click());
    let hovered = resp.hovered();
    let radius = CornerRadius::same(R_CONTROL);
    let (fill, stroke) = if active {
        (accent_soft(), Stroke::new(1.0, accent_border()))
    } else if hovered {
        (hover_bg(), Stroke::new(1.0, border()))
    } else {
        (Color32::TRANSPARENT, Stroke::NONE)
    };
    let p = ui.painter();
    if fill != Color32::TRANSPARENT {
        p.rect(rect, radius, fill, stroke, StrokeKind::Inside);
    }
    if active {
        let bar = Rect::from_min_size(
            pos2(rect.left() + SP4, rect.top() + SP8),
            vec2(2.0, rect.height() - SP16),
        );
        p.rect_filled(bar, CornerRadius::same(R_PILL), accent());
    }
    let title_color = if active { accent_text() } else { ink() };
    let meta_color = if active { accent_text() } else { muted() };
    let title_pos = pos2(rect.left() + SP12, rect.center().y - SP8);
    p.text(title_pos, egui::Align2::LEFT_CENTER, title, mono_medium(TS_BASE), title_color);
    if !meta.is_empty() {
        let w = ui
            .painter()
            .layout_no_wrap(meta.to_owned(), mono(TS_XS), meta_color)
            .size()
            .x;
        p.text(
            pos2(rect.right() - SP8 - w, rect.center().y),
            egui::Align2::LEFT_CENTER,
            meta,
            mono(TS_XS),
            meta_color,
        );
    }
    paint_focus(ui, rect, R_CONTROL, &resp);
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, active, title));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn badge(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), mono_medium(TS_XS), fg);
    let w = galley.size().x + SP16;
    let (rect, _) = ui.allocate_exact_size(vec2(w, SP24), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(R_CHIP), bg);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, fg);
}

/// Two-line command palette row with hint and shortcut.
pub fn palette_row(ui: &mut Ui, label: &str, hint: &str, shortcut: &str, active: bool) -> Response {
    let full = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(full, SP48), Sense::click());
    let hovered = resp.hovered();
    let radius = CornerRadius::same(R_CONTROL);
    let (fill, stroke) = if active {
        (accent_soft(), Stroke::new(1.0, accent_border()))
    } else if hovered {
        (hover_bg(), Stroke::new(1.0, border()))
    } else {
        (Color32::TRANSPARENT, Stroke::NONE)
    };
    let p = ui.painter();
    if fill != Color32::TRANSPARENT {
        p.rect(rect, radius, fill, stroke, StrokeKind::Inside);
    }
    if active {
        let bar = Rect::from_min_size(
            pos2(rect.left() + SP4, rect.top() + SP8),
            vec2(2.0, rect.height() - SP16),
        );
        p.rect_filled(bar, CornerRadius::same(R_PILL), accent());
    }
    let fg = if active { accent_text() } else { ink() };
    p.text(
        pos2(rect.left() + SP12, rect.top() + SP12),
        egui::Align2::LEFT_CENTER,
        label,
        sans_medium(TS_BASE),
        fg,
    );
    let hint_galley = p.layout(
        hint.to_owned(),
        sans(TS_SM),
        muted(),
        rect.width() - SP64 - SP8,
    );
    p.galley(pos2(rect.left() + SP12, rect.top() + SP24), hint_galley, muted());
    if !shortcut.is_empty() {
        p.text(
            pos2(rect.right() - SP12, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            shortcut,
            mono(TS_XS),
            muted(),
        );
    }
    paint_focus(ui, rect, R_CONTROL, &resp);
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, active, label));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Keycap hint used in menus, palette footer, and tooltips.
pub fn kbd(ui: &mut Ui, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), mono(TS_XS), muted());
    let size = vec2(galley.size().x + SP8, SP16);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(R_XS),
        well(),
        Stroke::new(1.0, border()),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, muted());
}

pub fn card() -> Frame {
    Frame::new()
        .fill(surface())
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(CornerRadius::same(R_PANEL))
        .inner_margin(margin(SP16, SP16, SP12, SP12))
}

pub fn modal_frame() -> Frame {
    // Elevation is borders only. No shadow is added here or anywhere else.
    Frame::new()
        .fill(raised())
        .stroke(Stroke::new(1.0, border_strong()))
        .corner_radius(CornerRadius::same(R_MODAL))
        .inner_margin(margin(SP24, SP24, SP24, SP24))
}

pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(sans_medium(TS_SM)).color(muted()));
}

pub fn note_box(ui: &mut Ui, text: &str, bg: Color32, fg: Color32) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(CornerRadius::same(R_CONTROL))
        .inner_margin(margin(SP12, SP12, SP8, SP8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).font(sans(TS_SM)).color(fg));
        });
}

/// Compact filled input. Use `TextEdit::singleline(...).frame(false)` inside.
pub fn input_frame<R>(ui: &mut Ui, show: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    Frame::new()
        .fill(raised())
        .stroke(Stroke::new(1.0, border()))
        .corner_radius(CornerRadius::same(R_CONTROL))
        .inner_margin(margin(SP8, SP8, SP4, SP4))
        .show(ui, show)
}

pub fn text_input(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    let mut out = None;
    input_frame(ui, |ui| {
        out = Some(
            ui.add(
                TextEdit::singleline(value)
                    .frame(egui::Frame::NONE)
                    .hint_text(RichText::new(hint).color(muted()))
                    .font(sans(TS_BASE))
                    .desired_width(f32::INFINITY),
            ),
        );
    });
    out.expect("text input")
}

/// Horizontal rule using the border token.
pub fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, border()),
    );
}

/// Top-bar command palette trigger. Looks like a field, behaves like a button.
pub fn command_button(ui: &mut Ui, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, SP32), Sense::click());
    let hovered = resp.hovered();
    let (fill, stroke) = if hovered {
        (hover_bg(), Stroke::new(1.0, border_strong()))
    } else {
        (well(), Stroke::new(1.0, border()))
    };
    ui.painter().rect(rect, CornerRadius::same(R_CONTROL), fill, stroke, StrokeKind::Inside);
    let label = "Search files, helpers and actions";
    ui.painter().text(
        pos2(rect.left() + SP12, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        sans(TS_BASE),
        muted(),
    );
    let hint = "Ctrl K";
    let galley = ui.painter().layout_no_wrap(hint.to_owned(), mono(TS_XS), muted());
    let key_rect = Rect::from_center_size(
        pos2(rect.right() - SP8 - (galley.size().x + SP12) / 2.0, rect.center().y),
        vec2(galley.size().x + SP12, SP24),
    );
    ui.painter().rect(
        key_rect,
        CornerRadius::same(R_XS),
        raised(),
        Stroke::new(1.0, border()),
        StrokeKind::Inside,
    );
    ui.painter().galley(key_rect.center() - galley.size() / 2.0, galley, muted());
    paint_focus(ui, rect, R_CONTROL, &resp);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Menu row with an optional right-aligned shortcut hint.
pub fn menu_item(ui: &mut Ui, label: &str, shortcut: &str) -> bool {
    let mut b = egui::Button::new(RichText::new(label).font(sans(TS_BASE)).color(ink())).frame(false);
    if !shortcut.is_empty() {
        b = b.shortcut_text(RichText::new(shortcut).font(mono(TS_XS)).color(muted()));
    }
    ui.add(b).clicked()
}

/// App tab strip. Returns one action per frame at most.
pub fn tabs(
    ui: &mut Ui,
    names: &[String],
    active: usize,
    dirty: &[bool],
    can_close: bool,
) -> TabAction {
    let mut action = TabAction::None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SP4;
        for (i, name) in names.iter().enumerate() {
            let active_tab = i == active;
            let label = if dirty.get(i).copied().unwrap_or(false) {
                format!("{name} •")
            } else {
                name.clone()
            };
            let galley = ui
                .painter()
                .layout_no_wrap(label.clone(), sans_medium(TS_SM), ink());
            let close_w = if can_close { SP16 } else { 0.0 };
            let size = vec2(galley.size().x + SP24 + close_w, SP32);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            let hovered = resp.hovered();
            let radius = CornerRadius::same(R_CONTROL);
            let fill = if active_tab {
                surface()
            } else if hovered {
                hover_bg()
            } else {
                Color32::TRANSPARENT
            };
            let stroke = if active_tab {
                Stroke::new(1.0, border())
            } else {
                Stroke::NONE
            };
            let fg = if active_tab {
                ink()
            } else if hovered {
                ink()
            } else {
                muted()
            };
            let p = ui.painter();
            if fill != Color32::TRANSPARENT {
                p.rect(rect, radius, fill, stroke, StrokeKind::Inside);
            }
            if active_tab {
                let line = Rect::from_min_size(
                    pos2(rect.left() + SP8, rect.bottom() - 2.0),
                    vec2(rect.width() - SP16, 2.0),
                );
                p.rect_filled(line, CornerRadius::same(R_PILL), accent());
            }
            p.galley(
                pos2(rect.left() + SP12, rect.center().y - galley.size().y / 2.0),
                galley,
                fg,
            );
            if can_close {
                let x_color = if hovered || active_tab { muted() } else { disabled() };
                p.text(
                    pos2(rect.right() - SP12, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "×",
                    sans(TS_MD),
                    x_color,
                );
            }
            paint_focus(ui, rect, R_CONTROL, &resp);
            resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, active_tab, name));
            if resp.clicked() {
                let close_hit = can_close
                    && ui
                        .ctx()
                        .pointer_interact_pos()
                        .map(|p| p.x > rect.right() - SP24 - SP4)
                        .unwrap_or(false);
                action = if close_hit {
                    TabAction::Close(i)
                } else {
                    TabAction::Select(i)
                };
            }
        }
        let (rect, resp) = ui.allocate_exact_size(vec2(SP32, SP32), Sense::click());
        let fill = if resp.hovered() { hover_bg() } else { Color32::TRANSPARENT };
        if fill != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(R_CONTROL), fill);
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "+",
            sans(TS_MD),
            if resp.hovered() { ink() } else { muted() },
        );
        paint_focus(ui, rect, R_CONTROL, &resp);
        if resp.clicked() {
            action = TabAction::Add;
        }
    });
    action
}
