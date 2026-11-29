use regex::Regex;
use std::sync::OnceLock;

use crate::target_profile::TargetProfile;

fn format_version_first_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"\s*"format_version"\s*:\s*"[^"]*"\s*,\s*"#).unwrap())
}

fn format_version_last_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#",\s*"format_version"\s*:\s*"[^"]*""#).unwrap())
}

fn block_grass_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#""(minecraft:)?block/grass""#).unwrap())
}

fn item_grass_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#""(minecraft:)?item/grass""#).unwrap())
}

fn block_short_grass_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#""(minecraft:)?block/short_grass""#).unwrap())
}

fn item_short_grass_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#""(minecraft:)?item/short_grass""#).unwrap())
}

pub fn try_get_renamed_path(path: &str, profile: &TargetProfile) -> Option<String> {
    for dir in [
        "/models/block/",
        "/models/item/",
        "/textures/block/",
        "/textures/item/",
    ] {
        let Some(idx) = path.find(dir) else {
            continue;
        };
        let rest = &path[idx + dir.len()..];
        if profile.rename_grass_to_short_grass
            && (rest == "grass.json" || rest == "grass.png" || rest == "grass.png.mcmeta")
        {
            return Some(format!("{}{}short_{}", &path[..idx], dir, rest));
        }
        if !profile.rename_grass_to_short_grass
            && (rest == "short_grass.json"
                || rest == "short_grass.png"
                || rest == "short_grass.png.mcmeta")
        {
            return Some(format!("{}{}{}", &path[..idx], dir, &rest[6..]));
        }
        return None;
    }
    None
}

pub fn migrate_json(path: &str, bytes: &[u8], profile: &TargetProfile) -> Option<Vec<u8>> {
    let applies = path.contains("/models/") || path.contains("/blockstates/");
    if !applies || !path.ends_with(".json") {
        return None;
    }
    let text = String::from_utf8_lossy(bytes).into_owned();
    let mut result = text.clone();
    let mut changed = false;

    let stripped = format_version_first_re().replace_all(&result, "").into_owned();
    if stripped != result {
        result = stripped;
        changed = true;
    }
    let stripped = format_version_last_re().replace_all(&result, "").into_owned();
    if stripped != result {
        result = stripped;
        changed = true;
    }

    if profile.rename_grass_to_short_grass {
        let g = block_grass_re()
            .replace_all(&result, r#""minecraft:block/short_grass""#)
            .into_owned();
        if g != result {
            result = g;
            changed = true;
        }
        let gi = item_grass_re()
            .replace_all(&result, r#""minecraft:item/short_grass""#)
            .into_owned();
        if gi != result {
            result = gi;
            changed = true;
        }
    } else {
        let g = block_short_grass_re()
            .replace_all(&result, r#""minecraft:block/grass""#)
            .into_owned();
        if g != result {
            result = g;
            changed = true;
        }
        let gi = item_short_grass_re()
            .replace_all(&result, r#""minecraft:item/grass""#)
            .into_owned();
        if gi != result {
            result = gi;
            changed = true;
        }
    }

    if changed {
        Some(result.into_bytes())
    } else {
        None
    }
}
