//! Zero-code Visual Pack lookup, asset URL resolution, localization, and DOM theming.
//!
//! Strictly local-only: only accepts server-relative `/packs/...` asset URLs and never
//! injects external URLs, remote fonts, or external stylesheets.

use platform_core::VisualPackSummary;
use std::collections::BTreeMap;
use wasm_bindgen::JsCast;

const FONT_STYLE_ID: &str = "pack-font-face";
const THEME_LINK_ID: &str = "pack-theme-css";

const THEME_VARS: &[&str] = &[
    "--bg-color",
    "--bg-deep",
    "--bg-mid",
    "--surface-color",
    "--bg-panel",
    "--bg-panel-solid",
    "--accent-color",
    "--cyan",
    "--accent-secondary",
    "--magenta",
    "--accent-gold",
    "--gold",
    "--text-color",
    "--text-main",
    "--muted-color",
    "--text-soft",
    "--text-dim",
    "--felt-color",
    "--spotlight-tint",
    "--card-radius",
    "--font-family",
    "--font-display",
    "--backdrop-image",
];

fn safe_pack_url(url: &str) -> Option<&str> {
    let trimmed = url.trim();
    if trimmed.starts_with("/packs/")
        && !trimmed.contains("..")
        && !trimmed.contains('\'')
        && !trimmed.contains('"')
        && !trimmed.contains('(')
        && !trimmed.contains(')')
        && !trimmed.contains('\n')
        && !trimmed.contains('\r')
    {
        Some(trimmed)
    } else {
        None
    }
}

fn sanitize_css_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains(';')
        || trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains("url(")
        || trimmed.contains("://")
        || trimmed.contains('\n')
        || trimmed.contains('\r')
    {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Resolves the active Visual Pack for `game_id` from room assignments and installed packs.
pub fn find_active_pack<'a>(
    game_id: &str,
    active_packs: &BTreeMap<String, String>,
    visual_packs: &'a [VisualPackSummary],
) -> Option<&'a VisualPackSummary> {
    let pack_id = active_packs.get(game_id)?;
    visual_packs.iter().find(|p| p.id == *pack_id)
}

/// Returns all installed packs compatible with `game_id` (`None` or `"*"` targets any game).
pub fn compatible_packs<'a>(
    game_id: &str,
    visual_packs: &'a [VisualPackSummary],
) -> Vec<&'a VisualPackSummary> {
    visual_packs
        .iter()
        .filter(|p| match p.game_id.as_deref() {
            None | Some("*") => true,
            Some(target) => target == game_id,
        })
        .collect()
}

/// Appends a monotonic revision query string (`?v=<rev>`) to local pack asset URLs
/// so browser caches bust immediately after an in-place Visual Pack reload.
pub fn versioned_pack_url(url: &str, revision: u64) -> String {
    if revision == 0 {
        return url.to_owned();
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}v={revision}")
}

/// Returns the local `/packs/<id>/cards/...` URL for `card_key` if overridden by `pack`.
pub fn card_asset_url(pack: Option<&VisualPackSummary>, card_key: &str) -> Option<String> {
    let pack = pack?;
    let url = pack.cards.get(card_key)?;
    safe_pack_url(url).map(|u| versioned_pack_url(u, pack.revision))
}

/// Returns the local `/packs/<id>/sfx/...` URL for `cue_key` if overridden by `pack`.
pub fn sfx_asset_url(pack: Option<&VisualPackSummary>, cue_key: &str) -> Option<String> {
    let pack = pack?;
    let url = pack.sfx.get(cue_key)?;
    safe_pack_url(url).map(|u| versioned_pack_url(u, pack.revision))
}

/// Returns the pack's custom game title if provided in `strings.json`, else `fallback`.
pub fn localized_title(pack: Option<&VisualPackSummary>, fallback: &str) -> String {
    pack.and_then(|p| p.strings.as_ref())
        .and_then(|s| s.game_title.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

/// Returns whether the active pack explicitly overrides `strings.game_title`.
pub fn has_custom_title(pack: Option<&VisualPackSummary>) -> bool {
    pack.and_then(|p| p.strings.as_ref())
        .and_then(|s| s.game_title.as_deref())
        .map(str::trim)
        .is_some_and(|s| !s.is_empty())
}

/// Returns a pack-localized card label for `card_key`, else `fallback`.
pub fn localized_label(pack: Option<&VisualPackSummary>, card_key: &str, fallback: &str) -> String {
    pack.and_then(|p| p.strings.as_ref())
        .and_then(|s| s.card_labels.get(card_key))
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

fn set_or_clear_prop(style: &web_sys::CssStyleDeclaration, name: &str, value: Option<String>) {
    match value {
        Some(v) => {
            let _ = style.set_property(name, &v);
        }
        None => {
            let _ = style.remove_property(name);
        }
    }
}

/// Applies the active Visual Pack's `theme.json`, `font.woff2`, `theme.css`, and backdrop
/// onto `document.documentElement` and `<head>`. Cleanly resets when `pack` is `None`.
pub fn apply_pack_theme(pack: Option<&VisualPackSummary>) {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    let Some(root_el) = document.document_element() else {
        return;
    };
    let Ok(root_html) = root_el.clone().dyn_into::<web_sys::HtmlElement>() else {
        return;
    };
    let style = root_html.style();

    let Some(pack) = pack else {
        for var in THEME_VARS {
            let _ = style.remove_property(var);
        }
        let _ = root_el.remove_attribute("data-active-pack");
        let _ = root_el.remove_attribute("data-has-backdrop");
        remove_head_el(&document, FONT_STYLE_ID);
        remove_head_el(&document, THEME_LINK_ID);
        return;
    };

    let _ = root_el.set_attribute("data-active-pack", &pack.id);

    // Clear previous values first so partial packs don't leak prior pack variables.
    for var in THEME_VARS {
        let _ = style.remove_property(var);
    }

    let font_url = pack
        .font_url
        .as_deref()
        .and_then(safe_pack_url)
        .map(|u| versioned_pack_url(u, pack.revision));
    if let Some(theme) = &pack.theme {
        let bg_primary = theme.bg_primary.as_deref().and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--bg-color", bg_primary.clone());
        set_or_clear_prop(&style, "--bg-deep", bg_primary);

        let bg_secondary = theme.bg_secondary.as_deref().and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--bg-mid", bg_secondary);

        let surface = theme.surface.as_deref().and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--surface-color", surface.clone());
        set_or_clear_prop(&style, "--bg-panel", surface.clone());
        set_or_clear_prop(&style, "--bg-panel-solid", surface);

        let accent = theme.accent_primary.as_deref().and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--accent-color", accent.clone());
        set_or_clear_prop(&style, "--cyan", accent);

        let accent2 = theme
            .accent_secondary
            .as_deref()
            .and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--accent-secondary", accent2.clone());
        set_or_clear_prop(&style, "--magenta", accent2);

        let gold = theme.accent_gold.as_deref().and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--accent-gold", gold.clone());
        set_or_clear_prop(&style, "--gold", gold);

        let text = theme.text_primary.as_deref().and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--text-color", text.clone());
        set_or_clear_prop(&style, "--text-main", text);

        let muted = theme.text_muted.as_deref().and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--muted-color", muted.clone());
        set_or_clear_prop(&style, "--text-soft", muted.clone());
        set_or_clear_prop(&style, "--text-dim", muted);

        let felt = theme.table_felt.as_deref().and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--felt-color", felt);

        let spot = theme.spotlight_tint.as_deref().and_then(sanitize_css_value);
        set_or_clear_prop(&style, "--spotlight-tint", spot);

        let radius = theme.card_radius_px.map(|px| format!("{px}px"));
        set_or_clear_prop(&style, "--card-radius", radius);

        let family = theme.font_family.as_deref().and_then(sanitize_css_value);
        let combined_font = match (font_url.is_some(), family) {
            (true, Some(f)) => Some(format!("'OfflinePackFont', {f}")),
            (true, None) => Some("'OfflinePackFont', system-ui, sans-serif".to_owned()),
            (false, Some(f)) => Some(f),
            (false, None) => None,
        };
        set_or_clear_prop(&style, "--font-family", combined_font.clone());
        set_or_clear_prop(&style, "--font-display", combined_font);
    } else if font_url.is_some() {
        let f = "'OfflinePackFont', system-ui, sans-serif".to_owned();
        set_or_clear_prop(&style, "--font-family", Some(f.clone()));
        set_or_clear_prop(&style, "--font-display", Some(f));
    }

    if let Some(bg_url) = pack
        .backdrop_url
        .as_deref()
        .and_then(safe_pack_url)
        .map(|u| versioned_pack_url(u, pack.revision))
    {
        let _ = style.set_property("--backdrop-image", &format!("url(\"{bg_url}\")"));
        let _ = root_el.set_attribute("data-has-backdrop", "true");
    } else {
        let _ = root_el.remove_attribute("data-has-backdrop");
    }

    if let Some(f_url) = font_url {
        let css = format!(
            "@font-face {{ font-family: 'OfflinePackFont'; src: url('{f_url}') format('woff2'); font-display: swap; }}"
        );
        upsert_font_style(&document, &css);
    } else {
        remove_head_el(&document, FONT_STYLE_ID);
    }

    if let Some(css_url) = pack
        .css_url
        .as_deref()
        .and_then(safe_pack_url)
        .map(|u| versioned_pack_url(u, pack.revision))
    {
        upsert_theme_link(&document, &css_url);
    } else {
        remove_head_el(&document, THEME_LINK_ID);
    }
}

fn remove_head_el(document: &web_sys::Document, id: &str) {
    if let Some(el) = document.get_element_by_id(id) {
        el.remove();
    }
}

fn upsert_font_style(document: &web_sys::Document, css: &str) {
    if let Some(existing) = document.get_element_by_id(FONT_STYLE_ID) {
        existing.set_text_content(Some(css));
        return;
    }
    let Some(head) = document.head() else {
        return;
    };
    let Ok(el) = document.create_element("style") else {
        return;
    };
    let Ok(style_el) = el.dyn_into::<web_sys::HtmlStyleElement>() else {
        return;
    };
    style_el.set_id(FONT_STYLE_ID);
    style_el.set_text_content(Some(css));
    let _ = head.append_child(&style_el);
}

fn upsert_theme_link(document: &web_sys::Document, href: &str) {
    if let Some(existing) = document
        .get_element_by_id(THEME_LINK_ID)
        .and_then(|el| el.dyn_into::<web_sys::HtmlLinkElement>().ok())
    {
        if existing.get_attribute("href").as_deref() != Some(href) {
            existing.set_href(href);
        }
        return;
    }
    let Some(head) = document.head() else {
        return;
    };
    let Ok(el) = document.create_element("link") else {
        return;
    };
    let Ok(link_el) = el.dyn_into::<web_sys::HtmlLinkElement>() else {
        return;
    };
    link_el.set_id(THEME_LINK_ID);
    link_el.set_rel("stylesheet");
    link_el.set_href(href);
    let _ = head.append_child(&link_el);
}
