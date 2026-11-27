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

/// Well-known Windows programs by exe file name, ignoring case. Windows apps
/// carry no category metadata, so this table is the whole guess there.
const KNOWN_EXES: &[(&str, Category)] = &[
    // Browsing
    ("chrome.exe", Category::Browsing),
    ("msedge.exe", Category::Browsing),
    ("firefox.exe", Category::Browsing),
    ("brave.exe", Category::Browsing),
    ("opera.exe", Category::Browsing),
    ("vivaldi.exe", Category::Browsing),
    ("arc.exe", Category::Browsing),
    ("zen.exe", Category::Browsing),
    ("librewolf.exe", Category::Browsing),
    // Communication
    ("outlook.exe", Category::Communication),
    ("olk.exe", Category::Communication),
    ("thunderbird.exe", Category::Communication),
    ("ms-teams.exe", Category::Communication),
    ("teams.exe", Category::Communication),
    ("slack.exe", Category::Communication),
    ("zoom.exe", Category::Communication),
    ("skype.exe", Category::Communication),
    ("whatsapp.exe", Category::Communication),
    ("whatsapp.root.exe", Category::Communication),
    ("telegram.exe", Category::Communication),
    ("signal.exe", Category::Communication),
    // Social
    ("discord.exe", Category::Social),
    // Entertainment
    ("spotify.exe", Category::Entertainment),
    ("vlc.exe", Category::Entertainment),
    ("mpv.exe", Category::Entertainment),
    ("mpc-hc64.exe", Category::Entertainment),
    ("netflix.exe", Category::Entertainment),
    ("steam.exe", Category::Entertainment),
    ("steamwebhelper.exe", Category::Entertainment),
    ("epicgameslauncher.exe", Category::Entertainment),
    ("battle.net.exe", Category::Entertainment),
    ("microsoft.media.player.exe", Category::Entertainment),
    ("wmplayer.exe", Category::Entertainment),
    ("itunes.exe", Category::Entertainment),
    // Productive
    ("code.exe", Category::Productive),
    ("cursor.exe", Category::Productive),
    ("devenv.exe", Category::Productive),
    ("idea64.exe", Category::Productive),
    ("pycharm64.exe", Category::Productive),
    ("clion64.exe", Category::Productive),
    ("rustrover64.exe", Category::Productive),
    ("webstorm64.exe", Category::Productive),
    ("studio64.exe", Category::Productive),
    ("sublime_text.exe", Category::Productive),
    ("notepad++.exe", Category::Productive),
    ("windowsterminal.exe", Category::Productive),
    ("wezterm-gui.exe", Category::Productive),
    ("alacritty.exe", Category::Productive),
    ("powershell.exe", Category::Productive),
    ("pwsh.exe", Category::Productive),
    ("cmd.exe", Category::Productive),
    ("winword.exe", Category::Productive),
    ("excel.exe", Category::Productive),
    ("powerpnt.exe", Category::Productive),
    ("onenote.exe", Category::Productive),
    ("msaccess.exe", Category::Productive),
    ("soffice.bin", Category::Productive),
    ("soffice.exe", Category::Productive),
    ("obsidian.exe", Category::Productive),
    ("notion.exe", Category::Productive),
    ("figma.exe", Category::Productive),
    ("photoshop.exe", Category::Productive),
    ("illustrator.exe", Category::Productive),
    ("blender.exe", Category::Productive),
    ("gimp-2.10.exe", Category::Productive),
    ("inkscape.exe", Category::Productive),
    ("acrobat.exe", Category::Productive),
    ("matlab.exe", Category::Productive),
    // Utilities
    ("explorer.exe", Category::Utilities),
    ("notepad.exe", Category::Utilities),
    ("taskmgr.exe", Category::Utilities),
    ("systemsettings.exe", Category::Utilities),
    ("control.exe", Category::Utilities),
    ("mmc.exe", Category::Utilities),
    ("regedit.exe", Category::Utilities),
    ("calculatorapp.exe", Category::Utilities),
    ("calc.exe", Category::Utilities),
    ("snippingtool.exe", Category::Utilities),
    ("7zfm.exe", Category::Utilities),
    ("winrar.exe", Category::Utilities),
    ("everything.exe", Category::Utilities),
    ("powertoys.exe", Category::Utilities),
];

/// The file name of a Windows app ID, which is the exe path, such as
/// `chrome.exe` for `C:\Program Files\Google\Chrome\Application\chrome.exe`.
/// `None` for app IDs that are not exe paths.
pub fn exe_file_name(app_id: &AppId) -> Option<&str> {
    let id = app_id.as_str();
    let name = id.rsplit(['\\', '/']).next()?;
    (name.len() < id.len()).then_some(name)
}

/// The category from [`KNOWN_EXES`], if `app_id` is the path of one.
pub fn known_exe(app_id: &AppId) -> Option<Category> {
    let name = exe_file_name(app_id)?;
    KNOWN_EXES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .map(|(_, category)| *category)
}

/// Well-known macOS apps by bundle ID, ignoring case. Most Mac apps carry no
/// usable category, so this table is the whole guess there.
const KNOWN_BUNDLES: &[(&str, Category)] = &[
    // Browsing
    ("com.apple.Safari", Category::Browsing),
    ("com.google.Chrome", Category::Browsing),
    ("org.mozilla.firefox", Category::Browsing),
    ("com.brave.Browser", Category::Browsing),
    ("com.microsoft.edgemac", Category::Browsing),
    ("company.thebrowser.Browser", Category::Browsing),
    ("com.operasoftware.Opera", Category::Browsing),
    ("com.vivaldi.Vivaldi", Category::Browsing),
    ("app.zen-browser.zen", Category::Browsing),
    // Communication
    ("com.apple.mail", Category::Communication),
    ("com.apple.MobileSMS", Category::Communication),
    ("com.apple.FaceTime", Category::Communication),
    ("com.microsoft.Outlook", Category::Communication),
    ("com.microsoft.teams2", Category::Communication),
    ("com.tinyspeck.slackmacgap", Category::Communication),
    ("us.zoom.xos", Category::Communication),
    ("net.whatsapp.WhatsApp", Category::Communication),
    ("ru.keepcoder.Telegram", Category::Communication),
    ("org.whispersystems.signal-desktop", Category::Communication),
    ("org.mozilla.thunderbird", Category::Communication),
    // Social
    ("com.hnc.Discord", Category::Social),
    // Entertainment
    ("com.spotify.client", Category::Entertainment),
    ("com.apple.Music", Category::Entertainment),
    ("com.apple.TV", Category::Entertainment),
    ("com.apple.podcasts", Category::Entertainment),
    ("org.videolan.vlc", Category::Entertainment),
    ("io.mpv", Category::Entertainment),
    ("com.valvesoftware.steam", Category::Entertainment),
    // Productive
    ("com.microsoft.VSCode", Category::Productive),
    ("com.apple.dt.Xcode", Category::Productive),
    ("com.jetbrains.intellij", Category::Productive),
    ("com.jetbrains.pycharm", Category::Productive),
    ("com.jetbrains.CLion", Category::Productive),
    ("com.jetbrains.rustrover", Category::Productive),
    ("com.jetbrains.WebStorm", Category::Productive),
    ("com.google.android.studio", Category::Productive),
    ("com.sublimetext.4", Category::Productive),
    ("com.apple.Terminal", Category::Productive),
    ("com.googlecode.iterm2", Category::Productive),
    ("com.github.wez.wezterm", Category::Productive),
    ("org.alacritty", Category::Productive),
    ("com.mitchellh.ghostty", Category::Productive),
    ("dev.warp.Warp-Stable", Category::Productive),
    ("com.microsoft.Word", Category::Productive),
    ("com.microsoft.Excel", Category::Productive),
    ("com.microsoft.Powerpoint", Category::Productive),
    ("com.microsoft.onenote.mac", Category::Productive),
    ("com.apple.iWork.Pages", Category::Productive),
    ("com.apple.iWork.Numbers", Category::Productive),
    ("com.apple.iWork.Keynote", Category::Productive),
    ("org.libreoffice.script", Category::Productive),
    ("com.apple.Notes", Category::Productive),
    ("com.apple.iCal", Category::Productive),
    ("com.apple.reminders", Category::Productive),
    ("md.obsidian", Category::Productive),
    ("notion.id", Category::Productive),
    ("com.figma.Desktop", Category::Productive),
    ("org.blenderfoundation.blender", Category::Productive),
    ("org.inkscape.Inkscape", Category::Productive),
    // Utilities
    ("com.apple.finder", Category::Utilities),
    ("com.apple.systempreferences", Category::Utilities),
    ("com.apple.ActivityMonitor", Category::Utilities),
    ("com.apple.calculator", Category::Utilities),
    ("com.apple.Preview", Category::Utilities),
    ("com.apple.TextEdit", Category::Utilities),
    ("com.apple.AppStore", Category::Utilities),
    ("com.apple.archiveutility", Category::Utilities),
    ("com.apple.DiskUtility", Category::Utilities),
    ("com.apple.Console", Category::Utilities),
];

/// The category from [`KNOWN_BUNDLES`], if `app_id` is listed there.
pub fn known_bundle(app_id: &AppId) -> Option<Category> {
    let id = app_id.as_str();
    KNOWN_BUNDLES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(id))
        .map(|(_, category)| *category)
}

/// The guess used where no desktop files exist (Windows and macOS): the
/// known-apps, known-exes and known-bundles tables, else Other.
#[derive(Debug, Default)]
pub struct TableGuess;

impl Guess for TableGuess {
    fn guess(&mut self, app_id: &AppId) -> Category {
        known_app(app_id)
            .or_else(|| known_exe(app_id))
            .or_else(|| known_bundle(app_id))
            .unwrap_or(Category::Other)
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
    fn guesses_windows_apps_from_their_exe() {
        let mut guess = TableGuess;
        let mut of = |id: &str| guess.guess(&AppId::new(id));
        use Category::*;
        assert_eq!(
            of(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            Browsing
        );
        assert_eq!(
            of(r"C:\Users\me\AppData\Local\Discord\app-1.0.9\Discord.exe"),
            Social
        );
        assert_eq!(
            of(r"C:\Users\me\AppData\Local\Programs\Microsoft VS Code\Code.exe"),
            Productive
        );
        assert_eq!(of(r"C:\Windows\explorer.exe"), Utilities);
        assert_eq!(of(r"D:\Games\Unknown\game.exe"), Other);
        assert_eq!(of("discord"), Social, "the known-apps table still applies");
        assert_eq!(of("chrome.exe"), Other, "only exe paths match");
    }

    #[test]
    fn guesses_mac_apps_from_their_bundle_id() {
        let mut guess = TableGuess;
        let mut of = |id: &str| guess.guess(&AppId::new(id));
        use Category::*;
        assert_eq!(of("com.apple.Safari"), Browsing);
        assert_eq!(of("com.google.chrome"), Browsing, "case does not matter");
        assert_eq!(of("com.hnc.Discord"), Social);
        assert_eq!(of("com.microsoft.VSCode"), Productive);
        assert_eq!(of("com.apple.finder"), Utilities);
        assert_eq!(of("com.example.unknown"), Other);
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
