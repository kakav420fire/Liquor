//! The preset the player chose. It is asked for on the first start and kept in `preset.json`, beside
//! launcher-config.json: without that file (or with one that does not read) the launcher asks again.
//! Its values are what the Settings page calls the default of each setting it covers.

use std::{collections::BTreeMap, path::Path};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::{
    config::{self, Config},
    settings::{self, Values},
};

const FILE: &str = "preset.json";
/// The preset, and the console the game runs as with it.
const PRESETS: [(&str, &str); 3] = [
    ("pc-series-x", "series-x"),
    ("pc-series-s", "series-s"),
    ("console", "series-x"),
];
/// What the 1:1 console preset adds to Series X. The detail distance eases down to 1.25 only while frames miss the cap.
const CONSOLE_DETAIL: [(&str, &str); 2] = [("lod_scale", "1.5"), ("lod_floor", "1.25")];

#[derive(Serialize, Deserialize)]
struct Saved {
    preset: String,
}

/// Every graphics option with the value `preset` gives it, `default` being the game's own.
fn values(preset: &str) -> Option<Values> {
    let (id, console) = PRESETS.iter().find(|(id, _)| *id == preset)?;
    let mut values = settings::console_preset(console);
    if *id == "console" {
        values.extend(CONSOLE_DETAIL.map(|(key, value)| (key.into(), value.into())));
    }
    Some(values)
}

pub fn all() -> BTreeMap<&'static str, Values> {
    PRESETS.iter().filter_map(|&(id, _)| Some((id, values(id)?))).collect()
}

/// The chosen preset; none if it was never chosen.
pub fn chosen(base: &Path) -> Option<String> {
    let text = settings::read_optional(&base.join(FILE)).ok()?;
    let saved: Saved = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    PRESETS.iter().any(|(id, _)| *id == saved.preset).then_some(saved.preset)
}

/// Sets the graphics options and the console to those of `preset`. The choice is written last, so that a start after
/// a failure asks again.
pub fn apply(base: &Path, mut config: Config, preset: &str) -> Result<Values> {
    let values = values(preset).context("Unknown preset")?;
    let (_, console) = PRESETS.iter().find(|(id, _)| *id == preset).context("Unknown preset")?;
    config.launch.console = (*console).into();
    config.validate()?;
    let dir = config::data_dir(&config.paths.data_dir)?;
    settings::keep_first(&dir)?;
    let applied = settings::apply_preset(&dir, &values)?;
    config.save(base)?;
    let mut saved = serde_json::to_vec_pretty(&Saved { preset: preset.into() })?;
    saved.push(b'\n');
    settings::atomic_write(&base.join(FILE), &saved)?;
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn profile(base: &Path) -> Config {
        let mut config = Config::initial(base);
        config.paths.data_dir = base.join("data");
        config
    }

    #[test]
    fn a_preset_sets_the_graphics_and_keeps_the_players_own_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let mut config = profile(base);
        config.theme.preset = "vice".into();
        let ini = settings::path(&config.paths.data_dir);
        fs::create_dir_all(ini.parent().unwrap()).unwrap();
        let before = "; mine\r\n[picture]\r\nhdr = on\r\nframe_rate = 60\r\ndraw_scale = 70%\r\nunknown_key = 3\r\n\r\n[untested]\r\nbvh_quality = ultra\r\n";
        fs::write(&ini, before).unwrap();
        assert_eq!(chosen(base), None);

        let applied = apply(base, config.clone(), "console").unwrap();
        assert_eq!(chosen(base).as_deref(), Some("console"));
        assert_eq!(applied["lod_scale"], "1.5");
        assert_eq!(applied["lod_floor"], "1.25");
        assert_eq!((applied["hdr"].as_str(), applied["frame_rate"].as_str()), ("on", "60"));
        assert!(!applied.contains_key("draw_scale") && !applied.contains_key("bvh_quality"));
        let text = fs::read_to_string(&ini).unwrap();
        assert!(text.contains("; mine") && text.contains("unknown_key = 3"));

        // Another preset leaves nothing of the one before, and the first file is still there.
        let applied = apply(base, config, "pc-series-s").unwrap();
        assert_eq!(chosen(base).as_deref(), Some("pc-series-s"));
        assert!(!applied.contains_key("lod_scale") && !applied.contains_key("lod_floor"));
        assert_eq!(applied["upscaler_mode"], "balanced");
        let saved = Config::load(base).unwrap();
        assert_eq!((saved.launch.console.as_str(), saved.theme.preset.as_str()), ("series-s", "vice"));
        assert_eq!(fs::read_to_string(ini.with_file_name("settings-before-presets.ini")).unwrap(), before);
    }

    /// What is applied reads back as the page's defaults, so that nothing is marked as changed right after.
    #[test]
    fn applied_values_are_the_defaults_of_the_preset() {
        for (id, defaults) in all() {
            let tmp = tempfile::tempdir().unwrap();
            let applied = apply(tmp.path(), profile(tmp.path()), id).unwrap();
            for (key, value) in &defaults {
                let now = applied.get(key).map_or(settings::DEFAULT, String::as_str);
                assert_eq!(now, value, "{id}: {key}");
            }
            assert!(applied.keys().all(|key| defaults.contains_key(key)), "{id}");
        }
        assert_eq!(all().len(), PRESETS.len());
    }

    #[test]
    fn an_unreadable_or_unknown_choice_asks_again() {
        let tmp = tempfile::tempdir().unwrap();
        for text in ["", "{", r#"{"preset":"ps9"}"#] {
            fs::write(tmp.path().join(FILE), text).unwrap();
            assert_eq!(chosen(tmp.path()), None);
        }
        assert!(apply(tmp.path(), profile(tmp.path()), "ps9").is_err());
        assert!(!tmp.path().join("launcher-config.json").exists());
    }
}
