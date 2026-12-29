//! Drives the interface from a script, for the benchmark and UI tests.
//!
//! `MXTERM_SCRIPT` names a file with one command per line. A failed `until` ends the
//! process with status 1, so a script doubles as a test. Commands:
//!   `wait MS`, `action NAME [STRING]`, `press ACCELERATOR` (runs what it is bound to), `type TEXT` (`\\n` is Enter), `text`, `until TEXT`,
//!   `expect windows|tabs|panes|text-percent|live-panes|live-file-panels|sidebar-rows|dialogs|disconnected|multi-exec N`,
//!   `paste TEXT`, `select-tab POSITION`, `move-tab POSITION` (the selected one), both from 0,
//!   `save-password ID PASSWORD`, `churn N` (open and close N tabs),
//!   `expect-freed ACTION [STRING]` (open and close its dialog or window), `expect title TEXT`,
//!   `expect split TITLES` (the active one has a star, those locked end with ` [locked]`), `split-sizes` (print them), `focus` (print what has the keyboard), `watch-split MS` (print changes of the titles), `until-sidebar-width LOW HIGH`, `size WIDTH HEIGHT`, `close-window`, `reconnect`, `until-listed NAME`,
//!   `upload PATH`, `download NAME FOLDER`, `until-transferred`,
//!   `sidebar` (print it), `until-sidebar ROW`, `focus-row ROW`,
//!   `select-row ROW` (as well), `answer RESPONSE`, `accept` (press the default button), `open-container HOST NAME`,
//!   `until-text-percent N`, `toggle-group HOST GROUP` (open or close it), `group-menu HOST GROUP` (print it),
//!   `move session|incus|folder WHAT FOLDER`,
//!   `all-text` (print it, with what has scrolled away), `set-clipboard TEXT`, `until-clipboard TEXT`,
//!   `cpu`, `mem LABEL`, `shot PATH`, `shot-popup PATH`, `quit`
//! `MXTERM_START_NS` (from `date +%s%N`) makes it report the time to first frame.

use adw::prelude::*;
use gtk::glib;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use vte::prelude::*;

use crate::ui::{Item, Window};

/// Terminals and file panels not yet freed, to catch leaks when tabs close.
pub static LIVE_PANES: AtomicIsize = AtomicIsize::new(0);
pub static LIVE_FILE_PANELS: AtomicIsize = AtomicIsize::new(0);
static ATTACHED: AtomicBool = AtomicBool::new(false);

/// Only the first window runs the script.
pub fn attach(window: &Window) {
    if ATTACHED.swap(true, Ordering::Relaxed) {
        return;
    }
    report_first_frame(window);
    let Some(script) = std::env::var_os("MXTERM_SCRIPT") else {
        return;
    };
    let script = std::fs::read_to_string(script).expect("the script is readable");
    // A mistake in the script must end the run, not leave the app waiting.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        hook(info);
        std::process::exit(101);
    }));
    let window = window.clone();
    glib::spawn_future_local(async move {
        for command in script.lines().map(str::trim_start).filter(|c| !c.is_empty()) {
            run(&window, command).await;
        }
    });
}

async fn run(window: &Window, command: &str) {
    let (verb, rest) = command.split_once(' ').unwrap_or((command, ""));
    match verb {
        "wait" => {
            let ms = rest.parse().expect("wait needs milliseconds");
            glib::timeout_future(Duration::from_millis(ms)).await;
        }
        "action" => {
            let (name, argument) = match rest.split_once(' ') {
                Some((name, argument)) => (name, Some(argument.to_variant())),
                None => (rest, None),
            };
            if let Err(error) = WidgetExt::activate_action(window, name, argument.as_ref()) {
                println!("action-failed {name}: {error}");
            }
        }
        "press" => {
            let app = window.application().expect("the window belongs to the app");
            let actions = app.actions_for_accel(rest);
            let action = actions.first().unwrap_or_else(|| panic!("{rest} is not bound"));
            WidgetExt::activate_action(window, action, None).expect("the action exists");
        }
        "type" => {
            // Nothing receives it if all are locked.
            if let Some(pane) = window.input_pane() {
                pane.terminal().feed_child(rest.replace("\\n", "\n").as_bytes());
            }
        }
        "paste" => {
            // Nothing receives it if all are locked.
            if let Some(pane) = window.input_pane() {
                pane.terminal().paste_text(&rest.replace("\\n", "\n"));
            }
        }
        "set-clipboard" => window.clipboard().set_text(rest),
        "until-clipboard" => {
            let started = Instant::now();
            loop {
                let text = window.clipboard().read_text_future().await.ok().flatten();
                if text.as_deref() == Some(rest) {
                    break;
                }
                if started.elapsed() > Duration::from_secs(20) {
                    println!("the clipboard has {text:?} instead of {rest:?}");
                    std::process::exit(1);
                }
                glib::timeout_future(Duration::from_millis(20)).await;
            }
        }
        "save-password" => {
            let (id, password) = rest.split_once(' ').expect("save-password ID PASSWORD");
            window.save_password_for_test(id, password).await;
        }
        "until-sidebar-width" => {
            let (low, high) = rest.split_once(' ').expect("until-sidebar-width LOW HIGH");
            let range = low.parse::<i32>().unwrap()..=high.parse().unwrap();
            let width = || window.sidebar_width_for_test();
            wait_for(&format!("a sidebar width in {range:?}"), || range.contains(&width())).await;
            println!("sidebar width {}", width());
        }
        "size" => {
            let (width, height) = rest.split_once(' ').expect("size WIDTH HEIGHT");
            window.set_default_size(width.parse().unwrap(), height.parse().unwrap());
        }
        "select-tab" => window.select_tab(rest.parse().expect("select-tab POSITION")),
        "move-tab" => window.move_tab(rest.parse().expect("move-tab POSITION")),
        "watch-split" => {
            // Every change of the titles and sizes, with the time.
            let (started, mut last) = (Instant::now(), Default::default());
            let limit = Duration::from_millis(rest.parse().expect("watch-split MS"));
            while started.elapsed() < limit {
                let titles = window.describe_split_view();
                if titles != last {
                    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
                    println!("split {now} {} / {}", titles.0, titles.1);
                    last = titles;
                }
                glib::timeout_future(Duration::from_millis(5)).await;
            }
        }
        "focus" => {
            // What has the keyboard, and what that is in.
            let focus = gtk::prelude::GtkWindowExt::focus(window);
            let chain = std::iter::successors(focus, |widget| widget.parent());
            let names: Vec<String> = chain.take(6).map(|w| w.type_().name().to_owned()).collect();
            println!("focus {}", names.join(" < "));
        }
        "split-sizes" => println!("sizes {}", window.describe_split_view().1),
        "text" => {
            let pane = window.active_pane().expect("a terminal is open");
            println!(
                "{}",
                pane.terminal().text_format(vte::Format::Text).unwrap_or_default().trim()
            );
        }
        "all-text" => {
            let pane = window.active_pane().expect("a terminal is open");
            println!("{}", String::from_utf8_lossy(&pane.all_text().expect("it can be read")));
        }
        "expect-freed" => {
            // Opens what the action opens, a dialog or window, and closes it again.
            let known = gtk::Window::list_toplevels();
            let (name, argument) = rest.split_once(' ').unwrap_or((rest, ""));
            let argument = (!argument.is_empty()).then(|| argument.to_variant());
            WidgetExt::activate_action(window, name, argument.as_ref()).expect("it exists");
            glib::timeout_future(Duration::from_millis(250)).await;
            let mut opened: Vec<_> = gtk::Window::list_toplevels()
                .into_iter()
                .filter(|toplevel| !known.contains(toplevel))
                .filter_map(|toplevel| toplevel.downcast::<gtk::Window>().ok())
                .collect();
            assert!(!opened.is_empty(), "{name} opened nothing");
            let mut kept = Vec::new();
            let mut pending: Vec<gtk::Widget> =
                opened.iter().map(|opened| opened.clone().upcast()).collect();
            while let Some(widget) = pending.pop() {
                kept.push(widget.downgrade());
                let mut child = widget.first_child();
                while let Some(widget) = child {
                    child = widget.next_sibling();
                    pending.push(widget);
                }
            }
            while let Some(opened) = opened.pop() {
                match opened.downcast::<Window>() {
                    Ok(window) => window.close_without_asking(),
                    Err(popup) => popup.close(),
                }
            }
            glib::timeout_future(Duration::from_millis(400)).await;
            let left: Vec<_> = kept.iter().filter_map(|weak| weak.upgrade()).collect();
            let count = left.len();
            println!("{name}: {count} of {} widgets still in memory", kept.len());
            if count > 0 {
                std::process::exit(1);
            }
        }
        "churn" => {
            for _ in 0..rest.parse().expect("churn needs a count") {
                window.new_local_tab();
                glib::timeout_future(Duration::from_millis(60)).await;
                window.close_tab(&window.active_tab().expect("just opened"));
                glib::timeout_future(Duration::from_millis(30)).await;
            }
        }
        "until" => {
            // Also measures how long the interface was ever unresponsive.
            let (started, mut slowest) = (Instant::now(), Duration::ZERO);
            loop {
                let tick = Instant::now();
                glib::timeout_future(Duration::from_millis(20)).await;
                slowest = slowest.max(tick.elapsed());
                let pane = window.active_pane().expect("a terminal is open");
                let text = pane.terminal().text_format(vte::Format::Text).unwrap_or_default();
                if text.contains(rest) {
                    break;
                }
                if started.elapsed() > Duration::from_secs(20) {
                    println!("until {rest}: gave up. The terminal shows:\n{}", text.trim());
                    std::process::exit(1);
                }
            }
            let (total, slowest) = (started.elapsed().as_millis(), slowest.as_millis());
            println!("until {rest}: {total} ms, longest interface stall {slowest} ms");
        }
        "expect" => {
            let (what, expected) = rest.split_once(' ').expect("expect WHAT VALUE");
            if matches!(what, "title" | "split") {
                let title = match what {
                    "title" => window.title().unwrap_or_default().into(),
                    _ => window.describe_split_view().0,
                };
                if title != expected {
                    println!("expected the {what} {expected:?}, found {title:?}");
                    std::process::exit(1);
                }
                return;
            }
            let actual = match what {
                "windows" => {
                    Window::all(&window.application().expect("the window belongs to the app")).len()
                }
                "tabs" => window.tabs().len(),
                "multi-exec" => window.is_multi_exec().into(),
                "panes" => window.active_tab().map_or(0, |tab| tab.panes().len()),
                "text-percent" => window
                    .active_pane()
                    .map_or(0, |pane| (pane.terminal().font_scale() * 100.0).round() as usize),
                "live-panes" => LIVE_PANES.load(Ordering::Relaxed) as usize,
                "live-file-panels" => LIVE_FILE_PANELS.load(Ordering::Relaxed) as usize,
                "sidebar-rows" => window.sidebar().describe().lines().count(),
                "dialogs" => window.has_popup().into(),
                "disconnected" => window.active_pane().is_some_and(|p| p.is_disconnected()).into(),
                "files-offline" => {
                    window.active_tab().is_some_and(|tab| tab.files().is_offline()).into()
                }
                _ => panic!("unknown property {what}"),
            };
            if actual.to_string() != expected {
                println!("expected {expected} {what}, found {actual}");
                std::process::exit(1);
            }
        }
        "until-text-percent" => {
            let percent = || {
                let pane = window.active_pane().expect("a terminal is open");
                (pane.terminal().font_scale() * 100.0).round().to_string()
            };
            wait_for(&format!("text at {rest} %"), || percent() == rest).await;
        }
        "sidebar" => print!("{}", window.sidebar().describe()),
        "until-sidebar" => {
            let sidebar = window.sidebar();
            let shows = || sidebar.describe().lines().any(|line| line.trim() == rest);
            wait_for(&format!("{rest} in the sidebar"), shows).await;
        }
        "focus-row" => window.sidebar().focus_row(rest),
        "select-row" => window.sidebar().select_row(rest),
        "toggle-group" => {
            let (host, group) = rest.split_once(' ').expect("toggle-group HOST GROUP");
            window.sidebar().toggle_group(host, group);
        }
        "main-menu" => println!("{}", window.describe_main_menu()),
        "group-menu" => println!("{}", window.sidebar().describe_group_menu(rest)),
        "accept" => window.accept_for_test(),
        "answer" => window.answer_for_test(rest),
        "open-container" => {
            let (host, name) = rest.split_once(' ').expect("open-container HOST NAME");
            window.sidebar().open_container(host, name);
        }
        "move" => {
            let mut words = rest.splitn(3, ' ');
            let mut word = || words.next().unwrap_or_default().to_owned();
            let item = match (word().as_str(), word()) {
                ("session", id) => Item::Session(id),
                ("incus", id) => Item::IncusHost(id),
                (_, path) => Item::Folder(path),
            };
            window.sidebar().move_item(&item, &word());
        }
        "until-listed" => {
            let tab = window.active_tab().expect("a tab is open");
            wait_for(rest, || tab.files().names().iter().any(|name| name == rest)).await;
        }
        "upload" => {
            let tab = window.active_tab().expect("a tab is open");
            tab.files().upload(vec![rest.into()]);
            wait_for("the upload to start", || tab.files().is_transferring()).await;
        }
        "download" => {
            let (name, folder) = rest.rsplit_once(' ').expect("download NAME FOLDER");
            let tab = window.active_tab().expect("a tab is open");
            tab.files().download_for_test(name, folder);
        }
        "until-transferred" => {
            let started = Instant::now();
            let tab = window.active_tab().expect("a tab is open");
            wait_for("the transfer to end", || !tab.files().is_transferring()).await;
            println!("transferred in {} ms", started.elapsed().as_millis());
        }
        "close-window" => window.close_without_asking(),
        "reconnect" => window.active_pane().expect("a terminal is open").reconnect(),
        "cpu" => {
            let time = rustix::time::clock_gettime(rustix::time::ClockId::ProcessCPUTime);
            println!("cpu {}", time.tv_sec * 1000 + time.tv_nsec / 1_000_000);
        }
        "mem" => {
            println!("mem {rest} {} terminals={}", memory(), LIVE_PANES.load(Ordering::Relaxed))
        }
        "shot" => screenshot(window.upcast_ref(), rest).await,
        "shot-popup" => screenshot(&window.popup_window().expect("a popup is open"), rest).await,
        "quit" => std::process::exit(0),
        _ => panic!("unknown script command {verb}"),
    }
}

async fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        if started.elapsed() > Duration::from_secs(20) {
            println!("gave up waiting for {what}");
            std::process::exit(1);
        }
        glib::timeout_future(Duration::from_millis(5)).await;
    }
}

fn report_first_frame(window: &Window) {
    let Some(start) = std::env::var("MXTERM_START_NS").ok().and_then(|v| v.parse::<u128>().ok())
    else {
        return;
    };
    window.connect_map(move |window| {
        let done = Cell::new(false);
        let clock = window.frame_clock().expect("a mapped window has a frame clock");
        clock.connect_after_paint(move |_| {
            if !done.replace(true) {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
                println!("first-frame-ms {}", (now - start) / 1_000_000);
            }
        });
    });
}

/// Memory of this process in kB, without its child processes.
fn memory() -> String {
    let smaps = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    let field = |name: &str| -> u64 {
        smaps
            .lines()
            .filter(|line| line.starts_with(name))
            .filter_map(|line| line.split_whitespace().nth(1)?.parse::<u64>().ok())
            .sum()
    };
    let private = field("Private_Clean:") + field("Private_Dirty:");
    format!("pss={} private={private} rss={}", field("Pss:"), field("Rss:"))
}

async fn screenshot(window: &gtk::Window, path: &str) {
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let draw = || {
        let snapshot = gtk::Snapshot::new();
        paintable.snapshot(&snapshot, window.width().into(), window.height().into());
        snapshot.to_node()
    };
    // There is nothing to draw while the window is being laid out.
    let mut node = None;
    wait_for("the window to be drawn", || {
        node = draw();
        node.is_some()
    })
    .await;
    let node = node.expect("just waited for it");
    let renderer = window.renderer().expect("window has a renderer");
    let texture = renderer.render_texture(node, None);
    texture.save_to_png(path).expect("screenshot is writable");
}
