//! The editor's font: which installed family the `font_family` setting means, with ligatures
//! off. gpui matches only real family names, so the default `monospace` (a fontconfig alias)
//! would fall back to its UI fonts, which are proportional: the editor's grid then folds narrow
//! glyphs (`ll`, `::`) into one cell and moves them as highlights split the runs. `monospace`, or
//! a family that isn't installed, becomes fontconfig's `monospace` match (Linux) or the first
//! installed of a list of known monospace families.

use std::sync::Arc;

use gpui::{Font, FontFeatures, Pixels, SharedString, TextSystem, px};

/// The setting's generic name for "the system's monospace font".
const GENERIC: &str = "monospace";

/// Known monospace families, most wanted first, for when fontconfig has no answer.
#[cfg(target_os = "macos")]
const MONO_FAMILIES: &[&str] = &["Menlo", "SF Mono", "Monaco", "Courier New"];
#[cfg(not(target_os = "macos"))]
const MONO_FAMILIES: &[&str] = &[
    "Noto Sans Mono",
    "DejaVu Sans Mono",
    "Adwaita Mono",
    "Liberation Mono",
    "Ubuntu Mono",
    "Cascadia Mono",
    "Source Code Pro",
    "Hack",
    "Courier New",
];

/// The family `requested` resolves to among `installed`, `preferred` (fontconfig's monospace
/// match) tried before the known list. `replaced` when `requested` named a family that isn't
/// installed. Names match ignoring ASCII case (as fontconfig does) and come back in the installed
/// spelling. When nothing fits, `requested` itself (gpui's own fallback then applies).
pub fn pick(requested: &str, installed: &[String], preferred: Option<&str>) -> Pick {
    let find = |name: &str| installed.iter().find(|f| f.eq_ignore_ascii_case(name.trim()));
    let generic = requested.trim().is_empty() || requested.trim().eq_ignore_ascii_case(GENERIC);
    if !generic && let Some(family) = find(requested) {
        return Pick {
            family: family.clone(),
            replaced: false,
        };
    }
    let found = preferred
        .into_iter()
        .chain(MONO_FAMILIES.iter().copied())
        .find_map(find);
    Pick {
        family: found.map_or_else(|| requested.to_string(), String::clone),
        replaced: !generic,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Pick {
    pub family: String,
    /// The requested family isn't installed.
    pub replaced: bool,
}

/// The editor font for `family`: ligatures off, since the grid places one glyph per cell and a
/// ligature is one glyph for several characters.
pub fn editor_font(family: &str) -> Font {
    let mut font = gpui::font(SharedString::from(family.to_string()));
    font.features = no_ligatures();
    font
}

fn no_ligatures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("calt".into(), 0), ("liga".into(), 0)]))
}

/// Whether `font` has one advance for every character: a few narrow and wide ones compared.
pub fn fixed_width(system: &TextSystem, font: &Font) -> bool {
    let id = system.resolve_font(font);
    let size = px(16.);
    let advances: Vec<Pixels> = ['i', 'l', 'm', 'W', '.', ':']
        .into_iter()
        .filter_map(|c| system.advance(id, size, c).ok().map(|s| s.width))
        .collect();
    same_widths(&advances)
}

/// Whether `advances` are all within 2% of the widest.
fn same_widths(advances: &[Pixels]) -> bool {
    let widest = advances.iter().copied().fold(px(0.), Pixels::max);
    advances.iter().all(|&a| widest - a <= widest * 0.02)
}

/// The warning for `requested` resolving to `pick` (fixed-width or not), if one is due.
pub fn warning(requested: &str, pick: &Pick, fixed: bool) -> Option<String> {
    let mut text = String::new();
    if pick.replaced {
        text = format!("Editor font \"{requested}\" isn't installed; using \"{}\"", pick.family);
    }
    if !fixed {
        if !text.is_empty() {
            text.push_str(". ");
        }
        text.push_str(&format!(
            "Editor font \"{}\" isn't fixed-width, so text won't line up: set font_family to a monospace font",
            pick.family
        ));
    }
    (!text.is_empty()).then_some(text)
}

/// fontconfig's family for `monospace`, if `fc-match` runs and names one.
///
/// Blocking: call at start-up, before the window opens.
#[cfg(target_os = "linux")]
pub fn system_monospace() -> Option<String> {
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", GENERIC])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let family = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !family.is_empty()).then_some(family)
}

/// No fontconfig: the known list alone.
#[cfg(not(target_os = "linux"))]
pub fn system_monospace() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// The most wanted entry of the known list, whatever the platform's list is.
    fn known() -> &'static str {
        MONO_FAMILIES[0]
    }

    #[test]
    fn monospace_resolves_to_fontconfigs_choice_then_a_known_family() {
        let installed = names(&["Adwaita Sans", known(), "Fira Code"]);
        let pick_of = |requested, preferred| pick(requested, &installed, preferred).family;
        assert_eq!(pick_of("monospace", Some("Fira Code")), "Fira Code");
        // fontconfig naming something gpui can't see falls to the list.
        assert_eq!(pick_of("monospace", Some("Gone Mono")), known());
        assert_eq!(pick_of("Monospace", None), known());
        assert_eq!(pick_of("", None), known());
        assert!(!pick("monospace", &installed, None).replaced);
    }

    #[test]
    fn an_installed_family_is_kept_and_a_missing_one_replaced() {
        let installed = names(&["Adwaita Sans", known()]);
        let kept = pick("Adwaita Sans", &installed, None);
        assert_eq!(
            kept,
            Pick {
                family: "Adwaita Sans".into(),
                replaced: false
            }
        );
        // Case doesn't matter; the installed spelling comes back.
        let any_case = pick(&known().to_lowercase(), &installed, None);
        assert_eq!(
            any_case,
            Pick {
                family: known().into(),
                replaced: false
            }
        );
        let missing = pick("Nope Mono", &installed, None);
        assert_eq!(
            missing,
            Pick {
                family: known().into(),
                replaced: true
            }
        );
        // Nothing monospace installed: the request goes to gpui as it is.
        let none = pick("monospace", &names(&["Adwaita Sans"]), None);
        assert_eq!(
            none,
            Pick {
                family: "monospace".into(),
                replaced: false
            }
        );
    }

    #[test]
    fn the_editor_font_turns_ligatures_off() {
        let font = editor_font("Fira Code");
        assert_eq!(font.family.as_ref(), "Fira Code");
        let features = font.features.tag_value_list();
        assert!(features.contains(&("calt".into(), 0)) && features.contains(&("liga".into(), 0)));
    }

    #[test]
    fn widths_and_warnings() {
        assert!(same_widths(&[px(9.6), px(9.6), px(9.59)]));
        assert!(!same_widths(&[px(4.), px(12.)]));
        let ok = Pick {
            family: "DejaVu Sans Mono".into(),
            replaced: false,
        };
        assert_eq!(warning("monospace", &ok, true), None);
        let replaced = Pick { replaced: true, ..ok };
        assert!(
            warning("Nope", &replaced, true)
                .unwrap()
                .contains("\"Nope\" isn't installed")
        );
        let prop = Pick {
            family: "Adwaita Sans".into(),
            replaced: false,
        };
        assert!(
            warning("Adwaita Sans", &prop, false)
                .unwrap()
                .contains("isn't fixed-width")
        );
    }
}
