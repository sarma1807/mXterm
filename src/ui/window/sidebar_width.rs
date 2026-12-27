//! Dragging the edge of the side panel, which libadwaita's split view does not offer.

use gtk::{gdk, graphene};

use super::*;

const MIN_WIDTH: f64 = 180.0;
/// Of the window, so that there is always room for the terminal.
const MAX_SHARE: f64 = 0.6;
/// Narrow, because it covers the end of the list.
const HANDLE_WIDTH: i32 = 5;

impl Window {
    /// Puts the side panel into the window, with an edge that can be dragged.
    pub(super) fn add_sidebar(&self, sidebar: &Sidebar) {
        let handle = gtk::Box::builder()
            .width_request(HANDLE_WIDTH)
            .halign(gtk::Align::End)
            .cursor(&gdk::Cursor::from_name("col-resize", None).expect("a standard cursor"))
            .build();
        handle.add_controller(self.sidebar_drag());
        let panel = gtk::Overlay::builder().child(sidebar).build();
        panel.add_overlay(&handle);
        let split = &self.imp().split;
        split.set_sidebar(Some(&panel));
        // Until the user chooses a width, it follows that of the window.
        split.set_max_sidebar_width(300.0);
        let saved = self.context().config().settings.sidebar_width;
        if let Some(width) = saved {
            self.set_sidebar_width(width.into());
        }
    }

    /// The panel gets narrower by itself while the window is too small for this.
    fn set_sidebar_width(&self, width: f64) {
        let split = &self.imp().split;
        split.set_sidebar_width_unit(adw::LengthUnit::Px);
        split.set_sidebar_width_fraction(MAX_SHARE);
        split.set_min_sidebar_width(MIN_WIDTH);
        split.set_max_sidebar_width(width.max(MIN_WIDTH));
    }

    fn sidebar_width(&self) -> i32 {
        self.imp().split.sidebar().map_or(0, |panel| panel.width())
    }

    fn sidebar_drag(&self) -> gtk::GestureDrag {
        let drag = gtk::GestureDrag::new();
        // From the pointer to the edge, and the width before.
        let start = Rc::new(Cell::new((0.0, 0)));
        drag.connect_drag_begin(clone!(
            #[weak(rename_to = window)]
            self,
            #[strong]
            start,
            move |drag, x, _| {
                drag.set_state(gtk::EventSequenceState::Claimed);
                let width = window.sidebar_width();
                start.set((f64::from(width) - window.pointer_in_split(drag, x), width));
            }
        ));
        drag.connect_drag_update(clone!(
            #[weak(rename_to = window)]
            self,
            #[strong]
            start,
            move |drag, offset, _| {
                let Some((x, _)) = drag.start_point() else { return };
                let limit = f64::from(window.imp().split.width()) * MAX_SHARE;
                let width = window.pointer_in_split(drag, x + offset) + start.get().0;
                window.set_sidebar_width(width.min(limit).round());
            }
        ));
        drag.connect_drag_end(clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _, _| {
                // A click on the edge is no choice.
                if window.sidebar_width() == start.get().1 {
                    return;
                }
                let width = window.imp().split.max_sidebar_width() as u32;
                let saved =
                    window.context().update(|config| config.settings.sidebar_width = Some(width));
                if let Err(why) = saved {
                    window.show_message("Width Was Not Saved", &why);
                }
            }
        ));
        drag
    }

    /// The edge moves along with the pointer, so its own coordinates are of no use.
    fn pointer_in_split(&self, drag: &gtk::GestureDrag, x: f64) -> f64 {
        let point = graphene::Point::new(x as f32, 0.0);
        let found = drag.widget().and_then(|edge| edge.compute_point(&self.imp().split, &point));
        found.map_or(x, |point| point.x().into())
    }

    #[cfg(feature = "dev-hooks")]
    pub fn sidebar_width_for_test(&self) -> i32 {
        self.sidebar_width()
    }
}
