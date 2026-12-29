//! One terminal with its find bar.

use std::cell::{Cell, OnceCell, RefCell};
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::glib::{self, clone};
use gtk::{gdk, gio, pango};
use vte::prelude::*;

use super::context::Context;
use super::{find_bar, shortcuts, tab::Tab, window::Window};
use crate::askpass::server::Ticket;
use crate::incus;
use crate::ssh::{self, Connection};
use crate::terminal::{self, Palette};

/// VTE's name for the title set by the running program.
const TITLE: &str = "xterm.title";

/// What a terminal is connected to, other than a shell on this computer.
#[derive(Clone)]
pub enum Target {
    Server(Rc<Connection>),
    /// A container on this computer, or on the given server.
    Container {
        name: String,
        server: Option<Rc<Connection>>,
    },
}

impl Target {
    pub fn title(&self) -> &str {
        match self {
            Self::Server(connection) => &connection.session.name,
            Self::Container { name, .. } => name,
        }
    }

    /// Equal for targets that lead to the same place: the container, if it is one, and
    /// the saved session. Names of sessions need not be unique.
    pub fn identity(&self) -> (Option<&str>, Option<&str>) {
        let container = match self {
            Self::Server(_) => None,
            Self::Container { name, .. } => Some(name.as_str()),
        };
        (container, self.connection().map(|connection| connection.session.id.as_str()))
    }

    fn connection(&self) -> Option<&Rc<Connection>> {
        match self {
            Self::Server(connection) => Some(connection),
            Self::Container { server, .. } => server.as_ref(),
        }
    }

    /// Why the terminal should stay open after its program ended, if it should.
    /// `was_used` tells whether the user typed anything.
    fn failure(&self, status: ExitStatus, was_used: bool) -> Option<&'static str> {
        match (self, status.code()) {
            // `ssh` exits with 255 for its own errors, and otherwise with the
            // status of the remote shell, which then ended normally.
            (_, None | Some(255)) => Some("Disconnected"),
            (Self::Server(_), _) | (_, Some(0)) => None,
            // The shell was hung up, killed or terminated: the container stopped.
            (_, Some(129 | 137 | 143)) => Some("Disconnected"),
            // Such as a container without Bash, or one that is not running.
            _ => (!was_used).then_some("Could Not Open a Shell"),
        }
    }
}

/// What the user entered in one terminal and others are to receive as well.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input<'a> {
    Typed(&'a str),
    Pasted(&'a str),
}

impl<'a> Input<'a> {
    /// `sent` is what a terminal sends to its program. That includes answers to the
    /// program and movements of the mouse, which concern no other terminal: they start
    /// with Escape and are not sent while a key is pressed.
    fn from_sent(sent: &'a str, is_key: bool) -> Option<Self> {
        if is_key {
            return Some(Self::Typed(sent));
        }
        let pasted = sent.strip_prefix("\x1b[200~").and_then(|s| s.strip_suffix("\x1b[201~"));
        match pasted {
            Some(text) => Some(Self::Pasted(text)),
            None => (!sent.starts_with('\x1b')).then_some(Self::Typed(sent)),
        }
    }
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Pane {
        pub context: OnceCell<Rc<Context>>,
        pub terminal: OnceCell<vte::Terminal>,
        /// Has the keyboard in place of the terminal while that is shielded.
        pub scroller: OnceCell<gtk::ScrolledWindow>,
        /// Locked during multi-execution: nothing the user enters may get in.
        pub is_shielded: Cell<bool>,
        /// While the dialog for saving its text is open.
        pub is_saving: Cell<bool>,
        pub find_bar: OnceCell<gtk::SearchBar>,
        pub child: Cell<Option<glib::Pid>>,
        /// Absent for a local shell.
        pub target: OnceCell<Target>,
        /// The user typed something since the program started.
        pub was_used: Cell<bool>,
        /// The terminal is handling a key; only known in multi-execution mode.
        pub is_key: Cell<bool>,
        pub disconnected: OnceCell<adw::Banner>,
        /// Permission for the running `ssh` to fetch the saved password.
        pub ticket: RefCell<Option<Ticket>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Pane {
        const NAME: &'static str = "MXtermPane";
        type Type = super::Pane;
        type ParentType = adw::Bin;
    }

    impl ObjectImpl for Pane {
        fn constructed(&self) {
            self.parent_constructed();
            #[cfg(feature = "dev-hooks")]
            crate::dev_hooks::LIVE_PANES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    #[cfg(feature = "dev-hooks")]
    impl Drop for Pane {
        fn drop(&mut self) {
            crate::dev_hooks::LIVE_PANES.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    impl WidgetImpl for Pane {
        fn grab_focus(&self) -> bool {
            if self.is_shielded.get() {
                return self.scroller.get().is_some_and(|scroller| scroller.grab_focus());
            }
            self.terminal.get().is_some_and(|terminal| terminal.grab_focus())
        }
    }
    impl BinImpl for Pane {}
}

glib::wrapper! {
    pub struct Pane(ObjectSubclass<imp::Pane>)
        @extends adw::Bin, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Pane {
    /// Starts a shell, in the same folder as `beside` when splitting.
    pub fn local(context: &Rc<Context>, beside: Option<&Self>) -> Self {
        let pane = Self::new(context);
        terminal::spawn_local(
            pane.terminal(),
            beside.and_then(|other| other.imp().child.get()),
            clone!(
                #[weak]
                pane,
                move |result| pane.started(result)
            ),
        );
        pane
    }

    /// Opens a shell on the target, reusing its connection if that is up.
    pub fn connected(context: &Rc<Context>, target: Target) -> Self {
        let pane = Self::new(context);
        assert!(pane.imp().target.set(target).is_ok(), "set once");
        pane.connect();
        pane
    }

    fn connect(&self) {
        let target = self.imp().target.get().expect("not a local shell").clone();
        self.set_disconnected(None);
        let Some(connection) = target.connection().cloned() else {
            self.run(&incus::shell_command(target.title()), &[]);
            return;
        };
        let context = self.context().clone();
        let pane = self.downgrade();
        glib::spawn_future_local(async move {
            let session = &connection.session;
            let resolved = match session.validate() {
                Ok(()) => ssh::resolve(session).await,
                Err(invalid) => Err(invalid.to_string()),
            };
            // The tab may have been closed in the meantime.
            let Some(pane) = pane.upgrade() else { return };
            let resolved = match resolved {
                Ok(resolved) => resolved,
                Err(why) => {
                    pane.terminal().feed(format!("{}\r\n", why.replace('\n', "\r\n")).as_bytes());
                    pane.set_disconnected(Some("Could Not Connect"));
                    return;
                }
            };
            let (control, keep_alive) = (connection.control_path(), !resolved.has_keep_alive);
            let arguments = match &target {
                Target::Server(_) => ssh::shell_arguments(session, control, keep_alive),
                Target::Container { name, .. } => {
                    let command = incus::shell_command(name);
                    ssh::command_arguments(session, control, keep_alive, true, &command)
                }
            };
            let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
            pane.run(&arguments, &pane.offer_password(&context, &connection, &resolved));
        });
    }

    fn run(&self, arguments: &[&str], environment: &[(&'static str, String)]) {
        self.imp().was_used.set(false);
        terminal::spawn(
            self.terminal(),
            None,
            arguments,
            environment,
            clone!(
                #[weak(rename_to = pane)]
                self,
                move |result| pane.started(result)
            ),
        );
    }

    pub fn reconnect(&self) {
        // It may ask for a password, which must not appear in other terminals.
        if let Some(window) = self.window() {
            window.end_multi_exec();
        }
        self.connect();
        self.grab_focus();
    }

    fn offer_password(
        &self,
        context: &Context,
        connection: &Connection,
        resolved: &ssh::Resolved,
    ) -> Vec<(&'static str, String)> {
        let (ticket, environment) = context.terminal_login(&connection.session, resolved).unzip();
        self.imp().ticket.replace(ticket);
        environment.unwrap_or_default()
    }

    /// Shows or hides the notice with the Reconnect button.
    fn set_disconnected(&self, reason: Option<&str>) {
        let banner = self.imp().disconnected.get().expect("set in new()");
        banner.set_title(reason.unwrap_or_default());
        banner.set_revealed(reason.is_some());
        self.terminal().set_input_enabled(reason.is_none());
    }

    fn new(context: &Rc<Context>) -> Self {
        let pane: Self = glib::Object::new();
        let terminal = vte::Terminal::builder()
            .hexpand(true)
            .vexpand(true)
            .scroll_on_output(false)
            .scroll_on_keystroke(true)
            .audible_bell(false)
            .context_menu_model(&context_menu())
            .build();
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&terminal)
            .build();
        let find_bar = find_bar::build(&terminal);
        let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let disconnected = adw::Banner::builder().button_label("Reconnect").build();
        disconnected.connect_button_clicked(clone!(
            #[weak]
            pane,
            move |_| pane.reconnect()
        ));
        layout.append(&disconnected);
        layout.append(&find_bar);
        layout.append(&scroller);
        pane.set_child(Some(&layout));

        terminal.connect_child_exited(clone!(
            #[weak]
            pane,
            move |_, status| pane.child_exited(status)
        ));
        terminal.connect_termprop_changed(
            Some(TITLE),
            clone!(
                #[weak]
                pane,
                move |_, _| pane.title_changed()
            ),
        );
        terminal.connect_commit(clone!(
            #[weak]
            pane,
            move |_, sent, _| {
                pane.imp().was_used.set(true);
                if let Some(window) = pane.window()
                    && window.is_multi_exec()
                    && let Some(input) = Input::from_sent(sent, pane.imp().is_key.get())
                {
                    window.copy_input(&pane, input);
                }
            }
        ));
        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(clone!(
            #[weak]
            pane,
            move |_| {
                if let Some(tab) = pane.tab() {
                    tab.set_active_pane(&pane);
                }
            }
        ));
        pane.add_controller(focus);
        terminal.add_controller(pane.wheel_zoom());
        terminal.add_controller(pane.click_watch());
        terminal.add_controller(pane.selection_watch());
        scroller.add_controller(pane.key_watch());

        let imp = pane.imp();
        imp.terminal.set(terminal).expect("set once");
        imp.scroller.set(scroller).expect("set once");
        imp.find_bar.set(find_bar).expect("set once");
        imp.disconnected.set(disconnected).expect("set once");
        assert!(imp.context.set(context.clone()).is_ok(), "set once");
        pane.apply_settings();
        pane
    }

    pub fn terminal(&self) -> &vte::Terminal {
        self.imp().terminal.get().expect("set in new()")
    }

    fn context(&self) -> &Rc<Context> {
        self.imp().context.get().expect("set in new()")
    }

    fn tab(&self) -> Option<Tab> {
        self.ancestor(Tab::static_type()).and_downcast()
    }

    fn window(&self) -> Option<Window> {
        self.root().and_downcast()
    }

    pub fn is_shielded(&self) -> bool {
        self.imp().is_shielded.get()
    }

    /// Keeps the keyboard out of the terminal, also what an input method composes. Its
    /// input is not disabled, because then VTE would not answer the program in it either.
    pub fn set_shielded(&self, is_shielded: bool) {
        let imp = self.imp();
        if imp.is_shielded.replace(is_shielded) == is_shielded {
            return;
        }
        let (terminal, scroller) = (self.terminal(), imp.scroller.get().expect("set in new()"));
        if is_shielded {
            if self.is_focus(terminal) {
                scroller.grab_focus();
            }
            terminal.set_focusable(false);
        } else {
            terminal.set_focusable(true);
            if self.is_focus(scroller) {
                terminal.grab_focus();
            }
        }
    }

    /// Whether it gets the keys of the window, also while the window itself is not active.
    fn is_focus(&self, widget: &impl IsA<gtk::Widget>) -> bool {
        self.root().and_then(|root| root.focus()).as_ref() == Some(widget.upcast_ref())
    }

    /// Clicks in a shielded terminal still select its tab and text, but do not paste.
    fn click_watch(&self) -> gtk::GestureClick {
        let click = gtk::GestureClick::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        click.connect_pressed(clone!(
            #[weak(rename_to = pane)]
            self,
            move |click, _, _, _| {
                if pane.is_shielded() {
                    pane.grab_focus();
                    if click.current_button() == gdk::BUTTON_MIDDLE {
                        click.set_state(gtk::EventSequenceState::Claimed);
                        return;
                    }
                }
                click.set_state(gtk::EventSequenceState::Denied);
            }
        ));
        click
    }

    /// Copies what was selected with the mouse as soon as its button is released.
    ///
    /// Not whenever the selection changes: finding text and selecting all change it too.
    fn selection_watch(&self) -> gtk::EventControllerLegacy {
        // A gesture would not see the release, because the terminal claims the drag.
        let events = gtk::EventControllerLegacy::new();
        events.set_propagation_phase(gtk::PropagationPhase::Capture);
        events.connect_event(clone!(
            #[weak(rename_to = pane)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, event| {
                let is_release = event.event_type() == gdk::EventType::ButtonRelease;
                let button = event.downcast_ref::<gdk::ButtonEvent>().map(|event| event.button());
                if is_release && button == Some(gdk::BUTTON_PRIMARY) {
                    // The terminal has to handle it first.
                    glib::idle_add_local_once(move || _ = pane.copy_selection());
                }
                glib::Propagation::Proceed
            }
        ));
        events
    }

    /// Returns whether there was something to copy.
    pub fn copy_selection(&self) -> bool {
        let terminal = self.terminal();
        let has_selection = terminal.has_selection();
        if has_selection {
            terminal.copy_clipboard_format(vte::Format::Text);
        }
        has_selection
    }

    /// Handles the keys for copying and pasting that programs would get otherwise.
    fn clipboard_key(&self, keys: &gtk::EventControllerKey) -> bool {
        let scroller = self.imp().scroller.get().expect("set in new()");
        // Something else in it, such as a menu, keeps its keys.
        if !self.is_focus(self.terminal()) && !self.is_focus(scroller) {
            return false;
        }
        let event = keys.current_event().and_then(|event| event.downcast::<gdk::KeyEvent>().ok());
        let Some(event) = event else { return false };
        // As for the other shortcuts, also with a keyboard layout of another alphabet.
        let is = |accelerator: &str| {
            gtk::accelerator_parse(accelerator).is_some_and(|(key, modifiers)| {
                event.matches(key, modifiers) != gdk::KeyMatch::None
            })
        };
        if shortcuts::PASTE.iter().any(|key| is(key)) {
            // The action knows which terminal gets it if this one is locked.
            return self.activate_action("win.paste", None).is_ok();
        }
        // Without a selection, the program gets it, which it stops.
        if !is(shortcuts::COPY_SELECTED) || !self.copy_selection() {
            return false;
        }
        // So that pressing it again stops the program.
        self.terminal().unselect_all();
        true
    }

    /// Handles a key as if it was pressed in this terminal.
    fn forward_key(&self, keys: &gtk::EventControllerKey) -> bool {
        self.imp().is_key.set(true);
        let is_handled = keys.forward(self.terminal());
        self.imp().is_key.set(false);
        is_handled
    }

    /// Receives what was entered in another terminal.
    pub fn enter(&self, input: Input) {
        let terminal = self.terminal();
        if !terminal.is_input_enabled() {
            return;
        }
        match input {
            Input::Typed(text) => terminal.feed_child(text.as_bytes()),
            // Marked as pasted if the program in this terminal wants that.
            Input::Pasted(text) => terminal.paste_text(text),
        }
    }

    /// Tells what the terminal sends because of a key from what it sends by itself, by
    /// handing it the key from its parent.
    fn key_watch(&self) -> gtk::EventControllerKey {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(clone!(
            #[weak(rename_to = pane)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |keys, _, _, _| {
                if pane.clipboard_key(keys) {
                    return glib::Propagation::Stop;
                }
                let Some(window) = pane.window().filter(Window::is_multi_exec) else {
                    return glib::Propagation::Proceed;
                };
                if pane.is_shielded() {
                    // Something else in it, such as a menu, keeps its keys.
                    let scroller = pane.imp().scroller.get().expect("set in new()");
                    if !pane.is_focus(scroller) && !pane.is_focus(pane.terminal()) {
                        return glib::Propagation::Proceed;
                    }
                    // For the others, which pass it on among themselves.
                    if let Some(receiver) = window.input_pane() {
                        receiver.forward_key(keys);
                    }
                    return glib::Propagation::Stop;
                }
                // Its menu has the focus while that is open.
                if pane.terminal().has_focus() && pane.forward_key(keys) {
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
        keys
    }

    /// Applies the font, scrollback and current theme colours.
    pub fn apply_settings(&self) {
        let config = self.context().config();
        let mut font = pango::FontDescription::from_string(config.settings.font());
        // Without a fallback, a missing font would be replaced by one whose
        // letters differ in width.
        font.set_family(&format!("{},Monospace", font.family().unwrap_or_default()));
        let terminal = self.terminal();
        terminal.set_font_desc(Some(&font));
        terminal.set_scrollback_lines(config.settings.scrollback_lines.into());
        Palette::for_theme(adw::StyleManager::default().is_dark()).apply(terminal);
    }

    pub fn title(&self) -> String {
        if let Some(target) = self.imp().target.get() {
            return target.title().to_owned();
        }
        self.terminal()
            .termprop_string(TITLE)
            .0
            .filter(|title| !title.is_empty())
            .map_or_else(|| "Terminal".to_owned(), Into::into)
    }

    fn title_changed(&self) {
        if let Some(tab) = self.tab() {
            tab.refresh_title();
        }
    }

    fn started(&self, result: Result<glib::Pid, glib::Error>) {
        match result {
            Ok(pid) => self.imp().child.set(Some(pid)),
            Err(error) => {
                self.terminal().feed(format!("Could not start: {error}\r\n").as_bytes());
                if self.imp().target.get().is_some() {
                    self.set_disconnected(Some("Could Not Connect"));
                }
            }
        }
    }

    fn child_exited(&self, status: i32) {
        self.imp().child.set(None);
        self.imp().ticket.replace(None);
        let target = self.imp().target.get();
        let was_used = self.imp().was_used.get();
        let failure = target.and_then(|t| t.failure(ExitStatus::from_raw(status), was_used));
        if failure.is_some() {
            self.set_disconnected(failure);
            return;
        }
        if let Some(tab) = self.tab() {
            if target.is_some() {
                // Seen only if the user keeps the tab for a running transfer.
                self.set_disconnected(Some("Session Ended"));
            }
            tab.remove_pane(self);
        }
    }

    pub fn is_disconnected(&self) -> bool {
        self.imp().disconnected.get().expect("set in new()").is_revealed()
    }

    /// Whether closing would interrupt something.
    pub fn is_busy(&self) -> bool {
        self.imp().child.get().is_some_and(|pid| {
            self.imp().target.get().is_some() || terminal::is_busy(self.terminal(), pid)
        })
    }

    pub fn find(&self) {
        self.imp().find_bar.get().expect("set in new()").set_search_mode(true);
    }

    /// Forgets all text but the line with the cursor, which moves to the top. So the prompt
    /// stays, with what the user has typed there. The program in the terminal gets no input.
    pub fn clear_scrollback(&self) {
        let terminal = self.terminal();
        let Some(rows) = terminal.vadjustment() else { return };
        let has_scrollback = rows.upper() - rows.lower() > rows.page_size();
        let first_on_screen = rows.lower().max(rows.upper() - rows.page_size()) as i64;
        let (column, row) = terminal.cursor_position();
        let above = row - first_on_screen;
        let lines = terminal.scrollback_lines();
        terminal.set_scrollback_lines(0);
        terminal.set_scrollback_lines(lines);
        if above > 0 {
            // Deletes the lines above, puts the cursor back into its own, and clears the
            // scrollback again, because the deleted lines have moved there.
            let delete = format!("\x1b[H\x1b[{above}M\x1b[1;{}H\x1b[3J", column + 1);
            terminal.feed(delete.as_bytes());
        }
        // Programs that use the whole screen, such as an editor, have no scrollback. They draw
        // it again when its size changes.
        if !has_scrollback && let Some(pty) = terminal.pty() {
            let terminal = terminal.clone();
            // The size of the window may change in between.
            let size = move |less: i64| {
                let (rows, columns) = (terminal.row_count() - less, terminal.column_count());
                _ = pty.set_size(rows as i32, columns as i32);
            };
            size(1);
            glib::timeout_add_local_once(REDRAW_DELAY, move || size(0));
        }
    }

    /// Asks for a file and writes everything into it that the terminal still remembers.
    pub fn save_text(&self) {
        // Holding the keys down must not open one dialog after the other.
        if self.imp().is_saving.replace(true) {
            return;
        }
        // What is there now, even if the terminal goes on or closes while the user chooses.
        let text = self.all_text();
        let dialog = gtk::FileDialog::builder()
            .title("Save Text to File")
            .modal(false)
            .initial_name(file_name(&self.title()))
            .build();
        if let Some(documents) = glib::user_special_dir(glib::UserDirectory::Documents) {
            dialog.set_initial_folder(Some(&gio::File::for_path(documents)));
        }
        let window = self.window();
        let pane = self.downgrade();
        glib::spawn_future_local(async move {
            let chosen = dialog.save_future(window.as_ref()).await;
            if let Some(pane) = pane.upgrade() {
                pane.imp().is_saving.set(false);
            }
            // Without a file, the user has cancelled.
            let Ok(file) = chosen else { return };
            let result = match text {
                Ok(text) => write_text(&file, text).await,
                Err(error) => Err(error),
            };
            if let (Err(error), Some(window)) = (result, window) {
                window.show_message("Text Was Not Saved", &error.to_string());
            }
        });
    }

    /// Lines that were too long for the window are whole again.
    pub fn all_text(&self) -> Result<glib::Bytes, glib::Error> {
        let memory = gio::MemoryOutputStream::new_resizable();
        let cancellable = gio::Cancellable::NONE;
        self.terminal().write_contents_sync(&memory, vte::WriteFlags::Default, cancellable)?;
        memory.close(cancellable)?;
        Ok(memory.steal_as_bytes())
    }

    /// Ctrl and the mouse wheel change the text size of the terminal under the pointer.
    fn wheel_zoom(&self) -> gtk::EventControllerScroll {
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        // Before the terminal scrolls, or passes it on to the program in it.
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        // Touchpads and some wheels send small parts of a step.
        let pending = Cell::new(0.0);
        wheel.connect_scroll(clone!(
            #[weak(rename_to = pane)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |wheel, _, distance| {
                if !wheel.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                    pending.set(0.0);
                    return glib::Propagation::Proceed;
                }
                let is_pixels = wheel.unit() == gdk::ScrollUnit::Surface;
                let steps = if is_pixels { distance / PIXELS_PER_STEP } else { distance };
                let total = pending.get() + steps;
                pending.set(total.fract());
                let step = if total < 0.0 { Zoom::In } else { Zoom::Out };
                for _ in 0..total.abs() as u32 {
                    pane.zoom(step);
                }
                glib::Propagation::Stop
            }
        ));
        wheel
    }

    pub fn zoom(&self, step: Zoom) {
        let terminal = self.terminal();
        let scale = match step {
            Zoom::In => terminal.font_scale() * 1.1,
            Zoom::Out => terminal.font_scale() / 1.1,
            Zoom::Reset => 1.0,
        };
        terminal.set_font_scale(scale.clamp(0.3, 5.0));
    }
}

/// Long enough for a program on a server to notice both sizes.
const REDRAW_DELAY: Duration = Duration::from_millis(100);

/// How far two fingers move on a touchpad for one step of the text size.
const PIXELS_PER_STEP: f64 = 30.0;

#[derive(Clone, Copy)]
pub enum Zoom {
    In,
    Out,
    Reset,
}

/// Replaces the file only when everything has been written.
async fn write_text(file: &gio::File, text: glib::Bytes) -> Result<(), glib::Error> {
    let written = file.replace_contents_future(text, None, false, gio::FileCreateFlags::NONE);
    written.await.map(|_| ()).map_err(|(_, error)| error)
}

/// A name for the saved text, such as "Web 1 2026-12-29 14-05-09.txt".
fn file_name(title: &str) -> String {
    let now = glib::DateTime::now_local().and_then(|now| now.format("%Y-%m-%d %H-%M-%S"));
    // The program in a local terminal chooses its title. Windows drives allow fewer characters.
    let is_allowed = |c: char| !c.is_control() && !r#"<>:"/\|?*"#.contains(c);
    let title: String =
        title.chars().map(|c| if is_allowed(c) { c } else { '-' }).take(60).collect();
    let title = title.trim_start_matches(['.', ' ']);
    format!("{title} {}.txt", now.unwrap_or_default()).trim_start().to_owned()
}

fn context_menu() -> gio::Menu {
    let with_key = |label, action, key: &str| {
        let item = gio::MenuItem::new(Some(label), Some(action));
        item.set_attribute_value("accel", Some(&key.to_variant()));
        item
    };
    let section = |items: &[(&str, &str)]| {
        let menu = gio::Menu::new();
        for (label, action) in items {
            menu.append(Some(label), Some(action));
        }
        menu
    };
    let menu = gio::Menu::new();
    let edit = section(&[
        ("Select All", "win.select-all"),
        ("Find…", "win.find"),
        ("Save Text to File…", "win.save-text"),
        ("Clear Scrollback", "win.clear-scrollback"),
    ]);
    edit.prepend_item(&with_key("Paste", "win.paste", shortcuts::PASTE[0]));
    edit.prepend_item(&with_key("Copy", "win.copy", shortcuts::COPY_SELECTED));
    menu.append_section(None, &edit);
    menu.append_section(
        None,
        &section(&[
            ("Larger Text", "win.zoom-in"),
            ("Smaller Text", "win.zoom-out"),
            ("Normal Text Size", "win.zoom-reset"),
        ]),
    );
    menu.append_section(
        None,
        &section(&[
            ("Split Right", "win.split-right"),
            ("Split Down", "win.split-down"),
            ("Close Terminal", "win.close-pane"),
        ]),
    );
    menu
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_user_enters_is_copied() {
        let typed = |text| Some(Input::Typed(text));
        assert_eq!(Input::from_sent("\x1b[A", true), typed("\x1b[A"));
        assert_eq!(Input::from_sent("\r", true), typed("\r"));
        // From an input method, or pasted where the program does not ask for marks.
        assert_eq!(Input::from_sent("ls é", false), typed("ls é"));
        let pasted = Input::from_sent("\x1b[200~a\rb\x1b[201~", false);
        assert_eq!(pasted, Some(Input::Pasted("a\rb")));
        // The position of the cursor, the kind of terminal, a click and lost focus.
        for answer in ["\x1b[1;6R", "\x1b[?61;1;21;22;28c", "\x1b[<0;5;5M", "\x1b[O"] {
            assert_eq!(Input::from_sent(answer, false), None);
        }
    }

    #[test]
    fn a_title_makes_a_safe_file_name() {
        assert!(file_name("Web 1").starts_with("Web 1 2"));
        assert!(file_name("me@pc: ~/a/b").starts_with("me@pc- ~-a-b 2"));
        assert!(file_name("../../.bashrc\n").starts_with("-..-.bashrc- 2"));
        assert!(file_name(" ").starts_with('2') && file_name("").ends_with(".txt"));
        assert!(file_name(&"é".repeat(500)).len() < 255);
    }

    #[test]
    fn a_container_that_never_opened_keeps_its_message() {
        let container = Target::Container { name: "c".into(), server: None };
        let failure = |code: i32, was_used| {
            container.failure(ExitStatus::from_raw(code << 8), was_used).is_some()
        };
        assert!(!failure(0, false) && !failure(127, true) && !failure(130, true));
        assert!(failure(127, false) && failure(1, false));
        assert!(failure(137, true) && failure(255, true));
    }
}
