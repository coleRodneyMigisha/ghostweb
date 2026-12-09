//! Keeping a local page offline: what it may load and where it may go.

/// `http://127.0.0.1:PORT` (or `localhost`) if `uri` is a page served by this
/// computer. Anything else, including look-alike host names, is `None`.
pub fn loopback_origin(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("http://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let (host, port) = authority.rsplit_once(':')?;
    let known = host == "127.0.0.1" || host == "localhost";
    let digits = !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit());
    (known && digits && port.parse::<u16>().ok()? > 0).then(|| format!("http://{authority}"))
}

/// The offline rules, plus one origin on this computer when the window was
/// opened on it.
pub fn rules(own: Option<&str>) -> String {
    let Some(origin) = own else {
        return OFFLINE_RULES.to_string();
    };
    let filter = origin.replace('.', r"\\.");
    let allow = format!(
        r#",
  {{"trigger": {{"url-filter": "^{filter}/"}}, "action": {{"type": "ignore-previous-rules"}}}}
]"#
    );
    let open = OFFLINE_RULES.trim_end().trim_end_matches(']').trim_end();
    format!("{open}{allow}")
}

/// WebKit content-blocker rules: block everything, then allow what is local.
pub const OFFLINE_RULES: &str = r#"[
  {"trigger": {"url-filter": ".*"}, "action": {"type": "block"}},
  {"trigger": {"url-filter": "^file:"}, "action": {"type": "ignore-previous-rules"}},
  {"trigger": {"url-filter": "^data:"}, "action": {"type": "ignore-previous-rules"}},
  {"trigger": {"url-filter": "^blob:"}, "action": {"type": "ignore-previous-rules"}},
  {"trigger": {"url-filter": "^about:"}, "action": {"type": "ignore-previous-rules"}}
]"#;

#[derive(Debug, PartialEq, Eq)]
pub enum Where {
    /// Load it in the window.
    Here,
    /// Give it to the default browser or mail program.
    Outside,
    Nowhere,
}

/// What to do with a navigation. `clicked` means the owner clicked a link: a
/// script must not be able to send anything out by sending us somewhere.
/// `own` is the origin of a window opened on this computer's own server.
pub fn navigation(uri: &str, clicked: bool, online: bool, own: Option<&str>) -> Where {
    let starts = |schemes: &[&str]| schemes.iter().any(|s| uri.starts_with(s));
    // A served page may move within its own server, but never reach into files.
    let served = own.is_some() && loopback_origin(uri).as_deref() == own;
    let local =
        served || starts(&["about:", "data:", "blob:"]) || (own.is_none() && starts(&["file:"]));
    // With the network on, a page may also move itself around the web.
    let own_move = online && !clicked && starts(&["http:", "https:"]);
    if local || own_move {
        Where::Here
    } else if clicked && starts(&["http:", "https:", "mailto:"]) {
        Where::Outside
    } else {
        Where::Nowhere
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_click_leaves_the_machine() {
        assert_eq!(
            navigation("file:///a.html", false, false, None),
            Where::Here
        );
        assert_eq!(
            navigation("https://x.org/?d=secret", false, false, None),
            Where::Nowhere
        );
        assert_eq!(
            navigation("https://x.org/", true, false, None),
            Where::Outside
        );
        assert_eq!(
            navigation("mailto:a@b.c", false, false, None),
            Where::Nowhere
        );
        assert_eq!(navigation("https://x.org/", false, true, None), Where::Here);
        assert_eq!(
            navigation("javascript:alert(1)", true, true, None),
            Where::Nowhere
        );
        assert_eq!(
            navigation("smb://server/x", true, false, None),
            Where::Nowhere
        );
    }

    #[test]
    fn only_this_computer_counts_as_served() {
        assert_eq!(
            loopback_origin("http://127.0.0.1:8760/#key=a").as_deref(),
            Some("http://127.0.0.1:8760")
        );
        assert!(loopback_origin("http://localhost:80/x").is_some());
        for bad in [
            "https://127.0.0.1:8760/",
            "http://127.0.0.1/",
            "http://127.0.0.1.evil.org:80/",
            "http://evil.org:80/",
            "http://127.0.0.1:80@evil.org/",
            "http://user@127.0.0.1:80/",
            "http://127.0.0.1:0/",
            "http://127.0.0.1:+80/",
            "page.html",
        ] {
            assert_eq!(loopback_origin(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_served_page_stays_on_its_own_port() {
        let own = Some("http://127.0.0.1:8760");
        let go = |uri| navigation(uri, false, false, own);
        assert_eq!(go("http://127.0.0.1:8760/#/lesson/x"), Where::Here);
        assert_eq!(go("http://127.0.0.1:9000/"), Where::Nowhere);
        assert_eq!(go("file:///etc/passwd"), Where::Nowhere);
        assert_eq!(
            navigation("http://127.0.0.1:8760/", false, false, None),
            Where::Nowhere
        );
    }

    #[test]
    fn rules_add_only_the_one_origin() {
        assert_eq!(rules(None), OFFLINE_RULES);
        let all = rules(Some("http://127.0.0.1:8760"));
        assert!(all.contains(r#""^http://127\\.0\\.0\\.1:8760/""#), "{all}");
        assert!(all.trim_end().ends_with(']'));
    }
}
