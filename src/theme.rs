//! The few colours of the window around the page, from the owner's Ghostty
//! theme when there is one, and Synthwave otherwise (as in ghostmd).

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub background: String,
    pub muted: String,
    pub accent: String,
    pub rule: String,
    pub warning: String,
}

impl Default for Theme {
    fn default() -> Self {
        let s = String::from;
        Theme {
            background: s("#000000"),
            muted: s("#7f7094"),
            accent: s("#19cde6"),
            rule: s("#2186ec"),
            warning: s("#fdf834"),
        }
    }
}

fn pairs(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim().trim_matches('"')))
}

/// Only `#rrggbb` is accepted, because the value goes into a style sheet.
fn colour(value: &str) -> Option<String> {
    let hex = value.trim().strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{hex}"))
}

pub fn from_text(text: &str) -> Theme {
    let mut t = Theme::default();
    for (key, value) in pairs(text) {
        let (slot, value) = match key {
            "background" => (&mut t.background, value),
            "cursor-color" => (&mut t.accent, value),
            "palette" => match value.split_once('=') {
                Some(("8", c)) => (&mut t.muted, c),
                Some(("4", c)) => (&mut t.rule, c),
                Some(("3", c)) => (&mut t.warning, c),
                _ => continue,
            },
            _ => continue,
        };
        if let Some(c) = colour(value) {
            *slot = c;
        }
    }
    t
}

fn read_small(path: &Path) -> Option<String> {
    let small = std::fs::metadata(path).ok()?.len() <= 256 * 1024;
    small.then(|| std::fs::read_to_string(path).ok()).flatten()
}

pub fn load() -> Theme {
    let set = |k| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let Some(config) = set("XDG_CONFIG_HOME").or_else(|| set("HOME").map(|h| h.join(".config")))
    else {
        return Theme::default();
    };
    let dir = config.join("ghostty");
    let main = ["config.ghostty", "config"]
        .iter()
        .find_map(|n| read_small(&dir.join(n)))
        .unwrap_or_default();
    let name = pairs(&main).filter(|(k, _)| *k == "theme").last();
    let name = name.map(|(_, v)| {
        let dark = v.split(',').find_map(|p| p.trim().strip_prefix("dark:"));
        dark.unwrap_or(v).trim()
    });
    name.filter(|n| !n.is_empty() && !n.contains('/') && !n.starts_with('.'))
        .and_then(|n| {
            read_small(&dir.join("themes").join(n))
                .or_else(|| read_small(&Path::new("/usr/share/ghostty/themes").join(n)))
        })
        .map_or_else(Theme::default, |t| from_text(&t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_colours_and_ignores_anything_else() {
        let t = from_text("background = #112233\npalette = 8=#445566\npalette = 4=red; } * {\n");
        assert_eq!(
            (t.background.as_str(), t.muted.as_str()),
            ("#112233", "#445566")
        );
        assert_eq!(t.rule, Theme::default().rule);
    }
}
