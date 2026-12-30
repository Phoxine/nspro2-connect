//! Synchronous operations for the GUI's settings worker.
use super::i18n::{Language, LanguagePreference, LanguagePreference::*};
use nspro2_core::controller::{Config, KEYS, Layout, Mapping, SOURCES, XBOX};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const MAIN: &str = "settings.toml";
const BACKUP: &str = "settings.bak";
#[cfg(not(feature = "offline-bundle"))]
const SDK_PATH: &str = "sdk-path.txt";
const LIMIT: u64 = 64 * 1024;
const LANGUAGES: [(&str, LanguagePreference); 6] = [
    ("system", System),
    ("en", Manual(Language::English)),
    ("zh-Hant", Manual(Language::Traditional)),
    ("zh-Hans", Manual(Language::Simplified)),
    ("ja", Manual(Language::Japanese)),
    ("ko", Manual(Language::Korean)),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Settings {
    pub close_to_tray: bool,
    pub language: LanguagePreference,
    pub config: Config,
    pub rumble_enabled: bool,
    #[cfg(not(feature = "offline-bundle"))]
    pub sdk_path: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: System,
            close_to_tray: false,
            config: Config::default(),
            rumble_enabled: true,
            #[cfg(not(feature = "offline-bundle"))]
            sdk_path: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Invalid,
    Version,
    Io,
    Backup,
}

impl From<io::Error> for Failure {
    fn from(_: io::Error) -> Self {
        Self::Io
    }
}

fn decode(bytes: &[u8]) -> Result<Settings, Failure> {
    use Failure::Invalid;
    let doc = std::str::from_utf8(bytes)
        .map_err(|_| Invalid)?
        .parse::<toml_edit::DocumentMut>()
        .map_err(|_| Invalid)?;
    if doc
        .get("version")
        .and_then(|v| v.as_integer())
        .ok_or(Invalid)?
        != 1
    {
        return Err(Failure::Version);
    }
    let rumble = doc.get("rumble_enabled");
    let tray = doc.get("close_to_tray");
    if doc.len() != 4 + usize::from(rumble.is_some()) + usize::from(tray.is_some()) {
        return Err(Invalid);
    }
    let close_to_tray = match tray {
        Some(value) => value.as_bool().ok_or(Invalid)?,
        None => false, // Older version 1 files exit on close.
    };
    let rumble_enabled = match rumble {
        Some(value) => value.as_bool().ok_or(Invalid)?,
        None => true, // Version 1 files written before the rumble switch.
    };
    let tag = doc
        .get("language")
        .and_then(|v| v.as_str())
        .ok_or(Invalid)?;
    let language = LANGUAGES
        .into_iter()
        .find(|&(s, _)| s == tag)
        .ok_or(Invalid)?
        .1;
    let mut config = Config::default();
    config.layout = match doc.get("layout").and_then(|v| v.as_str()) {
        Some("position") => Layout::Position,
        Some("name") => Layout::Name,
        _ => return Err(Invalid),
    };
    let mappings = doc
        .get("mappings")
        .and_then(|v| v.as_table_like())
        .ok_or(Invalid)?;
    for (name, target) in mappings.iter() {
        let i = SOURCES.iter().position(|&s| s == name).ok_or(Invalid)?;
        let target = target.as_str().ok_or(Invalid)?;
        let mapping = match target.split_once(':') {
            None if target == "off" => Mapping::Off,
            Some(("xbox", key)) => {
                Mapping::Xbox(XBOX.into_iter().find(|&s| s == key).ok_or(Invalid)?)
            }
            Some(("key", key)) => {
                Mapping::Key(KEYS.into_iter().find(|&s| s == key).ok_or(Invalid)?)
            }
            Some(("tap", key)) => {
                Mapping::Tap(KEYS.into_iter().find(|&s| s == key).ok_or(Invalid)?)
            }
            _ => return Err(Invalid),
        };
        config.assign(i, Some(mapping)).map_err(|_| Invalid)?;
    }
    Ok(Settings {
        close_to_tray,
        language,
        config,
        rumble_enabled,
        #[cfg(not(feature = "offline-bundle"))]
        sdk_path: String::new(),
    })
}

fn encode(settings: &Settings) -> Result<String, Failure> {
    // Only closed vocabularies enter these literal TOML strings.
    let language = LANGUAGES
        .into_iter()
        .find(|&(_, l)| l == settings.language)
        .ok_or(Failure::Invalid)?
        .0;
    let layout = match settings.config.layout {
        Layout::Name => "name",
        Layout::Position => "position",
    };
    let mut text = format!(
        "version = 1\nlanguage = '{language}'\nlayout = '{layout}'\nrumble_enabled = {}\nclose_to_tray = {}\n\n[mappings]\n",
        settings.rumble_enabled, settings.close_to_tray
    );
    for (i, name) in SOURCES.iter().enumerate() {
        let Some(mapping) = settings.config.custom(i) else {
            continue;
        };
        let target = match mapping {
            Mapping::Off => "off".to_owned(),
            Mapping::Xbox(key) => format!("xbox:{key}"),
            Mapping::Key(key) => format!("key:{key}"),
            Mapping::Tap(key) => format!("tap:{key}"),
        };
        text.push_str(&format!("'{name}' = '{target}'\n"));
    }
    Ok(text)
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut bytes = Vec::new();
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        return Err(Failure::Invalid);
    }
    Ok(Some(bytes))
}

#[cfg(not(feature = "offline-bundle"))]
pub(super) fn load_sdk_path(dir: &Path) -> String {
    read(&dir.join(SDK_PATH))
        .ok()
        .flatten()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default()
}

pub(super) fn load(dir: &Path) -> Result<Settings, Failure> {
    read(&dir.join(MAIN))?
        .as_deref()
        .map(decode)
        .transpose()
        .map(Option::unwrap_or_default)
}
fn timestamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}

fn replace(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let tmp = dir.join(format!("{name}.{}-{}.tmp", std::process::id(), timestamp()));
    let mut file = File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, dir.join(name))
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

// The primary file is replaced, so lock a stable sibling across both writes.
fn writer(dir: &Path) -> Result<File, Failure> {
    fs::create_dir_all(dir)?;
    let lock = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join("settings.lock"))?;
    lock.try_lock().map_err(|_| Failure::Io)?;
    Ok(lock)
}

#[derive(Clone, Default)]
pub(super) struct Changes {
    pub close_to_tray: Option<bool>,
    pub rumble_enabled: Option<bool>,
    pub language: Option<LanguagePreference>,
    pub config: Option<Config>,
    #[cfg(not(feature = "offline-bundle"))]
    pub sdk_path: Option<String>,
}

pub(super) fn update(dir: &Path, changes: &Changes) -> Result<(), Failure> {
    let _lock = writer(dir)?;
    #[cfg(not(feature = "offline-bundle"))]
    if let Some(path) = &changes.sdk_path {
        if path.len() as u64 > LIMIT {
            return Err(Failure::Io);
        }
        replace(dir, SDK_PATH, path.as_bytes())?;
        if changes.language.is_none()
            && changes.close_to_tray.is_none()
            && changes.rumble_enabled.is_none()
            && changes.config.is_none()
        {
            return Ok(());
        }
    }
    let previous = read(&dir.join(MAIN))?;
    // Another window may have changed other preferences since startup.
    let mut settings = previous
        .as_deref()
        .map(decode)
        .transpose()?
        .unwrap_or_default();
    if let Some(language) = changes.language {
        settings.language = language;
    }
    if let Some(enabled) = changes.close_to_tray {
        settings.close_to_tray = enabled;
    }
    if let Some(enabled) = changes.rumble_enabled {
        settings.rumble_enabled = enabled;
    }
    if let Some(config) = &changes.config {
        settings.config = config.clone();
    }
    let text = encode(&settings)?;
    if let Some(previous) = previous {
        replace(dir, BACKUP, &previous)?;
    }
    replace(dir, MAIN, text.as_bytes())?;
    Ok(())
}

pub(super) fn recover(dir: &Path, backup: bool) -> Result<Settings, Failure> {
    let _lock = writer(dir)?;
    // Another instance may have already repaired the file while the dialog was open.
    match load(dir) {
        Err(Failure::Invalid | Failure::Version) => {}
        current => return current,
    }
    let settings = if backup {
        let bytes = read(&dir.join(BACKUP))
            .ok()
            .flatten()
            .ok_or(Failure::Backup)?;
        decode(&bytes).map_err(|_| Failure::Backup)?
    } else {
        Settings::default()
    };
    let text = encode(&settings)?;
    // Archive even oversized or non-UTF8 originals without loading them into memory.
    let mut original = File::open(dir.join(MAIN))?;
    let archive = dir.join(format!("settings.invalid-{}.toml", timestamp()));
    let mut copy = File::create_new(archive)?;
    io::copy(&mut original, &mut copy)?;
    copy.sync_all()?;
    drop(original);
    replace(dir, MAIN, text.as_bytes())?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nspro2_core::controller::CAPTURE;

    fn save(dir: &Path, settings: &Settings) -> Result<(), Failure> {
        update(
            dir,
            &Changes {
                close_to_tray: Some(settings.close_to_tray),
                rumble_enabled: Some(settings.rumble_enabled),
                language: Some(settings.language),
                config: Some(settings.config.clone()),
                ..Changes::default()
            },
        )
    }

    #[test]
    fn independent_windows_merge_language_rumble_and_mapping_changes() {
        let dir = std::env::temp_dir().join(format!("nspro2-merge-{}", timestamp()));
        let mut config = Config::default();
        config.layout = Layout::Name;
        let language = Manual(Language::Japanese);
        let layout_edit = Changes {
            config: Some(config.clone()),
            ..Changes::default()
        };
        let language_edit = Changes {
            language: Some(language),
            close_to_tray: Some(true),
            ..Changes::default()
        };
        update(&dir, &layout_edit).unwrap();
        update(
            &dir,
            &Changes {
                rumble_enabled: Some(false),
                ..Changes::default()
            },
        )
        .unwrap();
        update(&dir, &language_edit).unwrap();
        assert_eq!(load(&dir).unwrap().config, config);
        update(&dir, &layout_edit).unwrap();
        assert_eq!(load(&dir).unwrap().language, language);
        assert!(load(&dir).unwrap().close_to_tray);
        assert!(!load(&dir).unwrap().rumble_enabled);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn legacy_settings_enable_rumble_and_only_accept_boolean_overrides() {
        let old = "version = 1\nlanguage = 'ja'\nlayout = 'name'\n[mappings]\nC = 'off'";
        let settings = decode(old.as_bytes()).unwrap();
        assert!(settings.rumble_enabled);
        assert!(!settings.close_to_tray);
        let previous = decode(format!("rumble_enabled = false\n{old}").as_bytes()).unwrap();
        assert!(!previous.close_to_tray);
        assert!(!previous.rumble_enabled);
        assert_eq!(settings.language, Manual(Language::Japanese));
        assert_eq!(settings.config.layout, Layout::Name);
        for invalid in [
            "close_to_tray = 'true'",
            "close_to_tray = 1",
            "rumble_enabled = 'false'",
            "rumble_enabled = 0",
            "other = true",
        ] {
            assert_eq!(
                decode(format!("{invalid}\n{old}").as_bytes()),
                Err(Failure::Invalid)
            );
        }
    }

    #[test]
    fn all_preferences_and_overrides_round_trip() {
        for (_, language) in LANGUAGES {
            let mut settings = Settings {
                language,
                ..Settings::default()
            };
            settings.config.layout = Layout::Name;
            for (i, _) in SOURCES.iter().enumerate() {
                let mapping = match i {
                    CAPTURE => Mapping::Tap("F10"),
                    0 => Mapping::Xbox("B"),
                    1 => Mapping::Off,
                    _ => Mapping::Key("Space"),
                };
                settings.config.assign(i, Some(mapping)).unwrap();
            }
            let bytes = encode(&settings).unwrap();
            assert_eq!(decode(bytes.as_bytes()), Ok(settings));
        }
    }

    #[test]
    fn rejects_unsupported_and_invalid_documents() {
        assert_eq!(decode(b"version = 2"), Err(Failure::Version));
        let default = encode(&Settings::default()).unwrap();
        for bad in [
            "A = 'tap:F12'",
            "B = 'key:invalid'",
            "unknown = 'off'",
            "X = 3",
            "C = 'off'\nC = 'off'",
        ] {
            assert_eq!(
                decode(format!("{default}{bad}").as_bytes()),
                Err(Failure::Invalid)
            );
        }
    }

    #[test]
    fn restart_write_failure_and_recovery_preserve_previous_files() {
        let dir = &std::env::temp_dir().join(format!(
            "nspro2-settings-{}-{}",
            std::process::id(),
            timestamp()
        ));
        let defaults = Settings::default();
        let first = Settings {
            close_to_tray: true,
            language: Manual(Language::Korean),
            rumble_enabled: false,
            ..Settings::default()
        };
        assert_eq!(load(dir).unwrap(), defaults);
        save(dir, &first).unwrap();
        fs::create_dir(dir.join(BACKUP)).unwrap();
        assert_eq!(save(dir, &defaults), Err(Failure::Io));
        assert_eq!(load(dir).unwrap(), first);
        fs::remove_dir(dir.join(BACKUP)).unwrap();
        save(dir, &defaults).unwrap();
        assert_eq!(load(dir).unwrap(), defaults);

        fs::write(dir.join(MAIN), [0xff]).unwrap();
        assert_eq!(load(dir), Err(Failure::Invalid));
        assert_eq!(save(dir, &defaults), Err(Failure::Invalid));
        assert_eq!(recover(dir, true).unwrap(), first);
        assert_eq!(recover(dir, false).unwrap(), first);
        assert_eq!(load(dir).unwrap(), first);
        fs::write(dir.join(MAIN), "version = 9").unwrap();
        fs::write(dir.join(BACKUP), "broken").unwrap();
        assert_eq!(recover(dir, true), Err(Failure::Backup));
        assert_eq!(load(dir), Err(Failure::Version));
        assert_eq!(recover(dir, false).unwrap(), defaults);
        assert_eq!(load(dir).unwrap(), defaults);
        let archives: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|f| {
                f.file_name()
                    .to_string_lossy()
                    .starts_with("settings.invalid-")
            })
            .map(|f| fs::read(f.path()).unwrap())
            .collect();
        assert!(archives.contains(&vec![0xff]));
        assert!(archives.contains(&b"version = 9".to_vec()));
        fs::remove_dir_all(dir).unwrap();
    }
}
