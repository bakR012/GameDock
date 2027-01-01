//! The installer and dock must agree before either creates a preference.
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

pub const PREFS: &str = r"Software\GameDock";

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

#[derive(Debug, PartialEq)]
pub struct Choice {
    pub english: bool,
    pub first_run: bool,
}

fn choose(saved: Option<u32>, existing: bool, ui_language: u16) -> Choice {
    // Older versions used Arabic when the language value was absent.
    let first_run = saved.is_none() && !existing;
    Choice {
        english: saved.map_or(first_run && ui_language & 0x03ff != 1, |v| v != 0),
        first_run,
    }
}

pub fn current() -> Choice {
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let existing = match root.open_subkey(PREFS) {
        Ok(key) => {
            if let Ok(value) = key.get_value("English") {
                return choose(Some(value), true, 0);
            }
            // A failed installation may leave an empty Installation subkey.
            key.query_info().map_or(true, |info| {
                info.values != 0
                    || info.sub_keys > 1
                    || (info.sub_keys == 1
                        && !key
                            .open_subkey("Installation")
                            .and_then(|k| k.query_info())
                            .is_ok_and(|i| i.values == 0 && i.sub_keys == 0))
            })
        }
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    };
    choose(None, existing, unsafe { GetUserDefaultUILanguage() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_language_only_sets_a_new_profile() {
        for id in [0x0401, 0x3401, 0x2801, 0x3c01] {
            assert_eq!(
                choose(None, false, id),
                Choice {
                    english: false,
                    first_run: true
                }
            );
        }
        for id in [0x0409, 0x0809, 0x040c, 0x0411, 0] {
            assert_eq!(
                choose(None, false, id),
                Choice {
                    english: true,
                    first_run: true
                }
            );
        }
    }

    #[test]
    fn manual_selection_and_legacy_arabic_survive_upgrades() {
        for id in [0x3401, 0x0409] {
            for (saved, english) in [(Some(0), false), (Some(1), true), (None, false)] {
                assert_eq!(
                    choose(saved, true, id),
                    Choice {
                        english,
                        first_run: false
                    }
                );
            }
        }
    }
}
