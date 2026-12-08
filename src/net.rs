//! Keeping a local page offline: what it may load and where it may go.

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
pub fn navigation(uri: &str, clicked: bool, online: bool) -> Where {
    let starts = |schemes: &[&str]| schemes.iter().any(|s| uri.starts_with(s));
    let local = starts(&["file:", "about:", "data:", "blob:"]);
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
        assert_eq!(navigation("file:///a.html", false, false), Where::Here);
        assert_eq!(
            navigation("https://x.org/?d=secret", false, false),
            Where::Nowhere
        );
        assert_eq!(navigation("https://x.org/", true, false), Where::Outside);
        assert_eq!(navigation("mailto:a@b.c", false, false), Where::Nowhere);
        assert_eq!(navigation("https://x.org/", false, true), Where::Here);
        assert_eq!(
            navigation("javascript:alert(1)", true, true),
            Where::Nowhere
        );
        assert_eq!(navigation("smb://server/x", true, false), Where::Nowhere);
    }
}
