//! Showing up to four tabs next to each other, with dividers that can be moved.
//!
//! The tab bar stays in charge: its pages hold a [`Slot`] each, which the tab leaves
//! while it is shown in a cell of the split view.

use super::*;

const MAX_CELLS: usize = 4;

mod slot {
    use super::*;

    #[derive(Default)]
    pub struct Slot {
        /// Owned by whatever it is shown in.
        pub tab: glib::WeakRef<Tab>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Slot {
        const NAME: &'static str = "MXtermSlot";
        type Type = super::Slot;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for Slot {}
    impl WidgetImpl for Slot {}
    impl BinImpl for Slot {}
}

glib::wrapper! {
    /// The place of a tab in the tab view.
    pub struct Slot(ObjectSubclass<slot::Slot>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Slot {
    pub fn new(tab: &Tab) -> Self {
        let slot: Self = glib::Object::new();
        slot.imp().tab.set(Some(tab));
        slot.set_child(Some(tab));
        slot
    }
}

pub fn tab_of(page: &adw::TabPage) -> Option<Tab> {
    page.child().downcast_ref::<Slot>()?.imp().tab.upgrade()
}

/// To be called before a tab is moved: GTK never frees a widget that had the keyboard
/// in it while it was moved.
fn release_focus(tab: &Tab) {
    if let Some(root) = tab.root()
        && root.focus().is_some_and(|focus| focus.is_ancestor(tab))
    {
        root.set_focus(gtk::Widget::NONE);
    }
}

/// One space of the split view.
pub struct Cell {
    frame: gtk::Box,
    /// Holds the title and the lock.
    header: gtk::Box,
    title: gtk::Label,
    /// Shown during multi-execution.
    lock: gtk::Button,
    holder: adw::Bin,
    page: Option<adw::TabPage>,
    /// Keeps the title up to date.
    binding: Option<glib::Binding>,
}

impl Cell {
    fn new() -> Self {
        let title = gtk::Label::builder()
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["caption-heading"])
            .hexpand(true)
            .build();
        // Without the focus, which belongs to the terminals. There is a key for it.
        let lock = gtk::Button::builder()
            .css_classes(["flat", "split-lock"])
            .focusable(false)
            .visible(false)
            .build();
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header.add_css_class("split-title");
        header.append(&title);
        header.append(&lock);
        let holder = adw::Bin::builder().vexpand(true).hexpand(true).build();
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.append(&header);
        frame.append(&holder);
        Self { frame, header, title, lock, holder, page: None, binding: None }
    }

    fn fill(&mut self, page: &adw::TabPage) {
        let (Some(tab), Ok(slot)) = (tab_of(page), page.child().downcast::<Slot>()) else { return };
        release_focus(&tab);
        slot.set_child(gtk::Widget::NONE);
        self.holder.set_child(Some(&tab));
        self.binding = Some(tab.bind_property("title", &self.title, "label").sync_create().build());
        self.page = Some(page.clone());
    }

    /// `unlocked` are the tabs that are not locked; the last one cannot be.
    fn show_lock(&self, is_multi_exec: bool, unlocked: &[Tab]) {
        let tab = self.page.as_ref().and_then(tab_of);
        let is_locked = tab.as_ref().is_some_and(|tab| tab.is_locked());
        let is_last = matches!(unlocked, [last] if tab.as_ref() == Some(last));
        let (icon, tooltip) = if is_locked {
            ("changes-prevent-symbolic", "Locked: Gets Nothing You Type (Ctrl+Shift+L)")
        } else if is_last {
            ("changes-allow-symbolic", "Cannot Be Locked: The Last One That Gets What You Type")
        } else {
            ("changes-allow-symbolic", "Lock: Leave This One Out (Ctrl+Shift+L)")
        };
        self.lock.set_icon_name(icon);
        self.lock.set_tooltip_text(Some(tooltip));
        self.lock.set_visible(is_multi_exec);
        self.lock.set_sensitive(!is_last);
        if is_locked {
            self.header.add_css_class("locked");
        } else {
            self.header.remove_css_class("locked");
        }
    }

    /// Sends the tab back to its slot.
    fn clear(&mut self) {
        if let Some(binding) = self.binding.take() {
            binding.unbind();
        }
        let Some(page) = self.page.take() else { return };
        let tab = tab_of(&page);
        if let Some(tab) = &tab {
            release_focus(tab);
        }
        self.holder.set_child(gtk::Widget::NONE);
        if let Ok(slot) = page.child().downcast::<Slot>() {
            slot.set_child(tab.as_ref());
        }
    }
}

#[derive(Clone, Copy)]
enum Go {
    Next,
    Previous,
    To(usize),
}

/// Fills free spaces with the first of `all` that are not shown yet.
fn fill<T: Clone + PartialEq>(shown: &mut Vec<T>, all: &[T]) {
    let missing: Vec<T> = all.iter().filter(|page| !shown.contains(page)).cloned().collect();
    shown.extend(missing.into_iter().take(MAX_CELLS.saturating_sub(shown.len())));
}

/// Makes sure that a page is shown: in a free space, or else in place of the last one.
fn show<T: PartialEq>(shown: &mut Vec<T>, page: T) {
    if shown.contains(&page) {
        return;
    }
    if shown.len() >= MAX_CELLS {
        shown.pop();
    }
    shown.push(page);
}

/// Puts the pages in the order of `all`.
fn sort<T: PartialEq>(shown: &mut [T], all: &[T]) {
    shown.sort_by_key(|page| all.iter().position(|known| known == page).unwrap_or(usize::MAX));
}

/// Takes a page out. A hidden one takes its place; `all` no longer has the page. Returns the space, if it was shown.
fn remove<T: Clone + PartialEq>(shown: &mut Vec<T>, page: &T, all: &[T]) -> Option<usize> {
    let index = shown.iter().position(|known| known == page)?;
    match all.iter().find(|page| !shown.contains(page)).cloned() {
        Some(hidden) => shown[index] = hidden,
        None => _ = shown.remove(index),
    }
    Some(index)
}

impl Window {
    fn all_pages(&self) -> Vec<adw::TabPage> {
        let tabs = &self.imp().tabs;
        (0..tabs.n_pages()).map(|index| tabs.nth_page(index)).collect()
    }

    /// The keys of the tab view, which only sees them while it shows the tab itself.
    pub(super) fn add_split_view_shortcuts(&self) {
        let shortcuts = gtk::ShortcutController::new();
        shortcuts.set_propagation_phase(gtk::PropagationPhase::Capture);
        let mut keys: Vec<(String, Go)> = vec![
            ("<Ctrl>Tab|<Ctrl>Page_Down".to_owned(), Go::Next),
            ("<Ctrl><Shift>Tab|<Ctrl>Page_Up".to_owned(), Go::Previous),
            ("<Alt>0".to_owned(), Go::To(9)),
        ];
        keys.extend((1..=9).map(|number| (format!("<Alt>{number}"), Go::To(number - 1))));
        for (keys, go) in keys {
            let action = gtk::CallbackAction::new(clone!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |_, _| {
                    window.go_to_tab(go);
                    glib::Propagation::Stop
                }
            ));
            let trigger = gtk::ShortcutTrigger::parse_string(&keys);
            shortcuts.add_shortcut(gtk::Shortcut::new(trigger, Some(action)));
        }
        self.imp().split_view.add_controller(shortcuts);
    }

    pub(super) fn go_to_next_tab(&self) {
        self.go_to_tab(Go::Next);
    }

    pub(super) fn go_to_previous_tab(&self) {
        self.go_to_tab(Go::Previous);
    }

    fn go_to_tab(&self, go: Go) {
        let pages = self.all_pages();
        let selected = self.imp().tabs.selected_page();
        let current = pages.iter().position(|page| Some(page) == selected.as_ref());
        let index = match (go, current) {
            (Go::To(index), _) => index,
            (Go::Next, Some(current)) => (current + 1) % pages.len(),
            (Go::Previous, Some(current)) => (current + pages.len() - 1) % pages.len(),
            (_, None) => return,
        };
        if let Some(page) = pages.get(index) {
            self.imp().tabs.set_selected_page(page);
        }
    }

    pub(super) fn toggle_split_view(&self) {
        let imp = self.imp();
        if imp.is_split.get() {
            self.end_split_view();
        } else {
            let pages = self.all_pages();
            if pages.len() < 2 {
                return;
            }
            let mut shown = Vec::new();
            fill(&mut shown, &pages);
            if let Some(selected) = imp.tabs.selected_page() {
                show(&mut shown, selected);
            }
            imp.shown.replace(shown);
            imp.is_split.set(true);
            self.arrange_split_view();
            self.tabs_changed();
        }
        if let Some(tab) = self.active_tab() {
            tab.grab_focus();
        }
    }

    fn end_split_view(&self) {
        let imp = self.imp();
        self.end_multi_exec();
        imp.is_arranging.set(true);
        let mut cells = imp.cells.take();
        cells.iter_mut().for_each(Cell::clear);
        imp.split_view.set_child(gtk::Widget::NONE);
        imp.shown.take();
        imp.is_arranging.set(false);
        imp.is_split.set(false);
        self.tabs_changed();
    }

    /// Shows what fits the number of tabs, and whether they can be split.
    pub(super) fn tabs_changed(&self) {
        let imp = self.imp();
        let count = imp.tabs.n_pages();
        let page = match count {
            0 => "empty",
            _ if imp.is_split.get() => "split",
            _ => "tabs",
        };
        imp.pages.set_visible_child_name(page);
        if let Some(action) = self.lookup_action("split-view").and_downcast::<gio::SimpleAction>() {
            action.set_enabled(count > 1);
            action.set_state(&imp.is_split.get().to_variant());
        }
        if let Some(action) = self.lookup_action("multi-exec").and_downcast::<gio::SimpleAction>() {
            action.set_enabled(imp.is_split.get());
        }
        imp.multi_exec_button.set_visible(imp.is_split.get());
    }

    /// A tab was added, here or by dragging it from another window.
    pub(super) fn tab_arrived(&self) {
        if self.imp().is_split.get() {
            fill(&mut self.imp().shown.borrow_mut(), &self.all_pages());
            self.arrange_split_view();
        }
        self.tabs_changed();
    }

    /// Called before a tab is closed, and again when it is gone. It may also have been
    /// dragged to another window, which finds it in its slot.
    pub(super) fn tab_leaves(&self, page: &adw::TabPage) {
        let imp = self.imp();
        if !imp.is_split.get() {
            return;
        }
        let mut others = self.all_pages();
        others.retain(|known| known != page);
        let index = remove(&mut imp.shown.borrow_mut(), page, &others);
        let Some(index) = index else { return };
        if others.len() < 2 {
            self.end_split_view();
            if let Some(tab) = self.active_tab().filter(|tab| tab_of(page).as_ref() != Some(tab)) {
                tab.grab_focus();
            }
            return;
        }
        self.arrange_split_view();
        if imp.tabs.selected_page().as_ref() == Some(page) {
            // Otherwise the tab view chooses one, perhaps one that is not shown.
            let shown = imp.shown.borrow();
            let next = shown.get(index).or(shown.last()).cloned();
            drop(shown);
            if let Some(next) = next {
                imp.tabs.set_selected_page(&next);
            }
        }
    }

    /// The selected tab changed: it has to be among those shown.
    pub(super) fn follow_selected_tab(&self) {
        let imp = self.imp();
        if let (true, Some(page)) = (imp.is_split.get(), imp.tabs.selected_page()) {
            show(&mut imp.shown.borrow_mut(), page);
            self.arrange_split_view();
        }
    }

    /// The user dragged a tab to another place in the tab bar.
    pub(super) fn tab_moved(&self) {
        if self.imp().is_split.get() {
            self.arrange_split_view();
        }
    }

    /// The number of the selected tab in the tab bar changes to this one, from 0.
    #[cfg(feature = "dev-hooks")]
    pub fn move_tab(&self, position: i32) {
        let tabs = &self.imp().tabs;
        tabs.reorder_page(&tabs.selected_page().expect("a tab is open"), position);
    }

    #[cfg(feature = "dev-hooks")]
    pub fn select_tab(&self, position: i32) {
        let tabs = &self.imp().tabs;
        tabs.set_selected_page(&tabs.nth_page(position));
    }

    /// Puts the tabs that are to be shown into the cells, in the order of the tab bar.
    /// The dividers stay where they
    /// are, unless the number of cells changes.
    fn arrange_split_view(&self) {
        let imp = self.imp();
        imp.is_arranging.set(true);
        let had_focus = gtk::prelude::GtkWindowExt::focus(self).is_some();
        sort(&mut imp.shown.borrow_mut(), &self.all_pages());
        let shown = imp.shown.borrow().clone();
        let mut cells = imp.cells.take();
        let was_shown = |page| cells.iter().any(|cell| cell.page.as_ref() == Some(page));
        if !shown.iter().all(was_shown) {
            self.end_multi_exec();
        }
        if cells.len() != shown.len() {
            cells.iter_mut().for_each(Cell::clear);
            cells = (0..shown.len()).map(|index| self.new_cell(index)).collect();
            let (width, height) = (imp.pages.width(), imp.pages.height());
            imp.split_view.set_child(Some(&grid(&cells, width, height)));
        }
        for (cell, page) in cells.iter_mut().zip(&shown) {
            if cell.page.as_ref() != Some(page) {
                cell.clear();
            }
        }
        let selected = imp.tabs.selected_page();
        for (cell, page) in cells.iter_mut().zip(&shown) {
            if cell.page.is_none() {
                cell.fill(page);
            }
            if selected.as_ref() == Some(page) {
                cell.header.add_css_class("active");
            } else {
                cell.header.remove_css_class("active");
            }
        }
        imp.cells.replace(cells);
        // The last one that was not locked is gone. Unlocking another one would send it what
        // the user kept from it.
        if self.unlocked_tabs().is_empty() {
            self.end_multi_exec();
        }
        self.show_locks();
        imp.is_arranging.set(false);
        // Moving a tab took the keyboard from it. A tab that is being closed is not shown.
        if had_focus
            && gtk::prelude::GtkWindowExt::focus(self).is_none()
            && let Some(page) = selected.filter(|page| shown.contains(page))
            && let Some(tab) = tab_of(&page)
        {
            tab.grab_focus();
        }
    }

    /// Which cells multi-execution leaves out, while it is on.
    pub(super) fn show_locks(&self) {
        let is_multi_exec = self.is_multi_exec();
        let unlocked = self.unlocked_tabs();
        let cells = self.imp().cells.borrow();
        cells.iter().for_each(|cell| cell.show_lock(is_multi_exec, &unlocked));
        drop(cells);
        self.shield_locked();
    }

    fn new_cell(&self, index: usize) -> Cell {
        let cell = Cell::new();
        // The tab with the keyboard is the selected one.
        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                // GTK also moves the focus by itself, for example when the side panel goes
                // away. That must not select another tab while typing in all of them.
                if window.is_multi_exec() && !window.is_selected(index) {
                    if !window.imp().is_arranging.get() {
                        window.return_keyboard_soon();
                    }
                } else {
                    window.select_cell(index);
                }
            }
        ));
        cell.frame.add_controller(focus);
        // So it is the click that does, before the terminal takes the focus.
        let press = gtk::GestureClick::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        press.connect_pressed(clone!(
            #[weak(rename_to = window)]
            self,
            move |press, _, _, _| {
                if window.is_multi_exec() {
                    window.select_cell(index);
                }
                press.set_state(gtk::EventSequenceState::Denied);
            }
        ));
        cell.holder.add_controller(press);
        let click = gtk::GestureClick::new();
        click.connect_pressed(clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _, _, _| {
                window.select_cell(index);
                if let Some(tab) = window.active_tab() {
                    tab.grab_focus();
                }
            }
        ));
        cell.title.add_controller(click);
        cell.lock.connect_clicked(clone!(
            #[weak(rename_to = window)]
            self,
            move |_| {
                let page = window.imp().shown.borrow().get(index).cloned();
                if let Some(tab) = page.as_ref().and_then(tab_of) {
                    window.toggle_lock(&tab);
                }
            }
        ));
        cell
    }

    /// The dividers take clicks up to 6 pixels next to them, which is part of the locks.
    /// This comes before them, and only acts on locks that are shown.
    pub(super) fn add_lock_clicks(&self) {
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let pressed: Rc<RefCell<Option<gtk::Button>>> = Rc::default();
        click.connect_pressed(clone!(
            #[weak(rename_to = window)]
            self,
            #[strong]
            pressed,
            move |click, _, x, y| {
                let Some(lock) = window.lock_at(x, y) else {
                    click.set_state(gtk::EventSequenceState::Denied);
                    return;
                };
                click.set_state(gtk::EventSequenceState::Claimed);
                if !lock.is_sensitive() {
                    // As after any other click there.
                    window.return_keyboard();
                    return;
                }
                lock.set_state_flags(gtk::StateFlags::ACTIVE, false);
                pressed.replace(Some(lock));
            }
        ));
        click.connect_released(clone!(
            #[weak(rename_to = window)]
            self,
            #[strong]
            pressed,
            move |_, _, x, y| {
                let Some(lock) = pressed.take() else { return };
                lock.unset_state_flags(gtk::StateFlags::ACTIVE);
                // Moving away before letting go is how to change one's mind.
                if window.lock_at(x, y).as_ref() == Some(&lock) {
                    lock.emit_clicked();
                }
            }
        ));
        click.connect_cancel(move |_, _| {
            if let Some(lock) = pressed.take() {
                lock.unset_state_flags(gtk::StateFlags::ACTIVE);
            }
        });
        self.imp().split_view.add_controller(click);
    }

    /// The lock at this place in the split view.
    fn lock_at(&self, x: f64, y: f64) -> Option<gtk::Button> {
        let imp = self.imp();
        let place = gtk::graphene::Point::new(x as f32, y as f32);
        let cells = imp.cells.borrow();
        let mut locks = cells.iter().map(|cell| &cell.lock).filter(|lock| lock.is_mapped());
        let is_there = |lock: &&gtk::Button| {
            let place = imp.split_view.compute_point(*lock, &place);
            place.is_some_and(|at| lock.contains(at.x().into(), at.y().into()))
        };
        locks.find(is_there).cloned()
    }

    fn is_selected(&self, index: usize) -> bool {
        let imp = self.imp();
        imp.shown.borrow().get(index) == imp.tabs.selected_page().as_ref()
    }

    fn select_cell(&self, index: usize) {
        let imp = self.imp();
        // Moving tabs around also moves the focus.
        if imp.is_arranging.get() {
            return;
        }
        let page = imp.shown.borrow().get(index).cloned();
        if let Some(page) = page {
            // What has the keyboard keeps it, such as the list of files.
            imp.keeps_focus.set(true);
            imp.tabs.set_selected_page(&page);
            imp.keeps_focus.set(false);
        }
    }

    /// The titles of the cells, the active one with a star, locked ones marked, and their sizes.
    #[cfg(feature = "dev-hooks")]
    pub fn describe_split_view(&self) -> (String, String) {
        let cells = self.imp().cells.borrow();
        let titles = cells.iter().map(|cell| {
            let star = if cell.header.has_css_class("active") { "*" } else { "" };
            let is_locked = cell.lock.is_visible() && cell.header.has_css_class("locked");
            let lock = if is_locked { " [locked]" } else { "" };
            format!("{star}{}{lock}", cell.title.label())
        });
        let sizes = cells.iter().map(|c| format!("{}x{}", c.frame.width(), c.frame.height()));
        (titles.collect::<Vec<_>>().join(" | "), sizes.collect::<Vec<_>>().join(" "))
    }
}

/// Two cells side by side, or two rows of two. The third of three has the whole second row.
fn grid(cells: &[Cell], width: i32, height: i32) -> gtk::Widget {
    let paned = |orientation, size: i32, start: &gtk::Widget, end: &gtk::Widget| {
        gtk::Paned::builder()
            .orientation(orientation)
            .position(size / 2)
            .shrink_start_child(false)
            .shrink_end_child(false)
            .start_child(start)
            .end_child(end)
            .build()
            .upcast::<gtk::Widget>()
    };
    let rows: Vec<gtk::Widget> = cells
        .chunks(2)
        .map(|row| match row {
            [left, right] => paned(
                gtk::Orientation::Horizontal,
                width,
                left.frame.upcast_ref(),
                right.frame.upcast_ref(),
            ),
            _ => row[0].frame.clone().upcast(),
        })
        .collect();
    match rows.as_slice() {
        [top, bottom] => {
            let rows = paned(gtk::Orientation::Vertical, height, top, bottom);
            rows.add_css_class("split-rows");
            rows
        }
        _ => rows[0].clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_four_are_shown_and_others_replace_the_last() {
        let mut shown = Vec::new();
        fill(&mut shown, &[1, 2, 3, 4, 5, 6]);
        assert_eq!(shown, [1, 2, 3, 4]);
        show(&mut shown, 2);
        assert_eq!(shown, [1, 2, 3, 4]);
        show(&mut shown, 6);
        show(&mut shown, 5);
        assert_eq!(shown, [1, 2, 3, 5]);
        let mut shown = vec![1, 2];
        show(&mut shown, 3);
        assert_eq!(shown, [1, 2, 3]);
    }

    #[test]
    fn the_order_is_that_of_the_tabs() {
        let mut shown = vec![1, 2, 3, 6];
        sort(&mut shown, &[6, 2, 5, 1, 4, 3]);
        assert_eq!(shown, [6, 2, 1, 3]);
    }

    #[test]
    fn a_hidden_tab_takes_the_space_of_a_closed_one() {
        let mut shown = vec![1, 2, 3, 5];
        assert_eq!(remove(&mut shown, &2, &[1, 3, 4, 5]), Some(1));
        assert_eq!(shown, [1, 4, 3, 5]);
        // Neither shown nor shown any more.
        assert_eq!(remove(&mut shown, &2, &[1, 3, 4, 5]), None);
        assert_eq!(remove(&mut shown, &1, &[3, 4, 5]), Some(0));
        assert_eq!(shown, [4, 3, 5]);
    }
}
