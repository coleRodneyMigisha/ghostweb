//! One window per page: a notice line, the page and a status line.

use crate::net::{self, Where};
use crate::theme::Theme;
use gtk4::prelude::*;
use gtk4::{gdk, gio, glib, pango};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use webkit6::prelude::*;

/// An address no proxy listens on, so a request that slips past the content
/// rules still goes nowhere.
const NO_PROXY: &str = "http://127.0.0.1:9";

pub fn style(theme: &Theme) {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let css = format!(
        r#"
window.ghostweb {{ background: {bg}; }}
.statusline, .notice {{ font-family: "JetBrains Mono", monospace; font-size: 11pt; background: {bg}; }}
.statusline {{ padding: 3px 12px; border-top: 1px solid {rule}; color: {muted}; }}
.statusline .on {{ color: {warn}; font-weight: bold; }}
.notice {{ padding: 4px 12px; border-bottom: 1px solid {warn}; color: {warn}; }}
.statusline .zoom {{ color: {accent}; font-weight: bold; }}
"#,
        bg = theme.background,
        muted = theme.muted,
        accent = theme.accent,
        rule = theme.rule,
        warn = theme.warning,
    );
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(&css);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

struct Window {
    window: gtk4::ApplicationWindow,
    view: webkit6::WebView,
    session: webkit6::NetworkSession,
    content: webkit6::UserContentManager,
    rules: Option<webkit6::UserContentFilter>,
    notice: gtk4::Label,
    network: gtk4::Label,
    zoom: gtk4::Label,
    online: Cell<bool>,
    reload_due: Cell<bool>,
    /// Set when the window shows a page served by this computer.
    own: Option<String>,
}

/// Compile the offline rules (plus a served origin, if any), then open windows.
pub fn with_rules(
    own: Option<&str>,
    then: impl FnOnce(Option<webkit6::UserContentFilter>) + 'static,
) {
    let dir = glib::user_cache_dir().join("ghostweb");
    let store = webkit6::UserContentFilterStore::new(&dir.to_string_lossy());
    let rules = glib::Bytes::from_owned(net::rules(own).into_bytes());
    let id = own.map_or("offline".to_string(), |o| {
        format!("served-{}", o.rsplit(':').next().unwrap_or_default())
    });
    store.save(&id, &rules, gio::Cancellable::NONE, move |result| {
        if let Err(e) = &result {
            eprintln!("ghostweb: offline rules: {e}");
        }
        then(result.ok());
    });
}

/// What a window shows.
pub enum Page {
    File(PathBuf),
    /// A page served by this computer: its address and origin.
    Served(String, String),
}

pub fn open(app: &gtk4::Application, page: &Page, rules: Option<webkit6::UserContentFilter>) {
    // The address of a served page may carry a key, so only the origin is shown.
    let (uri, label, own) = match page {
        Page::File(path) => (
            gio::File::for_path(path).uri().to_string(),
            path.to_string_lossy().into_owned(),
            None,
        ),
        Page::Served(uri, origin) => (uri.clone(), origin.clone(), Some(origin.clone())),
    };
    // Nothing a page stores outlives the window.
    let session = webkit6::NetworkSession::new_ephemeral();
    let content = webkit6::UserContentManager::new();
    let settings = webkit6::Settings::new();
    settings.set_enable_dns_prefetching(false);
    settings.set_enable_webrtc(false);
    settings.set_allow_file_access_from_file_urls(false);
    settings.set_allow_universal_access_from_file_urls(false);
    settings.set_hardware_acceleration_policy(webkit6::HardwareAccelerationPolicy::Never);
    settings.set_enable_page_cache(false);
    let view = webkit6::WebView::builder()
        .network_session(&session)
        .user_content_manager(&content)
        .settings(&settings)
        .hexpand(true)
        .vexpand(true)
        .build();
    if let Some(context) = view.context() {
        context.set_cache_model(webkit6::CacheModel::DocumentViewer);
    }

    let window = gtk4::ApplicationWindow::new(app);
    window.add_css_class("ghostweb");
    window.set_default_size(1100, 800);
    let name = match page {
        Page::File(path) => path.file_name().map(|n| n.to_string_lossy().into_owned()),
        Page::Served(..) => None,
    };
    window.set_title(Some(name.as_deref().unwrap_or("ghostweb")));
    if own.is_some() {
        let titled = window.clone();
        view.connect_title_notify(move |view| titled.set_title(view.title().as_deref()));
    }

    let line = |class: &str| {
        let label = gtk4::Label::new(None);
        label.add_css_class(class);
        label.set_xalign(0.0);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label
    };
    let notice = line("notice");
    notice.set_visible(false);
    let status = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
    status.add_css_class("statusline");
    let shown = gtk4::Label::new(Some(&label));
    shown.set_xalign(0.0);
    shown.set_hexpand(true);
    shown.set_ellipsize(pango::EllipsizeMode::Start);
    let network = gtk4::Label::new(None);
    let zoom = gtk4::Label::new(None);
    zoom.add_css_class("zoom");
    status.append(&shown);
    status.append(&network);
    status.append(&zoom);

    let column = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    column.append(&notice);
    column.append(&view);
    column.append(&status);
    window.set_child(Some(&column));

    let this = Rc::new(Window {
        window,
        view,
        session,
        content,
        rules,
        notice,
        network,
        zoom,
        online: Cell::new(false),
        reload_due: Cell::new(false),
        own,
    });
    this.set_online(false);
    this.show_zoom();
    this.connect();
    let monitor = match page {
        Page::File(path) => this.watch(path),
        Page::Served(..) => None,
    };
    this.view.load_uri(&uri);
    this.window.present();
    this.view.grab_focus();
    // The window owns its state until it closes.
    let keep = std::cell::RefCell::new(Some((this.clone(), monitor)));
    this.window.connect_close_request(move |_| {
        keep.borrow_mut().take();
        glib::Propagation::Proceed
    });
}

impl Window {
    fn set_online(&self, online: bool) {
        self.online.set(online);
        self.content.remove_all_filters();
        if online {
            self.session
                .set_proxy_settings(webkit6::NetworkProxyMode::Default, None);
            self.network.add_css_class("on");
            self.network.set_text("network on");
        } else {
            // Only a served window may go direct, and only to its own port.
            let direct: Vec<&str> = self
                .own
                .iter()
                .filter_map(|o| o.strip_prefix("http://"))
                .collect();
            let proxy = webkit6::NetworkProxySettings::new(Some(NO_PROXY), &direct);
            self.session
                .set_proxy_settings(webkit6::NetworkProxyMode::Custom, Some(&proxy));
            match &self.rules {
                Some(rules) => self.content.add_filter(rules),
                // Without the rules only the dead proxy stands; say so.
                None => self.message("offline rules unavailable; relying on a blocked proxy"),
            }
            self.network.remove_css_class("on");
            self.network.set_text("network off");
        }
    }

    fn message(&self, text: &str) {
        self.notice.set_text(text);
        self.notice.set_visible(true);
        let notice = self.notice.clone();
        glib::timeout_add_local_once(Duration::from_secs(6), move || notice.set_visible(false));
    }

    fn show_zoom(&self) {
        self.zoom
            .set_text(&format!("{:.0}%", self.view.zoom_level() * 100.0));
    }

    fn set_zoom(&self, level: f64) {
        self.view.set_zoom_level(level.clamp(0.3, 4.0));
        self.show_zoom();
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.view.connect_decide_policy(move |_, decision, kind| {
            let Some(this) = weak.upgrade() else {
                return false;
            };
            use webkit6::PolicyDecisionType as Kind;
            let Some(navigation) = decision.downcast_ref::<webkit6::NavigationPolicyDecision>()
            else {
                return false;
            };
            let Some(action) = navigation.navigation_action() else {
                return false;
            };
            let uri = action.request().and_then(|r| r.uri()).unwrap_or_default();
            let clicked = action.navigation_type() == webkit6::NavigationType::LinkClicked
                && action.is_user_gesture();
            let target = net::navigation(&uri, clicked, this.online.get(), this.own.as_deref());
            // A link asking for a new window stays in this one.
            match (target, kind) {
                (Where::Here, Kind::NewWindowAction) => {
                    if clicked {
                        this.view.load_uri(&uri);
                    }
                    decision.ignore();
                }
                (Where::Here, _) => return false,
                (Where::Outside, _) => {
                    let none = gio::AppLaunchContext::NONE;
                    let _ = gio::AppInfo::launch_default_for_uri(&uri, none);
                    decision.ignore();
                }
                (Where::Nowhere, _) => {
                    this.message("blocked: the page tried to leave this computer");
                    decision.ignore();
                }
            }
            true
        });
        // Camera, location, notifications and the like: always no.
        self.view.connect_permission_request(|_, request| {
            request.deny();
            true
        });

        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| match weak.upgrade() {
            Some(this) if this.key(key, mods) => glib::Propagation::Stop,
            _ => glib::Propagation::Proceed,
        });
        self.window.add_controller(keys);
    }

    /// True when the key was used here; everything else goes to the page.
    fn key(&self, key: gdk::Key, mods: gdk::ModifierType) -> bool {
        use gdk::Key as K;
        let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
        let alt = mods.contains(gdk::ModifierType::ALT_MASK);
        match key.to_lower() {
            K::q | K::w if ctrl => self.window.close(),
            K::r if ctrl => self.view.reload(),
            K::F5 => self.view.reload(),
            K::n if ctrl && shift => {
                self.set_online(!self.online.get());
                self.view.reload();
            }
            K::plus | K::equal | K::KP_Add if ctrl => self.set_zoom(self.view.zoom_level() * 1.15),
            K::minus | K::KP_Subtract if ctrl => self.set_zoom(self.view.zoom_level() / 1.15),
            K::_0 | K::KP_0 if ctrl => self.set_zoom(1.0),
            K::Left if alt => self.view.go_back(),
            K::Right if alt => self.view.go_forward(),
            _ => return false,
        }
        true
    }

    /// Reload when the file is saved by another program.
    fn watch(self: &Rc<Self>, path: &Path) -> Option<gio::FileMonitor> {
        let monitor = gio::File::for_path(path)
            .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
            .ok()?;
        let weak = Rc::downgrade(self);
        monitor.connect_changed(move |_, _, _, event| {
            use gio::FileMonitorEvent as E;
            let saved = matches!(
                event,
                E::ChangesDoneHint | E::Created | E::MovedIn | E::Renamed
            );
            let Some(this) = weak.upgrade() else { return };
            if !saved || this.reload_due.replace(true) {
                return;
            }
            let weak = Rc::downgrade(&this);
            glib::timeout_add_local_once(Duration::from_millis(300), move || {
                if let Some(this) = weak.upgrade() {
                    this.reload_due.set(false);
                    this.view.reload();
                }
            });
        });
        Some(monitor)
    }
}

/// Absolute, with relative names taken from the folder of the launch.
pub fn resolve(file: PathBuf, cwd: Option<&Path>) -> PathBuf {
    let full = cwd.map_or_else(|| file.clone(), |d| d.join(&file));
    std::fs::canonicalize(&full).unwrap_or(full)
}
