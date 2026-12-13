use super::{
    Cue, ExportError, ExportOptions, ExportWarning, Theme, color_contrast_ratios, speaker_key,
    timeline,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::collections::HashSet;

pub(crate) const STYLE: &str = include_str!("../../../../templates/animated/style.css");
const INDEX: &str = include_str!("../../../../templates/animated/index.html");
const SCRIPT: &str = include_str!("../../../../templates/animated/script.js");

#[derive(Serialize)]
struct PlayerData<'a> {
    cues: &'a [Cue],
    colors: Option<&'a BTreeMap<String, String>>,
    wpm: u32,
    base_pause: f32,
    rules: &'a timeline::TimelineRules,
}

pub(crate) fn normalized_colors(
    options: &ExportOptions,
) -> (Option<BTreeMap<String, String>>, Vec<ExportWarning>) {
    let Some(colors) = options.character_colors.as_ref() else {
        return (None, Vec::new());
    };
    let mut candidates = BTreeMap::<String, Vec<(String, String)>>::new();
    for (name, color) in colors {
        candidates
            .entry(speaker_key(name))
            .or_default()
            .push((name.clone(), color.clone()));
    }
    let mut normalized = BTreeMap::new();
    let mut warnings = Vec::new();
    for (key, mut entries) in candidates {
        entries.sort_by(|left, right| {
            let left_exact = left.0.trim().to_uppercase() == key;
            let right_exact = right.0.trim().to_uppercase() == key;
            right_exact
                .cmp(&left_exact)
                .then_with(|| left.0.cmp(&right.0))
        });
        let Some((selected_name, selected_color)) = entries.first().cloned() else {
            continue;
        };
        for (ignored_name, ignored_color) in entries.iter().skip(1) {
            if ignored_color != &selected_color {
                warnings.push(ExportWarning::ConflictingCharacterColor {
                    character: key.clone(),
                    selected_name: selected_name.clone(),
                    selected_color: selected_color.clone(),
                    ignored_name: ignored_name.clone(),
                    ignored_color: ignored_color.clone(),
                });
            }
        }
        if let Some((light_ratio, dark_ratio)) = color_contrast_ratios(&selected_color)
            && (light_ratio < 4.5 || dark_ratio < 4.5)
        {
            warnings.push(ExportWarning::ColorContrast {
                character: key.clone(),
                color: selected_color.clone(),
                light_ratio,
                dark_ratio,
            });
        }
        normalized.insert(key, selected_color);
    }
    (Some(normalized), warnings)
}

pub(crate) fn cue_color_warnings(cues: &[Cue]) -> Vec<ExportWarning> {
    let mut seen = HashSet::new();
    let mut warnings = Vec::new();
    for (index, cue) in cues.iter().enumerate() {
        let Some(color) = cue.color_override.as_ref() else {
            continue;
        };
        let label = cue
            .speaker
            .as_deref()
            .map(speaker_key)
            .unwrap_or_else(|| format!("Cue {}", index + 1));
        if !seen.insert((label.clone(), color.clone())) {
            continue;
        }
        if let Some((light_ratio, dark_ratio)) = color_contrast_ratios(color)
            && (light_ratio < 4.5 || dark_ratio < 4.5)
        {
            warnings.push(ExportWarning::ColorContrast {
                character: label,
                color: color.clone(),
                light_ratio,
                dark_ratio,
            });
        }
    }
    warnings
}

fn replace_once(template: &str, placeholder: &str, value: &str) -> Result<String, ExportError> {
    if template.matches(placeholder).count() != 1 {
        return Err(ExportError::Template(placeholder.to_owned()));
    }
    Ok(template.replacen(placeholder, value, 1))
}

pub(crate) fn index_html(theme: Theme, title: &str, language: &str) -> Result<String, ExportError> {
    let theme = match theme {
        Theme::Auto => "auto",
        Theme::Light => "light",
        Theme::Dark => "dark",
    };
    let html = replace_once(INDEX, "__THEME__", theme)?;
    let html = replace_once(&html, "__LANG__", &escape_html(language))?;
    // Substitute the title last so placeholder-like title text is never scanned again.
    replace_once(&html, "__TITLE__", &escape_html(title))
}

fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

pub(crate) fn script(
    cues: &[Cue],
    options: &ExportOptions,
    rules: &timeline::TimelineRules,
    colors: Option<&BTreeMap<String, String>>,
) -> Result<String, ExportError> {
    let data = PlayerData {
        cues,
        colors,
        wpm: options.default_wpm,
        base_pause: options.base_pause,
        rules,
    };
    let json = serde_json::to_string(&data)?;
    let json = escape_json_for_script(&json);
    replace_once(SCRIPT, "__DATA__", &json)
}

fn escape_json_for_script(json: &str) -> String {
    json.replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animated_js::{CueKind, Theme};
    use std::collections::{HashMap, HashSet};

    fn render_script(cues: &[Cue], options: &ExportOptions) -> Result<String, ExportError> {
        let rules = timeline::TimelineRules::default();
        let (colors, _) = normalized_colors(options);
        script(cues, options, &rules, colors.as_ref())
    }

    fn cue(text: &str) -> Cue {
        Cue {
            kind: CueKind::Dialogue,
            text: text.into(),
            speaker: Some("__CUES__".into()),
            words: 4,
            hold_override: None,
            color_override: None,
            parentheticals: Vec::new(),
            speaker_key: Some("__CUES__".into()),
            continued: false,
        }
    }

    #[test]
    fn script_data_is_json_escaped_and_placeholders_are_safe() -> Result<(), ExportError> {
        let options = ExportOptions {
            character_colors: Some(HashMap::from([("__CUES__".into(), "#005A9C".into())])),
            ..ExportOptions::default()
        };
        let rendered = render_script(&[cue("__DATA__ </script>&\u{2028}\u{2029}")], &options)?;
        assert!(rendered.contains("__DATA__"));
        assert!(rendered.contains("__CUES__"));
        assert!(rendered.contains("\\u003c/script\\u003e\\u0026"));
        assert!(rendered.contains("\\u2028\\u2029"));
        assert_eq!(SCRIPT.matches("__DATA__").count(), 1);
        assert_eq!(
            escape_json_for_script("a\u{2028}b\u{2029}c"),
            "a\\u2028b\\u2029c"
        );
        Ok(())
    }

    #[test]
    fn every_template_placeholder_is_checked_and_text_uses_dom_apis() -> Result<(), regex::Error> {
        assert_eq!(SCRIPT.matches("__DATA__").count(), 1);
        assert_eq!(INDEX.matches("__THEME__").count(), 1);
        assert_eq!(INDEX.matches("__LANG__").count(), 1);
        assert_eq!(INDEX.matches("__TITLE__").count(), 1);
        assert!(!STYLE.contains("__"));
        assert!(SCRIPT.contains("textContent"));
        assert!(STYLE.contains("@supports not (color: light-dark("));
        assert!(STYLE.contains("background: Canvas;"));
        assert!(!STYLE.contains("transition-simple"));
        for forbidden in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "document.write",
            "srcdoc",
        ] {
            assert!(
                !SCRIPT.contains(forbidden),
                "forbidden DOM sink: {forbidden}"
            );
        }
        let dynamic_code = regex::Regex::new(r"\beval\s*\(")?;
        let function_constructor = regex::Regex::new(r"\bnew\s+Function\b")?;
        let inline_handler = regex::Regex::new(r#"setAttribute\s*\(\s*["']on[^"']*["']"#)?;
        assert!(!dynamic_code.is_match(SCRIPT));
        assert!(!function_constructor.is_match(SCRIPT));
        assert!(!inline_handler.is_match(SCRIPT));
        for index in 0..8 {
            assert!(STYLE.contains(&format!("--speaker-{index}: light-dark(")));
        }
        assert!(SCRIPT.contains("var(--speaker-"));
        let id_lookup = regex::Regex::new(r#"getElementById\(\s*["']([^"']+)["']\s*\)"#)?;
        let html_id = regex::Regex::new(r#"id="([^"]+)""#)?;
        let lookups = id_lookup
            .captures_iter(SCRIPT)
            .filter_map(|capture| capture.get(1).map(|value| value.as_str().to_owned()))
            .collect::<HashSet<_>>();
        let html_ids = html_id
            .captures_iter(INDEX)
            .filter_map(|capture| capture.get(1).map(|value| value.as_str().to_owned()))
            .collect::<HashSet<_>>();
        assert!(
            lookups.len() >= 16,
            "expected explicit checks for every player id"
        );
        for id in &lookups {
            assert!(
                html_ids.contains(id),
                "script references missing player element {id}"
            );
        }
        for id in &html_ids {
            assert!(
                lookups.contains(id),
                "HTML player element {id} is never read by the script"
            );
        }

        let css_classes = regex::Regex::new(r"\.([A-Za-z_][A-Za-z0-9_-]*)")?
            .captures_iter(STYLE)
            .filter_map(|capture| capture.get(1).map(|value| value.as_str().to_owned()))
            .collect::<HashSet<_>>();
        let mut referenced_classes = HashSet::new();
        let quoted_class = regex::Regex::new(r#"["']([A-Za-z_][A-Za-z0-9_-]*)["']"#)?;
        for pattern in [
            r#"className\s*=\s*["']([^"']+)["']"#,
            r#"classList\.(?:add|remove|toggle)\(([^)]*)\)"#,
            r#"addText\([^,]+,\s*["']([^"']+)["']"#,
        ] {
            let regex = regex::Regex::new(pattern)?;
            for capture in regex.captures_iter(SCRIPT) {
                if let Some(value) = capture.get(1) {
                    for class in quoted_class.captures_iter(value.as_str()) {
                        if let Some(class) = class.get(1) {
                            referenced_classes.insert(class.as_str().to_owned());
                        }
                    }
                    if !value.as_str().contains('"') && !value.as_str().contains('\'') {
                        referenced_classes
                            .extend(value.as_str().split_whitespace().map(str::to_owned));
                    }
                }
            }
        }
        let line_classes = regex::Regex::new(r"const lineClass = ([\s\S]*?);\s*const line")?;
        let line_class_values = regex::Regex::new(r#"[?:]\s*["']([A-Za-z_][A-Za-z0-9_-]*)["']"#)?;
        if let Some(block) = line_classes
            .captures(SCRIPT)
            .and_then(|capture| capture.get(1))
        {
            referenced_classes.extend(
                line_class_values
                    .captures_iter(block.as_str())
                    .filter_map(|capture| capture.get(1).map(|value| value.as_str().to_owned())),
            );
        }
        let html_classes = regex::Regex::new(r#"class="([^"]+)""#)?;
        for capture in html_classes.captures_iter(INDEX) {
            if let Some(classes) = capture.get(1) {
                referenced_classes.extend(classes.as_str().split_whitespace().map(str::to_owned));
            }
        }
        assert!(
            referenced_classes.len() >= 15,
            "expected a non-empty class audit"
        );
        for class in referenced_classes {
            assert!(
                css_classes.contains(&class),
                "missing CSS selector for class {class}"
            );
        }
        Ok(())
    }

    #[test]
    fn document_title_and_language_are_escaped_and_title_is_substituted_last()
    -> Result<(), ExportError> {
        let html = index_html(
            Theme::Auto,
            "<script>& \"quote\" __THEME__ __LANG__ __TITLE__",
            "zh-Hant-TW",
        )?;
        assert!(html.contains("&lt;script&gt;&amp; &quot;quote&quot;"));
        assert!(html.contains("<html lang=\"zh-Hant-TW\" data-theme=\"auto\">"));
        assert!(html.contains(
            "<title>&lt;script&gt;&amp; &quot;quote&quot; __THEME__ __LANG__ __TITLE__</title>"
        ));
        Ok(())
    }

    #[test]
    fn exact_character_colors_win_conflicts_and_auto_theme_emits_contrast_warnings() {
        let options = ExportOptions {
            theme: Theme::Auto,
            character_colors: Some(HashMap::from([
                ("MARA (V.O.)".into(), "#005A9C".into()),
                ("MARA".into(), "#FFEE00".into()),
            ])),
            ..ExportOptions::default()
        };
        let (colors, warnings) = normalized_colors(&options);
        assert_eq!(
            colors
                .as_ref()
                .and_then(|map| map.get("MARA"))
                .map(String::as_str),
            Some("#FFEE00")
        );
        assert!(
            warnings
                .iter()
                .any(|warning| matches!(warning, ExportWarning::ConflictingCharacterColor { .. }))
        );
        assert!(warnings.iter().any(|warning| matches!(warning, ExportWarning::ColorContrast { character, color, .. } if character == "MARA" && color == "#FFEE00")));
        let alt = ExportOptions {
            theme: Theme::Auto,
            character_colors: Some(HashMap::from([("MARA".into(), "#005A9C".into())])),
            ..ExportOptions::default()
        };
        let (alt_colors, warnings) = normalized_colors(&alt);
        assert_eq!(
            alt_colors
                .as_ref()
                .and_then(|map| map.get("MARA"))
                .map(String::as_str),
            Some("#005A9C")
        );
        assert!(warnings.iter().any(|warning| matches!(warning, ExportWarning::ColorContrast { dark_ratio, .. } if *dark_ratio < 4.5)));
        assert!(SCRIPT.contains("getComputedStyle(stage).backgroundColor"));
    }
}
