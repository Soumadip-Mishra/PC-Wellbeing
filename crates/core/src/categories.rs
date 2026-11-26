//! App categories: the seven defaults, the automatic guess, and the rule that
//! the user's choice always wins.
//!
//! Only user edits are stored (in `app_meta.category`); an app without one
//! is guessed again on every read. A guess can therefore improve when an app
//! updates its desktop file, and clearing an edit returns the app to its
//! guess.

use std::collections::HashMap;
use std::fmt;

use crate::model::AppId;
use crate::storage::{Result, Storage};

/// The default categories, in the order the UI lists and stacks them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Productive,
    Communication,
    Social,
    Entertainment,
    Browsing,
    Utilities,
    Other,
}

impl Category {
    pub const ALL: [Self; 7] = [
        Self::Productive,
        Self::Communication,
        Self::Social,
        Self::Entertainment,
        Self::Browsing,
        Self::Utilities,
        Self::Other,
    ];

    /// The stable key stored in the database and sent to the UI.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Productive => "productive",
            Self::Communication => "communication",
            Self::Social => "social",
            Self::Entertainment => "entertainment",
            Self::Browsing => "browsing",
            Self::Utilities => "utilities",
            Self::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == s)
    }
}

impl fmt::Display for Category {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Guesses a category for an app the user has not categorized.
pub trait Guess {
    fn guess(&mut self, app_id: &AppId) -> Category;
}

/// Well-known apps whose desktop files say too little, matched by their app
/// ID ignoring case. The freedesktop categories have no "social" entry, so
/// this table is the only way an app is guessed as Social.
const KNOWN_APPS: &[(&str, Category)] = &[
    ("discord", Category::Social),
    ("com.discordapp.discord", Category::Social),
    ("dev.geopjr.tuba", Category::Social),
    ("org.kde.tokodon", Category::Social),
    ("social.whalebird.whalebird", Category::Social),
];

/// The category from [`KNOWN_APPS`], if `app_id` is listed there.
pub fn known_app(app_id: &AppId) -> Option<Category> {
    let id = app_id.as_str();
    KNOWN_APPS
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(id))
        .map(|(_, category)| *category)
}

/// freedesktop.org menu categories, checked in this order: the first rule
/// with any matching entry wins. Specific entries come before the broad main
/// categories they usually appear with, so an IDE that also lists `Utility`
/// is Productive and an audio editor that also lists `AudioVideo` is too.
const DESKTOP_RULES: &[(&[&str], Category)] = &[
    (&["WebBrowser"], Category::Browsing),
    (
        &[
            "Email",
            "InstantMessaging",
            "Chat",
            "IRCClient",
            "Telephony",
            "VideoConference",
            "ContactManagement",
        ],
        Category::Communication,
    ),
    (&["Game"], Category::Entertainment),
    (
        &[
            "Development",
            "IDE",
            "TextEditor",
            "TerminalEmulator",
            "Office",
            "WordProcessor",
            "Spreadsheet",
            "Presentation",
            "Database",
            "ProjectManagement",
            "Calendar",
            "Graphics",
            "AudioVideoEditing",
            "Education",
            "Science",
            "Engineering",
        ],
        Category::Productive,
    ),
    (
        &["AudioVideo", "Audio", "Video", "Player", "Music", "TV"],
        Category::Entertainment,
    ),
    (
        &[
            "Utility",
            "System",
            "Settings",
            "FileManager",
            "FileTransfer",
            "Archiving",
            "Accessibility",
            "Calculator",
            "Monitor",
            "PackageManager",
        ],
        Category::Utilities,
    ),
];

/// The category for a desktop file's `Categories=` entries.
pub fn from_desktop_categories<S: AsRef<str>>(categories: &[S]) -> Category {
    DESKTOP_RULES
        .iter()
        .find(|(names, _)| {
            categories
                .iter()
                .any(|c| names.contains(&c.as_ref().trim()))
        })
        .map_or(Category::Other, |(_, category)| *category)
}

/// The guess used where no desktop files exist yet (Windows and macOS until
/// their built-in tables arrive): the known-apps table, else Other.
#[derive(Debug, Default)]
pub struct TableGuess;

impl Guess for TableGuess {
    fn guess(&mut self, app_id: &AppId) -> Category {
        known_app(app_id).unwrap_or(Category::Other)
    }
}

/// The best guesser for this OS.
pub fn system_guesser() -> Box<dyn Guess + Send> {
    #[cfg(target_os = "linux")]
    {
        Box::new(crate::platform::linux_desktop::DesktopGuess::from_env())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Box::new(TableGuess)
    }
}

/// An app's category and whether the user chose it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assigned {
    pub category: Category,
    pub user_set: bool,
}

/// Resolves categories for many apps with one read of the user's edits.
pub struct Categorizer<'a> {
    overrides: HashMap<AppId, Category>,
    guess: &'a mut dyn Guess,
}

impl<'a> Categorizer<'a> {
    pub fn new(db: &Storage, guess: &'a mut dyn Guess) -> Result<Self> {
        Ok(Self {
            overrides: db.category_overrides()?,
            guess,
        })
    }

    /// The user's choice if there is one, else the guess. System and
    /// Unknown app are always Other and cannot be changed.
    pub fn assigned(&mut self, app_id: &AppId) -> Assigned {
        if app_id.is_system() || app_id.as_str() == AppId::UNKNOWN {
            return Assigned {
                category: Category::Other,
                user_set: false,
            };
        }
        match self.overrides.get(app_id) {
            Some(category) => Assigned {
                category: *category,
                user_set: true,
            },
            None => Assigned {
                category: self.guess.guess(app_id),
                user_set: false,
            },
        }
    }

    pub fn category(&mut self, app_id: &AppId) -> Category {
        self.assigned(app_id).category
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_in_order() {
        for category in Category::ALL {
            assert_eq!(Category::parse(category.as_str()), Some(category));
        }
        assert_eq!(Category::parse("Productive"), None);
        let mut sorted = Category::ALL;
        sorted.sort();
        assert_eq!(sorted, Category::ALL);
    }

    #[test]
    fn guesses_from_real_desktop_files() {
        let guess = |line: &str| from_desktop_categories(&line.split(';').collect::<Vec<_>>());
        use Category::*;
        assert_eq!(guess("Network;WebBrowser;"), Browsing, "Firefox");
        assert_eq!(
            guess("Utility;TextEditor;Development;IDE;"),
            Productive,
            "VS Code"
        );
        assert_eq!(
            guess("GNOME;GTK;System;TerminalEmulator;"),
            Productive,
            "Ptyxis"
        );
        assert_eq!(guess("Network;InstantMessaging;"), Communication, "Slack");
        assert_eq!(guess("Network;Email;GTK;"), Communication, "Geary");
        assert_eq!(
            guess("Audio;Music;Player;AudioVideo;"),
            Entertainment,
            "Spotify"
        );
        assert_eq!(guess("Network;FileTransfer;Game;"), Entertainment, "Steam");
        assert_eq!(
            guess("AudioVideo;Audio;AudioVideoEditing;"),
            Productive,
            "Audacity"
        );
        assert_eq!(
            guess("GNOME;GTK;Utility;Core;FileManager;"),
            Utilities,
            "Files"
        );
        assert_eq!(
            guess("GNOME;GTK;Settings;X-GNOME-Settings-Panel;"),
            Utilities
        );
        assert_eq!(guess(""), Other);
        assert_eq!(guess("Network;"), Other);
    }

    #[test]
    fn known_apps_ignore_case() {
        assert_eq!(known_app(&AppId::new("Discord")), Some(Category::Social));
        assert_eq!(known_app(&AppId::new("firefox")), None);
        assert_eq!(TableGuess.guess(&AppId::new("firefox")), Category::Other);
    }

    struct Fixed(Category);

    impl Guess for Fixed {
        fn guess(&mut self, _app_id: &AppId) -> Category {
            self.0
        }
    }

    #[test]
    fn user_edits_win_and_system_is_always_other() {
        let db = Storage::open_in_memory().unwrap();
        let code = AppId::new("code");
        db.set_app_category(&code, Some(Category::Entertainment))
            .unwrap();
        let mut guess = Fixed(Category::Productive);
        let mut c = Categorizer::new(&db, &mut guess).unwrap();
        assert_eq!(
            c.assigned(&code),
            Assigned {
                category: Category::Entertainment,
                user_set: true
            }
        );
        assert_eq!(
            c.assigned(&AppId::new("firefox")),
            Assigned {
                category: Category::Productive,
                user_set: false
            }
        );
        assert_eq!(c.category(&AppId::system()), Category::Other);
        assert_eq!(c.category(&AppId::unknown()), Category::Other);

        db.set_app_category(&code, None).unwrap();
        let mut c = Categorizer::new(&db, &mut guess).unwrap();
        assert_eq!(c.category(&code), Category::Productive);
    }
}
