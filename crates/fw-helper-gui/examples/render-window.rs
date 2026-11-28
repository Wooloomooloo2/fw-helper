//! Render every page of the real main window to PNGs, and report which ones scroll.
//!
//!   cargo run -p fw-helper-gui --example render-window -- OUT_DIR [width] [height] [dark]
//!
//! Builds the window exactly as `fw-helper` does (live daemon data, if one is running)
//! under its own application id, so a running GUI is not disturbed. For each page it
//! writes `<page>.png` - what is visible in a window of the given size - and prints
//! how far each scroller's content overflows its viewport. "No page should scroll" is
//! the check this exists for: every overflow line should read 0.
//!
//! Opens a real window on the desktop for a few seconds. It has no dialogs and nothing
//! clickable is driven, so a stray click cannot do harm, but say so before running it
//! while someone is at the machine.

use adw::prelude::*;
use std::time::Duration;

#[path = "../src/battery.rs"]
#[allow(dead_code)]
mod battery;
#[path = "../src/chart.rs"]
#[allow(dead_code)]
mod chart;
#[path = "../src/compare.rs"]
#[allow(dead_code)]
mod compare;
#[path = "../src/curve.rs"]
#[allow(dead_code)]
mod curve;
#[path = "../src/monitor.rs"]
#[allow(dead_code)]
mod monitor;
#[path = "../src/shortcut.rs"]
#[allow(dead_code)]
mod shortcut;
#[path = "../src/ui.rs"]
#[allow(dead_code)]
mod ui;
#[path = "../src/units.rs"]
#[allow(dead_code)]
mod units;
#[path = "../src/worker.rs"]
#[allow(dead_code)]
mod worker;

fn find<T: IsA<gtk::Widget>>(root: &gtk::Widget, out: &mut Vec<T>) {
    if let Some(t) = root.downcast_ref::<T>() {
        out.push(t.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        find(&c, out);
        child = c.next_sibling();
    }
}

fn save(win: &gtk::Window, widget: &gtk::Widget, out: &str, dark: bool) {
    let (w, h) = (widget.width(), widget.height());
    let paintable = gtk::WidgetPaintable::new(Some(widget));
    let snap = gtk::Snapshot::new();
    let bg = if dark { "#242424" } else { "#fafafa" };
    snap.append_color(
        &gtk::gdk::RGBA::parse(bg).unwrap(),
        &gtk::graphene::Rect::new(0.0, 0.0, w as f32, h as f32),
    );
    paintable.snapshot(&snap, f64::from(w), f64::from(h));
    let node = snap.to_node().expect("something to render");
    let renderer = win.native().and_then(|n| n.renderer()).expect("renderer");
    renderer
        .render_texture(node, None)
        .save_to_png(out)
        .expect("write png");
}

fn main() {
    std::env::set_var("FW_HELPER_NO_OPEN", "1");
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).cloned().unwrap_or_else(|| ".".into());
    let width: i32 = args.get(2).and_then(|w| w.parse().ok()).unwrap_or(960);
    let height: i32 = args.get(3).and_then(|w| w.parse().ok()).unwrap_or(700);
    let dark = args.get(4).map(String::as_str) == Some("dark");

    let app = adw::Application::builder()
        .application_id("org.fwhelper.RenderWindow")
        .build();
    app.connect_startup(|_| ui::load_css());
    app.connect_activate(move |app| {
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_enable_animations(false);
        }
        adw::StyleManager::default().set_color_scheme(if dark {
            adw::ColorScheme::ForceDark
        } else {
            adw::ColorScheme::ForceLight
        });
        ui::build(app);
        let win = app.windows().into_iter().next().expect("a window");
        win.set_default_size(width, height);

        let mut stacks: Vec<adw::ViewStack> = Vec::new();
        find(win.upcast_ref(), &mut stacks);
        let stack = stacks.into_iter().next().expect("a view stack");
        let names: Vec<String> = {
            let pages = stack.pages();
            (0..pages.n_items())
                .filter_map(|i| pages.item(i).and_downcast::<adw::ViewStackPage>())
                .filter_map(|p| p.name().map(|n| n.to_string()))
                .collect()
        };

        // Let the daemon's first snapshots arrive before the first page is painted.
        let (dir, app) = (dir.clone(), app.clone());
        let step = std::rc::Rc::new(std::cell::Cell::new(0usize));
        gtk::glib::timeout_add_local(Duration::from_millis(2500), move || {
            let i = step.get();
            if i > 0 {
                let name = &names[i - 1];
                let out = format!("{dir}/{name}.png");
                save(&win, win.upcast_ref(), &out, dark);
                let page = stack.child_by_name(name).expect("page");
                let mut scrollers: Vec<gtk::ScrolledWindow> = Vec::new();
                find(&page, &mut scrollers);
                for (n, s) in scrollers.iter().filter(|s| s.is_mapped()).enumerate() {
                    let adj = s.vadjustment();
                    let overflow = (adj.upper() - adj.page_size()).max(0.0);
                    println!(
                        "{name}: scroller {}x{} overflows by {overflow:.0}px",
                        s.width(),
                        s.height()
                    );
                    // The whole of an overflowing scroller's content, for reviewing
                    // what sits below the fold.
                    if overflow > 0.0 {
                        if let Some(content) = s.child().and_then(|v| v.first_child()) {
                            save(&win, &content, &format!("{dir}/{name}-full{n}.png"), dark);
                        }
                    }
                }
                println!("{name}: wrote {out} ({}x{})", win.width(), win.height());
            }
            if i == names.len() {
                app.quit();
                return gtk::glib::ControlFlow::Break;
            }
            stack.set_visible_child_name(&names[i]);
            // A window the compositor considers covered gets no frames, so nothing is
            // laid out and the page renders blank. Ask for it to be raised each time.
            win.present();
            step.set(i + 1);
            gtk::glib::ControlFlow::Continue
        });
    });
    app.run_with_args(&["render-window"]);
}
