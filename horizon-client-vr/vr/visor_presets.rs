/* SPDX-License-Identifier: MPL-2.0 */
/* Ported from Visor by VisorModStudio, under the Mozilla Public License 2.0. */
//! Visor's custom presets (`VRSettingsPresetCustom`, `PresetsCatalogListener`,
//! `VRPresetSettingsTypeImpl`, `ComponentIds.generateId`): YAML files in
//! `config/visor/custom_presets`, each a name, a description, the version that made it and the
//! settings it saved: `general` (Horizon's VR settings lines) and/or `overlays` (Visor's overlay
//! files). Visor's `action_bindings` has no counterpart: Horizon maps controllers itself.
use horizon_hooks::settings::Store;
use std::path::PathBuf;

/// A custom preset as listed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Custom {
    pub id: String,
    pub name: String,
    pub description: String,
    pub general: bool,
    pub overlays: bool,
}

/// `VRSettingsPresetCustom.createNew`'s `origin_version`.
const VERSION: &str = concat!("horizon-", env!("CARGO_PKG_VERSION"));

fn dir() -> PathBuf {
    horizon_client::logging::player_dir().join("config").join("visor").join("custom_presets")
}

/// A YAML scalar in single quotes ('' inside).
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// The presets in the folder, by id (Visor's registry is a `TreeMap`).
pub(crate) fn list() -> Vec<Custom> {
    let Ok(entries) = std::fs::read_dir(dir()) else {
        return Vec::new();
    };
    let mut out: Vec<Custom> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "yml") {
                return None;
            }
            let id = path.file_stem()?.to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).ok()?;
            Some(parse(id, &text))
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn parse(id: String, text: &str) -> Custom {
    let keys = horizon_vr::overlay_options::yaml_keys(text);
    let get = |k: &str| keys.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    Custom {
        name: get("name").unwrap_or_else(|| id.clone()),
        description: get("description").unwrap_or_default(),
        general: keys.iter().any(|(k, _)| k.starts_with("general.")),
        overlays: keys.iter().any(|(k, _)| k.starts_with("overlays.")),
        id,
    }
}

/// `Normalizer.normalize(text, NFD)` without its combining marks.
pub(crate) fn strip_accents(text: &str) -> String {
    icu_normalizer::DecomposingNormalizerBorrowed::new_nfd()
        .normalize(text)
        .chars()
        .filter(|c| !matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}'))
        .collect()
}

/// `ComponentIds.slugify`: lower case, each run of other characters one `_`, none at the ends.
fn slugify(text: &str) -> String {
    let mut out = String::new();
    for c in strip_accents(text).to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

/// `ComponentIds.generateId(name, fallback, used)`: the name's slug if it can start an id, else
/// `<fallback>_<slug>` (`id` with none), at most 58 characters, then `_2`, `_3`.. until unused.
pub(crate) fn generate_id(name: &str, fallback: Option<&str>, used: impl Fn(&str) -> bool) -> String {
    let slug = slugify(name);
    let mut chars = slug.chars();
    let starts_id = chars.next().is_some_and(|c| c.is_ascii_lowercase()) && chars.next().is_some();
    generate_prefixed_id(name, if starts_id { &slug } else { fallback.unwrap_or("id") }, used)
}

/// `ComponentIds.generateId` with its `idPrefix` given.
pub(crate) fn generate_prefixed_id(name: &str, prefix: &str, used: impl Fn(&str) -> bool) -> String {
    let slug = slugify(name);
    let mut base = if slug.is_empty() {
        prefix.to_string()
    } else if slug == prefix || slug.starts_with(&format!("{prefix}_")) {
        slug.clone()
    } else {
        format!("{prefix}_{slug}")
    };
    if base.len() > 58 {
        base = base[..58].trim_matches('_').to_string();
    }
    let mut id = base.clone();
    let mut i = 2;
    while used(&id) {
        id = format!("{base}_{i}");
        i += 1;
    }
    id
}

/// The create button's state (`updateConfirmState`): a name of 3 or more characters and at
/// least one kind of settings.
pub(crate) fn can_create(name: &str, general: bool, overlays: bool) -> bool {
    name.chars().count() >= 3 && (general || overlays)
}

/// `VRSettingsPresetCustom.createNew`: writes `<id>.yml` with the chosen settings; its id.
pub(crate) fn create(name: &str, description: &str, general: bool, overlays: bool) -> std::io::Result<String> {
    let taken: Vec<String> = list().into_iter().map(|p| p.id).collect();
    let id = generate_id(name, None, |id| taken.iter().any(|t| t == id) || id == "defaults" || id == "defaults_hand_hud");
    let mut text = format!(
        "name: {}\ndescription: {}\norigin_version: {VERSION}\n",
        quote(name),
        quote(description)
    );
    if general {
        text += "general:\n";
        super::vr_settings::STORE.save(&mut |key, value| text += &format!("  {key}: {}\n", quote(value)));
    }
    if overlays {
        text += &horizon_vr::overlay_options::preset_section();
    }
    std::fs::create_dir_all(dir())?;
    std::fs::write(dir().join(format!("{id}.yml")), text)?;
    Ok(id)
}

/// `VRSettingsPresetConfigBased.apply`: each saved kind's loader.
pub(crate) fn apply(id: &str) {
    let Ok(text) = std::fs::read_to_string(dir().join(format!("{id}.yml"))) else {
        log::warn!("Horizon VR: preset {id} is gone");
        return;
    };
    for (key, value) in horizon_vr::overlay_options::yaml_keys(&text) {
        if let Some(key) = key.strip_prefix("general.")
            && super::vr_settings::STORE.owns(key)
        {
            super::vr_settings::STORE.load(key, &value);
        }
    }
    horizon_vr::apply_preset_overlays(&text);
}

/// `deleteCustomPreset`.
pub(crate) fn remove(id: &str) {
    if let Err(e) = std::fs::remove_file(dir().join(format!("{id}.yml"))) {
        log::warn!("Horizon VR: could not remove preset {id}: {e}");
    }
}

/// `openPresetsFolder`.
pub(crate) fn open_folder() {
    let dir = dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Err(e) = horizon_client::desktop::open_path(&dir) {
        log::warn!("Horizon VR: could not open {}: {e}", dir.display());
    }
}

#[cfg(test)]
fn generate_id_test(name: &str, used: impl Fn(&str) -> bool) -> String {
    generate_id(name, None, used)
}

#[cfg(test)]
#[test]
fn vr_visor_preset_ids_like_component_ids() {
    assert_eq!(generate_id("9", Some("button"), |_| false), "button_9");
    assert_eq!(generate_id_test("My Preset!", |_| false), "my_preset");
    assert_eq!(generate_id_test("Été à côté", |_| false), "ete_a_cote");
    assert_eq!(generate_prefixed_id("Jump!", "custom", |id| id == "custom_jump"), "custom_jump_2");
    assert_eq!(generate_id_test("9 lives", |_| false), "id_9_lives");
    assert_eq!(generate_id_test("x", |_| false), "id_x");
    assert_eq!(generate_id_test("", |_| false), "id");
    assert_eq!(generate_id_test("Hand", |id| id == "hand" || id == "hand_2"), "hand_3");
    assert_eq!(generate_id_test(&"a".repeat(80), |_| false).len(), 58);
    assert!(!can_create("ab", true, false) && !can_create("abc", false, false) && can_create("abc", false, true));
    let p = parse("p".into(), "name: 'It''s mine'\ndescription: 'd'\ngeneral:\n  vr.seated: 'true'\n");
    assert_eq!((p.name.as_str(), p.general, p.overlays), ("It's mine", true, false));
}
