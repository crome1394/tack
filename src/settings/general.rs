//! The Editor page: default color, size, and how images first show.

use super::{EditorHook, Page, Write, grid, label};
use crate::config::{Settings, StartView, toml_string};
use crate::editor::doc::Rgba;
use crate::editor::state::{SIZE_MAX, SIZE_MIN};
use gtk::{gdk, prelude::*};

fn to_gdk(c: Rgba) -> gdk::RGBA {
    gdk::RGBA::new(c.r as f32, c.g as f32, c.b as f32, c.a as f32)
}

/// "#rrggbb", or "#rrggbbaa" when the color is see-through.
fn to_hex(c: &gdk::RGBA) -> String {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let hex = format!(
        "#{:02x}{:02x}{:02x}",
        byte(c.red()),
        byte(c.green()),
        byte(c.blue())
    );
    match byte(c.alpha()) {
        255 => hex,
        a => format!("{hex}{a:02x}"),
    }
}

pub fn page(settings: &Settings, hook: Option<EditorHook>) -> Page {
    let g = grid();

    let color_button = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
    color_button.set_rgba(&to_gdk(Rgba::parse(&settings.color).unwrap_or(Rgba::RED)));
    color_button.set_halign(gtk::Align::Start);
    g.attach(&label("Default color"), 0, 0, 1, 1);
    g.attach(&color_button, 1, 0, 1, 1);

    let size_spin = gtk::SpinButton::with_range(SIZE_MIN, SIZE_MAX, 1.0);
    size_spin.set_value(settings.size);
    size_spin.set_halign(gtk::Align::Start);
    size_spin.set_tooltip_text(Some("Line width, text size, and effect strength"));
    g.attach(&label("Default size"), 0, 1, 1, 1);
    g.attach(&size_spin, 1, 1, 1, 1);

    let actual = gtk::ToggleButton::with_label("1:1");
    let fit = gtk::ToggleButton::with_label("Fit to window");
    fit.set_group(Some(&actual));
    actual.set_active(settings.view == StartView::Actual);
    fit.set_active(settings.view == StartView::Fit);
    let views = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    views.add_css_class("linked");
    views.append(&actual);
    views.append(&fit);
    g.attach(&label("Open images at"), 0, 2, 1, 1);
    g.attach(&views, 1, 2, 1, 1);

    let read = {
        let (color_button, size_spin, fit) = (color_button.clone(), size_spin.clone(), fit.clone());
        move || {
            let view = if fit.is_active() {
                StartView::Fit
            } else {
                StartView::Actual
            };
            (
                to_hex(&color_button.rgba()),
                size_spin.value().round(),
                view,
            )
        }
    };
    let collect = {
        let read = read.clone();
        Box::new(move || {
            let (color, size, view) = read();
            Ok(vec![
                Write::new("general", "default-color", toml_string(&color)),
                Write::new("general", "default-size", format!("{}", size as i64)),
                Write::new("general", "default-view", toml_string(view.key())),
            ])
        })
    };
    let saved: Box<dyn Fn()> = match hook {
        None => Box::new(|| {}),
        Some(hook) => Box::new(move || {
            let (color, size, view) = read();
            {
                let mut e = hook.editor.borrow_mut();
                // Set the color directly, so a selected shape keeps its own.
                e.color = Rgba::parse(&color).unwrap_or(e.color);
                e.set_size(size);
                e.settings.color = color;
                e.settings.size = size;
                e.settings.view = view;
            }
            (hook.apply)(view);
        }),
    };
    Page {
        name: "editor",
        title: "Editor",
        widget: g.upcast(),
        collect,
        saved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_become_hex() {
        assert_eq!(to_hex(&gdk::RGBA::new(1.0, 0.0, 0.5, 1.0)), "#ff0080");
        assert_eq!(to_hex(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.5)), "#00000080");
    }
}
