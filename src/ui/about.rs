use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gdk_pixbuf, gio};

use super::launcher;
use super::window::Window;
use crate::app_info;

const ICON_SIZE: i32 = 96;
const TIME_AT_START: Duration = Duration::from_secs(3);

/// The app's own copy of its icon, which also works without an app menu entry.
pub fn icon(size: i32, scale: i32) -> Result<gdk::Texture, glib::Error> {
    let file = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(launcher::ICON));
    // Drawn at the display's resolution, so that it is sharp on every screen.
    let size = size * scale;
    let pixels =
        gdk_pixbuf::Pixbuf::from_stream_at_scale(&file, size, size, true, gio::Cancellable::NONE)?;
    Ok(gdk::Texture::for_pixbuf(&pixels))
}

pub fn author() -> String {
    format!("by {}", app_info::AUTHOR)
}

pub fn version() -> String {
    format!("Version {} ({})", app_info::VERSION, app_info::VERSION_DATE)
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes([class])
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build()
}

/// `adw::AboutDialog` renders the version as a button, and this app wants it to
/// be display-only, so the dialog is built from plain labels.
pub fn show(window: &Window) -> adw::Dialog {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(36)
        .margin_start(24)
        .margin_end(24)
        .build();
    match icon(ICON_SIZE, window.scale_factor()) {
        Ok(icon) => {
            let image = gtk::Image::from_paintable(Some(&icon));
            image.set_pixel_size(ICON_SIZE);
            content.append(&image);
        }
        Err(why) => eprintln!("the icon could not be drawn: {why}"),
    }
    content.append(&label(app_info::DISPLAY_NAME, "title-1"));
    content.append(&label(&author(), "body"));
    content.append(&label(&version(), "dim-label"));
    content.append(&label(app_info::URL, "body"));

    let view = adw::ToolbarView::new();
    view.add_top_bar(&adw::HeaderBar::builder().show_title(false).build());
    view.set_content(Some(&content));
    let dialog = adw::Dialog::builder()
        .title(format!("About {}", app_info::DISPLAY_NAME))
        .content_width(340)
        .child(&view)
        .build();
    window.show_popup_centered(&dialog);
    dialog
}

/// Shows it for a few seconds, or until a key or mouse button is pressed.
pub fn show_at_start(window: &Window) {
    // Such as a message that the settings could not be read.
    if window.has_popup() {
        return;
    }
    let dialog = show(window);
    let close = clone!(
        #[weak]
        dialog,
        move || {
            // Not while GTK is still handling the event.
            glib::idle_add_local_once(move || {
                if dialog.root().is_some() {
                    dialog.close();
                }
            });
        }
    );
    // The window behind it counts as well: it may be what the user clicks on.
    let windows = [dialog.root().and_downcast::<gtk::Window>(), Some(window.clone().upcast())];
    let controllers: Vec<(gtk::Window, [gtk::EventController; 2])> = windows
        .into_iter()
        .flatten()
        .map(|window| {
            let keys = gtk::EventControllerKey::new();
            keys.connect_key_pressed(clone!(
                #[strong]
                close,
                move |_, _, _, _| {
                    close();
                    glib::Propagation::Stop
                }
            ));
            let click = gtk::GestureClick::builder().button(0).build();
            click.connect_pressed(clone!(
                #[strong]
                close,
                move |_, _, _, _| close()
            ));
            let controllers = [keys.upcast::<gtk::EventController>(), click.upcast()];
            for controller in &controllers {
                controller.set_propagation_phase(gtk::PropagationPhase::Capture);
                window.add_controller(controller.clone());
            }
            (window, controllers)
        })
        .collect();
    let timer = Rc::new(Cell::new(None));
    timer.set(Some(glib::timeout_add_local_once(TIME_AT_START, {
        let timer = timer.clone();
        move || {
            // It is over, so it must not be cancelled any more.
            timer.take();
            close();
        }
    })));
    let controllers = Cell::new(controllers);
    dialog.connect_closed(move |_| {
        if let Some(timer) = timer.take() {
            timer.remove();
        }
        for (window, controllers) in controllers.take() {
            controllers.iter().for_each(|controller| window.remove_controller(controller));
        }
    });
}
