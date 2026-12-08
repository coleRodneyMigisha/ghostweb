//! ghostweb: a small window for local HTML files, offline unless asked.

mod net;
mod theme;
mod window;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const HELP: &str = "ghostweb FILE.html...
  --version, --help
";

fn main() -> glib::ExitCode {
    // As in ghostmd and ghostpdf: the software renderer uses far less memory.
    if std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: nothing else is running yet.
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }
    let args: Vec<_> = std::env::args_os().collect();
    if args.iter().any(|a| a == "--version") {
        println!("ghostweb {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if args.len() < 2 || args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return glib::ExitCode::SUCCESS;
    }
    let app = gtk4::Application::builder()
        .application_id("dev.ghostweb.app")
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    app.connect_startup(|_| window::style(&theme::load()));
    // Compiled once; later launches reuse it.
    let rules: Rc<RefCell<Option<Option<webkit6::UserContentFilter>>>> = Rc::default();
    app.connect_command_line(move |app, line| {
        let cwd = line.cwd();
        let files: Vec<PathBuf> = line
            .arguments()
            .into_iter()
            .skip(1)
            .filter(|a| !a.to_string_lossy().starts_with("--"))
            .map(|a| window::resolve(a.into(), cwd.as_deref()))
            .collect();
        let ready = rules.borrow().clone();
        match ready {
            Some(filter) => {
                for file in files {
                    window::open(app, &file, filter.clone());
                }
            }
            None => {
                let (app, rules, hold) = (app.clone(), rules.clone(), app.hold());
                window::with_rules(move |filter| {
                    *rules.borrow_mut() = Some(filter.clone());
                    for file in &files {
                        window::open(&app, file, filter.clone());
                    }
                    drop(hold);
                });
            }
        }
        glib::ExitCode::SUCCESS
    });
    app.run_with_args_os(&args)
}
