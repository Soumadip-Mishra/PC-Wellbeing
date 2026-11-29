//! Installed desktop entries and app icons, found through the XDG base
//! directories the way GNOME finds them.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::categories::{self, Category, Guess};
use crate::model::AppId;

/// `$XDG_DATA_HOME` (or `~/.local/share`) followed by `$XDG_DATA_DIRS` (or
/// `/usr/local/share:/usr/share`), highest priority first. Flatpak and Snap
/// add their export folders to `$XDG_DATA_DIRS`.
pub fn data_dirs() -> Vec<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let data_home = var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".local/share")));
    let data_dirs = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    data_home
        .into_iter()
        .chain(std::env::split_paths(&data_dirs))
        .collect()
}

/// The `[Desktop Entry]` keys PC Wellbeing uses.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    /// The untranslated `Name`.
    pub name: Option<String>,
    pub no_display: bool,
    pub startup_wm_class: Option<String>,
    /// An icon name to look up in the icon theme, or an absolute path.
    pub icon: Option<String>,
    /// The `Categories` list, such as `["Network", "WebBrowser"]`.
    pub categories: Vec<String>,
}

impl DesktopEntry {
    pub fn parse(text: &str) -> Self {
        let mut entry = Self::default();
        let mut in_main_group = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_main_group = line == "[Desktop Entry]";
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| in_main_group) else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "Name" if !value.is_empty() => entry.name = Some(value.to_owned()),
                "NoDisplay" => entry.no_display = value == "true",
                "StartupWMClass" => entry.startup_wm_class = Some(value.to_owned()),
                "Icon" if !value.is_empty() => entry.icon = Some(value.to_owned()),
                "Categories" => {
                    entry.categories = value
                        .split(';')
                        .map(str::trim)
                        .filter(|c| !c.is_empty())
                        .map(str::to_owned)
                        .collect();
                }
                _ => {}
            }
        }
        entry
    }
}

/// The desktop file with ID `id` in the first of `app_dirs` that has one.
pub fn find_desktop_file(app_dirs: &[PathBuf], id: &str) -> Option<PathBuf> {
    let file = format!("{id}.desktop");
    app_dirs
        .iter()
        .map(|dir| dir.join(&file))
        .find(|path| path.is_file())
}

/// Guesses categories from the `Categories` of installed desktop files,
/// after the table of well-known apps.
#[derive(Debug)]
pub struct DesktopGuess {
    app_dirs: Vec<PathBuf>,
    found: HashMap<AppId, Category>,
}

impl DesktopGuess {
    pub fn from_env() -> Self {
        Self::new(data_dirs())
    }

    pub fn new(data_dirs: Vec<PathBuf>) -> Self {
        Self {
            app_dirs: data_dirs.iter().map(|d| d.join("applications")).collect(),
            found: HashMap::new(),
        }
    }
}

impl Guess for DesktopGuess {
    /// Guesses from an app's desktop file are cached; apps without one are
    /// looked up again next time, so an app installed later is guessed.
    fn guess(&mut self, app_id: &AppId) -> Category {
        if let Some(category) = categories::known_app(app_id) {
            return category;
        }
        if let Some(category) = self.found.get(app_id) {
            return *category;
        }
        let id = app_id.as_str();
        if id.is_empty() || id.contains('/') {
            return Category::Other;
        }
        let Some(text) =
            find_desktop_file(&self.app_dirs, id).and_then(|p| fs::read_to_string(p).ok())
        else {
            return Category::Other;
        };
        let category = categories::from_desktop_categories(&DesktopEntry::parse(&text).categories);
        self.found.insert(app_id.clone(), category);
        category
    }
}

/// Icon sizes to try, best first: scalable, then large enough to stay sharp
/// at the sizes the UI draws, then whatever exists.
const ICON_SIZES: &[&str] = &[
    "scalable", "256x256", "512x512", "128x128", "96x96", "64x64", "48x48", "32x32",
];
const ICON_EXTENSIONS: &[&str] = &["svg", "png"];

/// Finds the icon file for an app: the `Icon` of its desktop entry, looked
/// up in the hicolor theme every app installs into, then in `pixmaps`.
#[derive(Debug)]
pub struct IconFinder {
    data_dirs: Vec<PathBuf>,
    found: HashMap<AppId, PathBuf>,
}

impl IconFinder {
    pub fn from_env() -> Self {
        Self::new(data_dirs())
    }

    pub fn new(data_dirs: Vec<PathBuf>) -> Self {
        Self {
            data_dirs,
            found: HashMap::new(),
        }
    }

    /// An SVG or PNG file for `app_id`, if one is installed. Found icons are
    /// cached; misses are looked up again next time, so an app installed
    /// later gets its icon.
    pub fn find(&mut self, app_id: &AppId) -> Option<PathBuf> {
        if let Some(path) = self.found.get(app_id) {
            return Some(path.clone());
        }
        let path = self.lookup(app_id)?;
        self.found.insert(app_id.clone(), path.clone());
        Some(path)
    }

    fn lookup(&self, app_id: &AppId) -> Option<PathBuf> {
        let id = app_id.as_str();
        if id.is_empty() || id.contains('/') || id == AppId::SYSTEM || id == AppId::UNKNOWN {
            return None;
        }
        let app_dirs: Vec<PathBuf> = self
            .data_dirs
            .iter()
            .map(|d| d.join("applications"))
            .collect();
        let icon = find_desktop_file(&app_dirs, id)
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| DesktopEntry::parse(&text).icon)
            // Windows without a desktop file are named after their class,
            // which is often also an icon name.
            .unwrap_or_else(|| id.to_owned());

        if Path::new(&icon).is_absolute() {
            let path = PathBuf::from(&icon);
            return (is_image(&path) && path.is_file()).then_some(path);
        }
        if icon.contains('/') {
            return None;
        }
        // `Icon=foo.png` is not allowed by the spec but happens.
        let name = icon
            .strip_suffix(".png")
            .or_else(|| icon.strip_suffix(".svg"))
            .unwrap_or(&icon);
        self.theme_icon(name)
    }

    fn theme_icon(&self, name: &str) -> Option<PathBuf> {
        let in_theme = self.data_dirs.iter().flat_map(|dir| {
            ICON_SIZES
                .iter()
                .map(move |size| dir.join("icons/hicolor").join(size).join("apps"))
        });
        let loose = self
            .data_dirs
            .iter()
            .flat_map(|dir| [dir.join("icons"), dir.join("pixmaps")]);
        in_theme.chain(loose).find_map(|dir| {
            ICON_EXTENSIONS
                .iter()
                .map(|ext| dir.join(format!("{name}.{ext}")))
                .find(|path| path.is_file())
        })
    }
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ICON_EXTENSIONS.contains(&e))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);

    impl Tmp {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "pcw-icons-{}-{}",
                std::process::id(),
                jiff::Timestamp::now().as_nanosecond()
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, path: &str, text: &str) -> PathBuf {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn parses_only_the_main_group() {
        let entry = DesktopEntry::parse(
            "[Desktop Entry]\nName=Firefox\nName[de]=Feuerfuchs\nIcon = firefox\nNoDisplay=true\n\
             Categories=Network; WebBrowser;\n\
             [Desktop Action new]\nName=New Window\nIcon=other\nStartupWMClass=x\nCategories=Game;\n",
        );
        assert_eq!(
            entry,
            DesktopEntry {
                name: Some("Firefox".into()),
                no_display: true,
                startup_wm_class: None,
                icon: Some("firefox".into()),
                categories: vec!["Network".into(), "WebBrowser".into()],
            }
        );
    }

    #[test]
    fn guesses_categories_from_desktop_files() {
        let tmp = Tmp::new();
        tmp.write(
            "system/applications/org.gnome.Ptyxis.desktop",
            "[Desktop Entry]\nCategories=GNOME;GTK;System;TerminalEmulator;\n",
        );
        tmp.write(
            "user/applications/firefox.desktop",
            "[Desktop Entry]\nCategories=Network;WebBrowser;\n",
        );
        tmp.write(
            "system/applications/discord.desktop",
            "[Desktop Entry]\nCategories=Network;InstantMessaging;\n",
        );
        let mut guess = DesktopGuess::new(vec![tmp.0.join("user"), tmp.0.join("system")]);
        let mut g = |id: &str| guess.guess(&AppId::new(id));
        assert_eq!(g("org.gnome.Ptyxis"), Category::Productive);
        assert_eq!(g("firefox"), Category::Browsing);
        assert_eq!(g("discord"), Category::Social, "the known-apps table wins");
        assert_eq!(g("no-desktop-file"), Category::Other);
        assert_eq!(g("../escape"), Category::Other);

        tmp.write(
            "user/applications/no-desktop-file.desktop",
            "[Desktop Entry]\nCategories=Game;\n",
        );
        assert_eq!(
            guess.guess(&AppId::new("no-desktop-file")),
            Category::Entertainment,
            "misses are looked up again"
        );
    }

    #[test]
    fn finds_icons_by_desktop_entry_theme_and_class() {
        let tmp = Tmp::new();
        let user = tmp.0.join("user");
        let system = tmp.0.join("system");
        tmp.write(
            "system/applications/org.gnome.Ptyxis.desktop",
            "[Desktop Entry]\nIcon=org.gnome.Ptyxis\n",
        );
        let ptyxis_png = tmp.write("system/icons/hicolor/48x48/apps/org.gnome.Ptyxis.png", "");
        let ptyxis_svg = tmp.write(
            "system/icons/hicolor/scalable/apps/org.gnome.Ptyxis.svg",
            "",
        );
        let snap_icon = tmp.write("snap/firefox/icon.png", "");
        tmp.write(
            "system/applications/firefox_firefox.desktop",
            &format!("[Desktop Entry]\nIcon={}\n", snap_icon.display()),
        );
        tmp.write(
            "system/applications/odd.desktop",
            "[Desktop Entry]\nIcon=odd.png\n",
        );
        let odd = tmp.write("system/pixmaps/odd.png", "");
        let class_icon = tmp.write("user/icons/hicolor/128x128/apps/someclass.png", "");
        tmp.write(
            "system/applications/broken.desktop",
            "[Desktop Entry]\nIcon=/etc/passwd\n",
        );

        let mut finder = IconFinder::new(vec![user, system]);
        let find = |f: &mut IconFinder, id: &str| f.find(&AppId::new(id));
        assert_eq!(
            find(&mut finder, "org.gnome.Ptyxis"),
            Some(ptyxis_svg.clone())
        );
        assert_ne!(find(&mut finder, "org.gnome.Ptyxis"), Some(ptyxis_png));
        assert_eq!(find(&mut finder, "firefox_firefox"), Some(snap_icon));
        assert_eq!(find(&mut finder, "odd"), Some(odd));
        assert_eq!(find(&mut finder, "someclass"), Some(class_icon));
        assert_eq!(find(&mut finder, "broken"), None, "only SVG and PNG files");
        assert_eq!(find(&mut finder, "system"), None);
        assert_eq!(find(&mut finder, "../escape"), None);
        assert_eq!(find(&mut finder, "missing"), None);

        // Found icons are cached even if the file disappears.
        fs::remove_file(&ptyxis_svg).unwrap();
        assert_eq!(find(&mut finder, "org.gnome.Ptyxis"), Some(ptyxis_svg));
    }
}
