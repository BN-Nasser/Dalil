//! The `config.toml` schema, its defaults and its validation.
//!
//! `docs/features.md` §10 is normative for keys and defaults; `docs/architecture.md` §11
//! describes the file. Partial files work because every section and field defaults.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use super::favorites::{Favorites, normalize_absolute};
use super::icon_overrides::IconOverrides;
use super::issue::Issue;
use super::layouts::SavedLayout;
use super::sidebar::{
    BuiltinSectionConfig, SidebarConfig, SidebarDensity, SidebarIconStyle, SidebarSectionConfig,
    normalize_hex_color, normalize_icon_id,
};

/// Default built-in backdrop id (near-black file area).
pub fn default_backdrop() -> String {
    "ubuntu-black".to_owned()
}

/// Default backdrop dimming, in percent.
pub fn default_backdrop_darkness() -> u8 {
    0
}

/// Default `appearance.icon_size` (features §10).
pub const DEFAULT_ICON_SIZE: u16 = 64;
/// Smallest accepted icon size.
pub const ICON_SIZE_MIN: u16 = 16;
/// Largest accepted icon size.
pub const ICON_SIZE_MAX: u16 = 256;
/// Most transparent window allowed, in percent: below this the app gets hard to find and read.
pub const OPACITY_MIN: u8 = 40;
/// Fully opaque window, the default.
pub const OPACITY_MAX: u8 = 100;
/// `navigation.terminal` value that means "auto-detect the terminal".
pub const TERMINAL_AUTO: &str = "auto";

/// Sections and keys Dalil understands (features §10). Anything else is reported as a
/// warning but kept in the file, so hand-written keys survive a save (architecture §11.2).
const KNOWN_KEYS: &[(&str, &[&str])] = &[
    ("general", &["language", "session_restore"]),
    (
        "appearance",
        &[
            "theme",
            "accent",
            "background_tint",
            "sidebar_color",
            "background_image",
            "backdrop",
            "backdrop_darkness",
            "backdrop_rotate_minutes",
            "backdrop_folder",
            "opacity",
            "glass",
            "folder_color",
            "folder_colors",
            "folder_icon_style",
            "folder_icon_styles",
            "folder_crescent",
            "ubuntu_default_applied",
            "sidebar_icon_colors_applied",
            "icon_size",
            "show_hidden",
            "folders_first",
            "folder_sizes",
        ],
    ),
    (
        "views",
        &[
            "default_mode",
            "pinned_default",
            "automatic_view",
            "per_folder",
            "default_sort",
            "default_sort_direction",
        ],
    ),
    ("search", &["recursive_default"]),
    ("starred", &["paths"]),
    ("text-tags", &[]),
    ("smart-folders", &["folders"]),
    ("saved-searches", &["searches"]),
    ("custom-actions", &["actions"]),
    ("drawer", &["paths"]),
    ("servers", &["saved"]),
    ("picker", &["apps"]),
    ("navigation", &["terminal"]),
    ("keymap", &["override"]),
    ("favorites", &["paths"]),
    (
        "sidebar",
        &[
            "initialized",
            "collapsed_default_applied",
            "sections",
            "order",
            "places_order",
            "bottom_order",
            "bookmarks",
            "devices",
            "tags",
            "recents",
            "background_color",
            "accent_color",
            "show_clean",
            "show_trash",
            "show_capacity",
            "show_device_bars",
            "aliases",
            "hidden_devices",
            "show_hidden_devices",
            "density",
            "icon_style",
            "show_dividers",
        ],
    ),
    ("icon-overrides", &[]),
    ("layouts", &[]),
];

macro_rules! setting_enum {
    (
        $(#[$meta:meta])*
        $name:ident {
            $( $variant:ident => $text:literal ),+ $(,)?
        }
        default $default:ident
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum $name {
            $( #[serde(rename = $text)] $variant, )+
        }

        impl $name {
            /// Every accepted spelling, in documentation order.
            pub const ALL: &'static [Self] = &[ $( Self::$variant, )+ ];

            /// The TOML spelling.
            pub fn name(self) -> &'static str {
                match self {
                    $( Self::$variant => $text, )+
                }
            }

            /// Case-insensitive parse; `None` for anything else.
            pub fn from_name(value: &str) -> Option<Self> {
                let value = value.trim();
                $( if value.eq_ignore_ascii_case($text) { return Some(Self::$variant); } )+
                None
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::$default
            }
        }

        impl Setting for $name {
            fn parse(value: &str) -> Option<Self> {
                $name::from_name(value)
            }

            fn label(self) -> &'static str {
                $name::name(self)
            }

            fn options() -> String {
                Self::ALL
                    .iter()
                    .map(|choice| choice.label())
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
    };
}

setting_enum! {
    /// UI language (`docs/i18n.md` §2).
    Language { Ar => "ar", En => "en", Es => "es" } default En
}

setting_enum! {
    /// Session restore mode (features §9).
    SessionRestore { Last => "last", Home => "home" } default Last
}

setting_enum! {
    /// Color scheme.
    Theme { System => "system", Mocha => "mocha", DalilGold => "dalil-gold", Latte => "latte", Dracula => "dracula", Nord => "nord", TokyoNight => "tokyo-night", RosePine => "rose-pine", Gruvbox => "gruvbox", Dark => "dark", DarkGray => "dark_gray", Light => "light", YaruDark => "yaru-dark", YaruLight => "yaru-light", Frappe => "frappe", Macchiato => "macchiato", RosePineMoon => "rose-pine-moon", RosePineDawn => "rose-pine-dawn", SolarizedDark => "solarized-dark", SolarizedLight => "solarized-light", OneDark => "one-dark", AyuMirage => "ayu-mirage", AyuLight => "ayu-light", MaterialOcean => "material-ocean", Everforest => "everforest", Kanagawa => "kanagawa", Nightfox => "nightfox", Monokai => "monokai", NightOwl => "night-owl", GitHubDark => "github-dark", GitHubLight => "github-light", Synthwave => "synthwave", Cobalt => "cobalt" } default YaruDark
}

setting_enum! {
    /// Embedded folder-icon artwork style (folder icon library).
    FolderIconStyle { Classic => "classic", Yaru => "yaru", Outline => "outline", Rounded => "rounded", Minimal => "minimal", Crescent => "crescent", Star => "star", Heart => "heart", Code => "code", Music => "music", Photo => "photo", Lock => "lock", Gem => "gem" } default Yaru
}

setting_enum! {
    /// View for new panes (the config spelling: `icons`, not the model's `grid`).
    DefaultView { Details => "details", List => "list", Icons => "icons", Columns => "columns", Photos => "photos", Videos => "videos", Automatic => "automatic" } default Icons
}

setting_enum! {
    /// Sort key for new panes.
    SortKey { Name => "name", Size => "size", Type => "type", Modified => "modified" } default Name
}

setting_enum! {
    /// Sort direction for new panes.
    SortDirection { Asc => "asc", Desc => "desc" } default Asc
}

/// Enums that can be read from a TOML string with a fallback to their default.
trait Setting: Default + Copy {
    fn parse(value: &str) -> Option<Self>;
    fn label(self) -> &'static str;
    fn options() -> String;
}

/// `[general]`
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Language,
    pub session_restore: SessionRestore,
}

setting_enum! {
    FolderSizes { Off => "off", Manual => "manual", Smart => "smart" } default Smart
}

/// `[appearance]`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: Theme,
    /// Optional custom accent hex color (`#RRGGBB`), or `None` for the theme default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    /// Optional background tint hex color (`#RRGGBB`), or `None` for no tint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_tint: Option<String>,
    /// Sidebar color (`#RRGGBB`), or `None` for the mode default
    /// (near-black in dark mode, light gray in light mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_color: Option<String>,
    /// Optional path to a background image rendered softly behind the window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_image: Option<String>,
    /// Built-in premium dark backdrop for the file area (`ubuntu-black`
    /// by default; `none` keeps the plain theme background).
    #[serde(default = "default_backdrop")]
    pub backdrop: String,
    /// How much the backdrop is dimmed, in percent (0 = as drawn,
    /// 100 = pure black). Keeps folders and names fully clear.
    #[serde(default = "default_backdrop_darkness")]
    pub backdrop_darkness: u8,
    /// Auto-rotate the backdrop every N minutes; 0 = fixed backdrop.
    #[serde(default)]
    pub backdrop_rotate_minutes: u32,
    /// Optional user folder of backdrop images (their own pictures, read
    /// locally, never bundled). When set, rotation cycles these images
    /// and the current one is kept in `background_image`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_folder: Option<String>,
    /// Window background opacity in percent ([`OPACITY_MIN`]..=[`OPACITY_MAX`]).
    pub opacity: u8,
    /// Glass translucency of surfaces/menus in percent (0..=100), semantically
    /// separate from window `opacity`: glass fades surface fills and adds a
    /// wash, opacity fades the whole window backdrop. 100 = solid glass.
    pub glass: u8,
    /// All-folders color (`#RRGGBB`), or `None` for classic Dalil gold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_color: Option<String>,
    /// Per-folder color overrides: absolute path -> `#RRGGBB`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folder_colors: BTreeMap<String, String>,
    /// Folder icon style for all folders (embedded library).
    pub folder_icon_style: FolderIconStyle,
    /// Per-folder icon style overrides: absolute path -> style name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folder_icon_styles: BTreeMap<String, String>,
    /// Show the Dalil crescent on folder icons (the app/dock icon always keeps it).
    pub folder_crescent: bool,
    /// One-time migration: the Ubuntu Files (Yaru dark) look became the
    /// default in 0.6.23; existing configs adopt it once, then the user's
    /// own choices in Settings win again.
    #[serde(default)]
    pub ubuntu_default_applied: bool,
    /// One-time migration (0.6.24): sidebar icons return to their
    /// distinct per-kind colors (Rainbow). The 0.6.23 Ubuntu default
    /// made every sidebar icon orange through the accent/monochrome
    /// styles; only file-area folders stay Ubuntu orange. Applied
    /// once to existing configs, then Settings choices win again.
    #[serde(default)]
    pub sidebar_icon_colors_applied: bool,
    pub icon_size: u16,
    pub show_hidden: bool,
    pub folder_sizes: FolderSizes,
    pub folders_first: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            accent: None,
            background_tint: None,
            sidebar_color: None,
            background_image: None,
            backdrop: default_backdrop(),
            backdrop_darkness: default_backdrop_darkness(),
            backdrop_rotate_minutes: 0,
            backdrop_folder: None,
            opacity: OPACITY_MAX,
            glass: 100,
            folder_color: None,
            folder_colors: BTreeMap::new(),
            folder_icon_style: FolderIconStyle::default(),
            folder_icon_styles: BTreeMap::new(),
            folder_crescent: false,
            ubuntu_default_applied: true,
            sidebar_icon_colors_applied: true,
            icon_size: DEFAULT_ICON_SIZE,
            show_hidden: false,
            folder_sizes: FolderSizes::default(),
            folders_first: true,
        }
    }
}

/// `[views]`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Views {
    pub default_mode: DefaultView,
    /// «عرض افتراضي» pinned by right-clicking a view icon: applies to every
    /// folder and tab, clears per-folder choices, persisted on disk.
    pub pinned_default: bool,
    /// Automatic view by folder content when nothing is pinned/chosen.
    pub automatic_view: bool,
    /// Per-folder view choices: absolute path -> view.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub per_folder: BTreeMap<String, DefaultView>,
    pub default_sort: SortKey,
    pub default_sort_direction: SortDirection,
}

impl Default for Views {
    fn default() -> Self {
        Self {
            default_mode: DefaultView::default(),
            pinned_default: false,
            automatic_view: true,
            per_folder: BTreeMap::new(),
            default_sort: SortKey::default(),
            default_sort_direction: SortDirection::default(),
        }
    }
}

/// `[search]`
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Search {
    pub recursive_default: bool,
}

/// `[navigation]`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Navigation {
    pub terminal: String,
}

impl Default for Navigation {
    fn default() -> Self {
        Self {
            terminal: TERMINAL_AUTO.to_owned(),
        }
    }
}

impl Navigation {
    /// The configured terminal command, or `None` when auto-detection should run.
    pub fn terminal_command(&self) -> Option<&str> {
        let command = self.terminal.trim();
        (!command.is_empty() && !command.eq_ignore_ascii_case(TERMINAL_AUTO)).then_some(command)
    }
}

/// `[keymap]`
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keymap {
    /// Action → chord overrides (`docs/shortcuts.md`).
    #[serde(rename = "override")]
    pub overrides: BTreeMap<String, String>,
}

/// `[smart-folders]`
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmartFolders {
    pub folders: Vec<crate::easy::SmartFolder>,
}

/// `[saved-searches]`
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSearches {
    pub searches: Vec<crate::easy::SavedSearch>,
}

/// `[drawer]` persisted drawer items.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DrawerPaths {
    pub paths: Vec<PathBuf>,
}

/// The complete user configuration: exactly the keys of features §10.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `[favorites]` pinned sidebar folders (stored in `config.toml`).
    pub favorites: Favorites,
    /// `[sidebar]` user-defined collapsible folder sections (stored in `config.toml`).
    pub sidebar: SidebarConfig,
    /// `[icon-overrides]` per-target custom sidebar icon file names.
    #[serde(rename = "icon-overrides")]
    pub icon_overrides: IconOverrides,
    /// `[[layouts]]` named multi-pane layouts.
    pub layouts: Vec<SavedLayout>,
    /// `[starred]` starred files and folders.
    pub starred: crate::easy::Starred,
    /// `[text-tags]` free-text tags by path.
    #[serde(rename = "text-tags")]
    pub text_tags: crate::easy::TextTags,
    /// `[[smart-folders.folders]]` saved smart-folder queries.
    #[serde(rename = "smart-folders")]
    pub smart_folders: SmartFolders,
    /// `[[saved-searches.searches]]` saved advanced searches.
    #[serde(rename = "saved-searches")]
    pub saved_searches: SavedSearches,
    /// `[[custom-actions.actions]]` user context-menu actions (phase B2).
    #[serde(rename = "custom-actions")]
    pub custom_actions: crate::medium::CustomActions,
    /// `[drawer]` drawer item paths, persisted across restarts (phase B2).
    pub drawer: DrawerPaths,
    /// `[[servers.saved]]` saved Connect-to-Server addresses (phase B3;
    /// passwords are never stored, GVfs/Keyring own them).
    pub servers: crate::hard::SavedServers,
    /// `[picker] apps` programs that get Dalil's picker (phase B3).
    pub picker: crate::hard::PickerApps,
    pub general: General,
    pub appearance: Appearance,
    pub views: Views,
    pub search: Search,
    pub navigation: Navigation,
    pub keymap: Keymap,
}

impl Config {
    /// Read every known key from a TOML document.
    ///
    /// Unknown keys are ignored here (the caller keeps the document for the next save).
    /// Broken values are reported and replaced by their defaults; out-of-range numbers
    /// are clamped. This never fails.
    pub fn from_document(document: &Table) -> (Self, Vec<Issue>) {
        let mut issues = Vec::new();
        let mut config = Self::default();

        let general = section(document, "general", &mut issues);
        config.general.language =
            take_setting(general, "language", "general.language", &mut issues);
        config.general.session_restore = take_setting(
            general,
            "session_restore",
            "general.session_restore",
            &mut issues,
        );

        let appearance = section(document, "appearance", &mut issues);
        config.appearance.theme =
            take_setting(appearance, "theme", "appearance.theme", &mut issues);
        config.appearance.accent =
            take_string(appearance, "accent", "appearance.accent", &mut issues)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
        config.appearance.background_tint = take_string(
            appearance,
            "background_tint",
            "appearance.background_tint",
            &mut issues,
        )
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
        config.appearance.background_image = take_string(
            appearance,
            "background_image",
            "appearance.background_image",
            &mut issues,
        )
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
        config.appearance.backdrop =
            take_string(appearance, "backdrop", "appearance.backdrop", &mut issues)
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(default_backdrop);
        config.appearance.backdrop_darkness = take_percent(
            appearance,
            "backdrop_darkness",
            "appearance.backdrop_darkness",
            default_backdrop_darkness(),
            &mut issues,
        );
        config.appearance.backdrop_rotate_minutes =
            match appearance.and_then(|table| table.get("backdrop_rotate_minutes")) {
                Some(Value::Integer(v)) => (*v).clamp(0, 10080) as u32,
                _ => 0,
            };
        config.appearance.backdrop_folder = take_string(
            appearance,
            "backdrop_folder",
            "appearance.backdrop_folder",
            &mut issues,
        )
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
        config.appearance.opacity = take_opacity(appearance, &mut issues);
        config.appearance.glass =
            take_percent(appearance, "glass", "appearance.glass", 100, &mut issues);
        config.appearance.folder_color = take_string(
            appearance,
            "folder_color",
            "appearance.folder_color",
            &mut issues,
        )
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
        config.appearance.folder_colors = take_string_map(
            appearance,
            "folder_colors",
            "appearance.folder_colors",
            &mut issues,
        );
        config.appearance.folder_icon_style = take_setting(
            appearance,
            "folder_icon_style",
            "appearance.folder_icon_style",
            &mut issues,
        );
        config.appearance.folder_icon_styles = take_string_map(
            appearance,
            "folder_icon_styles",
            "appearance.folder_icon_styles",
            &mut issues,
        );
        config.appearance.folder_crescent = take_bool(
            appearance,
            "folder_crescent",
            "appearance.folder_crescent",
            false,
            &mut issues,
        );
        config.appearance.icon_size = take_icon_size(appearance, &mut issues);
        config.appearance.folder_sizes = take_setting(
            appearance,
            "folder_sizes",
            "appearance.folder_sizes",
            &mut issues,
        );
        config.appearance.show_hidden = take_bool(
            appearance,
            "show_hidden",
            "appearance.show_hidden",
            false,
            &mut issues,
        );
        config.appearance.folders_first = take_bool(
            appearance,
            "folders_first",
            "appearance.folders_first",
            true,
            &mut issues,
        );

        config.appearance.ubuntu_default_applied = take_bool(
            appearance,
            "ubuntu_default_applied",
            "appearance.ubuntu_default_applied",
            false,
            &mut issues,
        );
        config.appearance.sidebar_icon_colors_applied = take_bool(
            appearance,
            "sidebar_icon_colors_applied",
            "appearance.sidebar_icon_colors_applied",
            false,
            &mut issues,
        );
        let sidebar_icon_colors_migration = !config.appearance.sidebar_icon_colors_applied;
        if sidebar_icon_colors_migration {
            config.appearance.sidebar_icon_colors_applied = true;
        }
        let ubuntu_migration = !config.appearance.ubuntu_default_applied;
        if ubuntu_migration {
            // 0.6.23: Ubuntu Files (Yaru dark) is the default look —
            // orange folders, dark file area, gray sidebar, Icons view.
            // Apply once to existing configs; every theme/style choice
            // stays available in Settings afterwards.
            config.appearance.ubuntu_default_applied = true;
            config.appearance.theme = Theme::YaruDark;
            config.appearance.accent = None;
            config.appearance.background_tint = None;
            config.appearance.sidebar_color = None;
            config.appearance.background_image = None;
            config.appearance.backdrop = default_backdrop();
            config.appearance.backdrop_darkness = default_backdrop_darkness();
            config.appearance.backdrop_rotate_minutes = 0;
            config.appearance.folder_color = None;
            config.appearance.folder_icon_style = FolderIconStyle::Yaru;
            config.appearance.folder_crescent = false;
        }

        let views = section(document, "views", &mut issues);
        config.views.default_mode =
            take_setting(views, "default_mode", "views.default_mode", &mut issues);
        config.views.pinned_default = take_bool(
            views,
            "pinned_default",
            "views.pinned_default",
            false,
            &mut issues,
        );
        config.views.automatic_view = take_bool(
            views,
            "automatic_view",
            "views.automatic_view",
            true,
            &mut issues,
        );
        config.views.per_folder = take_view_map(views, &mut issues);
        config.views.default_sort =
            take_setting(views, "default_sort", "views.default_sort", &mut issues);
        config.views.default_sort_direction = take_setting(
            views,
            "default_sort_direction",
            "views.default_sort_direction",
            &mut issues,
        );
        if ubuntu_migration {
            config.views.default_mode = DefaultView::Icons;
        }

        let search = section(document, "search", &mut issues);
        config.search.recursive_default = take_bool(
            search,
            "recursive_default",
            "search.recursive_default",
            false,
            &mut issues,
        );

        let navigation = section(document, "navigation", &mut issues);
        config.navigation.terminal =
            take_string(navigation, "terminal", "navigation.terminal", &mut issues)
                .unwrap_or_else(|| TERMINAL_AUTO.to_owned());

        let keymap = section(document, "keymap", &mut issues);
        config.keymap.overrides = take_keymap(keymap, &mut issues);

        let favorites = section(document, "favorites", &mut issues);
        config.favorites = take_favorites(favorites, &mut issues);

        let sidebar = section(document, "sidebar", &mut issues);
        config.sidebar = take_sidebar(sidebar, &mut issues);
        if sidebar_icon_colors_migration {
            config.sidebar.icon_style = SidebarIconStyle::Rainbow;
        }

        let icon_overrides = section(document, "icon-overrides", &mut issues);
        config.icon_overrides = take_icon_overrides(icon_overrides, &mut issues);

        config.layouts = take_layouts(document, &mut issues);

        let starred = section(document, "starred", &mut issues);
        if let Some(Value::Array(items)) = starred.and_then(|t| t.get("paths")) {
            config.starred.paths = items
                .iter()
                .filter_map(|v| v.as_str().map(PathBuf::from))
                .collect();
        }
        if let Some(table) = section(document, "text-tags", &mut issues) {
            for (path, value) in table {
                if let Value::Array(items) = value {
                    let tags: Vec<String> = items
                        .iter()
                        .filter_map(|v| v.as_str().and_then(crate::easy::normalize_tag))
                        .collect();
                    if !tags.is_empty() {
                        config.text_tags.by_path.insert(path.clone(), tags);
                    }
                }
            }
        }
        config.smart_folders.folders = take_smart_list(document, "smart-folders", "folders");
        config.saved_searches.searches = take_smart_list(document, "saved-searches", "searches");
        config.custom_actions.actions = take_custom_actions(document);
        config.servers.saved = take_saved_servers(document);
        if let Some(apps) = section(document, "picker", &mut issues)
            .and_then(|t| t.get("apps"))
            .and_then(Value::as_array)
        {
            config.picker.apps = apps
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
        }
        if let Some(Value::Array(items)) =
            section(document, "drawer", &mut issues).and_then(|t| t.get("paths"))
        {
            config.drawer.paths = items
                .iter()
                .filter_map(|v| v.as_str().map(PathBuf::from))
                .collect();
        }

        warn_unknown_keys(document, &mut issues);

        (config, issues)
    }

    /// The full TOML document for this configuration (all known keys).
    pub fn to_document(&self) -> Result<Table, toml::ser::Error> {
        Table::try_from(self)
    }

    /// Clamp values that can be fixed programmatically, reporting each fix.
    pub fn validate(&mut self) -> Vec<Issue> {
        let mut issues = Vec::new();
        if !(ICON_SIZE_MIN..=ICON_SIZE_MAX).contains(&self.appearance.icon_size) {
            let clamped = self
                .appearance
                .icon_size
                .clamp(ICON_SIZE_MIN, ICON_SIZE_MAX);
            issues.push(Issue::warning(
                "appearance.icon_size",
                format!(
                    "{} is outside {ICON_SIZE_MIN}..={ICON_SIZE_MAX}; using {clamped}",
                    self.appearance.icon_size
                ),
            ));
            self.appearance.icon_size = clamped;
        }
        issues
    }
}

fn section<'a>(document: &'a Table, name: &str, issues: &mut Vec<Issue>) -> Option<&'a Table> {
    match document.get(name) {
        None => None,
        Some(Value::Table(table)) => Some(table),
        Some(other) => {
            issues.push(Issue::warning(
                name,
                format!(
                    "expected a table, found {}; using defaults",
                    describe(other)
                ),
            ));
            None
        }
    }
}

fn describe(value: &Value) -> &'static str {
    match value {
        Value::String(_) => "a string",
        Value::Integer(_) => "an integer",
        Value::Float(_) => "a float",
        Value::Boolean(_) => "a boolean",
        Value::Datetime(_) => "a datetime",
        Value::Array(_) => "an array",
        Value::Table(_) => "a table",
    }
}

fn take_bool(
    section: Option<&Table>,
    key: &str,
    path: &str,
    default: bool,
    issues: &mut Vec<Issue>,
) -> bool {
    match section.and_then(|table| table.get(key)) {
        None => default,
        Some(Value::Boolean(value)) => *value,
        Some(other) => {
            issues.push(Issue::warning(
                path,
                format!("expected a boolean, found {}", describe(other)),
            ));
            default
        }
    }
}

fn take_string(
    section: Option<&Table>,
    key: &str,
    path: &str,
    issues: &mut Vec<Issue>,
) -> Option<String> {
    match section.and_then(|table| table.get(key)) {
        None => None,
        Some(Value::String(value)) => Some(value.clone()),
        Some(other) => {
            issues.push(Issue::warning(
                path,
                format!("expected a string, found {}", describe(other)),
            ));
            None
        }
    }
}

fn take_setting<T: Setting>(
    section: Option<&Table>,
    key: &str,
    path: &str,
    issues: &mut Vec<Issue>,
) -> T {
    let Some(text) = take_string(section, key, path, issues) else {
        return T::default();
    };
    match T::parse(&text) {
        Some(value) => value,
        None => {
            let default = T::default();
            issues.push(Issue::warning(
                path,
                format!(
                    "unknown value `{text}` (expected {}); using `{}`",
                    T::options(),
                    default.label()
                ),
            ));
            default
        }
    }
}

fn take_percent(
    section: Option<&Table>,
    key: &str,
    path: &str,
    default: u8,
    issues: &mut Vec<Issue>,
) -> u8 {
    match section.and_then(|table| table.get(key)) {
        None => default,
        Some(Value::Integer(v)) => {
            let clamped = (*v).clamp(0, 100) as u8;
            if i64::from(clamped) != *v {
                issues.push(Issue::warning(
                    path,
                    format!("{v} is outside 0..=100; using {clamped}"),
                ));
            }
            clamped
        }
        Some(other) => {
            issues.push(Issue::warning(
                path,
                format!("expected an integer, found {}", describe(other)),
            ));
            default
        }
    }
}

fn take_string_map(
    section: Option<&Table>,
    key: &str,
    path: &str,
    issues: &mut Vec<Issue>,
) -> BTreeMap<String, String> {
    match section.and_then(|table| table.get(key)) {
        None => BTreeMap::new(),
        Some(Value::Table(table)) => table
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
            .collect(),
        Some(other) => {
            issues.push(Issue::warning(
                path,
                format!("expected a table, found {}", describe(other)),
            ));
            BTreeMap::new()
        }
    }
}

fn take_view_map(
    section: Option<&Table>,
    issues: &mut Vec<Issue>,
) -> BTreeMap<String, DefaultView> {
    let mut out = BTreeMap::new();
    if let Some(Value::Table(table)) = section.and_then(|t| t.get("per_folder")) {
        for (path, value) in table {
            match value.as_str().and_then(DefaultView::from_name) {
                Some(view) => {
                    out.insert(path.clone(), view);
                }
                None => issues.push(Issue::warning(
                    "views.per_folder",
                    format!("ignoring unknown view for `{path}`"),
                )),
            }
        }
    }
    out
}

fn take_smart_list(
    document: &Table,
    section_name: &str,
    key: &str,
) -> Vec<crate::easy::SmartFolder> {
    let Some(Value::Table(section)) = document.get(section_name) else {
        return Vec::new();
    };
    let Some(Value::Array(items)) = section.get(key) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let table = item.as_table()?;
            Some(crate::easy::SmartFolder {
                name: table.get("name")?.as_str()?.to_owned(),
                query: table.get("query")?.as_str()?.to_owned(),
                root: table
                    .get("root")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            })
        })
        .collect()
}

fn take_custom_actions(document: &Table) -> Vec<crate::medium::CustomAction> {
    let Some(Value::Table(section)) = document.get("custom-actions") else {
        return Vec::new();
    };
    let Some(Value::Array(items)) = section.get("actions") else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let table = item.as_table()?;
            Some(crate::medium::CustomAction {
                name: table.get("name")?.as_str()?.to_owned(),
                command: table.get("command")?.as_str()?.to_owned(),
                extensions: table
                    .get("extensions")
                    .and_then(Value::as_array)
                    .map(|values| {
                        values
                            .iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default(),
                folders: table
                    .get("folders")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                files: table.get("files").and_then(Value::as_bool).unwrap_or(true),
            })
        })
        .collect()
}

fn take_saved_servers(document: &Table) -> Vec<crate::hard::SavedServer> {
    let Some(Value::Table(section)) = document.get("servers") else {
        return Vec::new();
    };
    let Some(Value::Array(items)) = section.get("saved") else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let table = item.as_table()?;
            let uri = table.get("uri")?.as_str()?;
            // Normalize on load too: a hand-edited password never survives.
            let address = crate::hard::parse_remote_address(uri).ok()?;
            Some(crate::hard::SavedServer {
                name: table
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                uri: address.uri,
            })
        })
        .collect()
}

fn take_opacity(section: Option<&Table>, issues: &mut Vec<Issue>) -> u8 {
    match section.and_then(|table| table.get("opacity")) {
        None => OPACITY_MAX,
        Some(Value::Integer(percent)) => {
            let clamped = (*percent).clamp(i64::from(OPACITY_MIN), i64::from(OPACITY_MAX)) as u8;
            if i64::from(clamped) != *percent {
                issues.push(Issue::warning(
                    "appearance.opacity",
                    format!("{percent} is outside {OPACITY_MIN}..={OPACITY_MAX}; using {clamped}"),
                ));
            }
            clamped
        }
        Some(other) => {
            issues.push(Issue::warning(
                "appearance.opacity",
                format!("expected an integer, found {}", describe(other)),
            ));
            OPACITY_MAX
        }
    }
}

fn take_icon_size(section: Option<&Table>, issues: &mut Vec<Issue>) -> u16 {
    match section.and_then(|table| table.get("icon_size")) {
        None => DEFAULT_ICON_SIZE,
        Some(Value::Integer(size)) => {
            let clamped = (*size).clamp(i64::from(ICON_SIZE_MIN), i64::from(ICON_SIZE_MAX)) as u16;
            if i64::from(clamped) != *size {
                issues.push(Issue::warning(
                    "appearance.icon_size",
                    format!("{size} is outside {ICON_SIZE_MIN}..={ICON_SIZE_MAX}; using {clamped}"),
                ));
            }
            clamped
        }
        Some(other) => {
            issues.push(Issue::warning(
                "appearance.icon_size",
                format!("expected an integer, found {}", describe(other)),
            ));
            DEFAULT_ICON_SIZE
        }
    }
}

fn take_favorites(section: Option<&Table>, issues: &mut Vec<Issue>) -> Favorites {
    match section.and_then(|table| table.get("paths")) {
        None => Favorites::default(),
        Some(Value::Array(items)) => {
            let mut paths = Vec::new();
            let mut dropped = 0u32;
            for item in items {
                match item.as_str() {
                    Some(text) => paths.push(PathBuf::from(text)),
                    None => dropped += 1,
                }
            }
            let favorites = Favorites::from_paths(paths);
            if dropped > 0 {
                issues.push(Issue::warning(
                    "favorites.paths",
                    format!("ignoring {dropped} non-string favorite path(s); expected strings"),
                ));
            }
            favorites
        }
        Some(other) => {
            issues.push(Issue::warning(
                "favorites.paths",
                format!(
                    "expected an array of strings, found {}; using none",
                    describe(other)
                ),
            ));
            Favorites::default()
        }
    }
}

fn take_builtin_sidebar_section(
    parent: Option<&Table>,
    key: &str,
    default_hidden: bool,
    issues: &mut Vec<Issue>,
) -> BuiltinSectionConfig {
    let default_cfg = if default_hidden {
        BuiltinSectionConfig::default_hidden()
    } else {
        BuiltinSectionConfig::default()
    };
    let Some(value) = parent.and_then(|table| table.get(key)) else {
        return default_cfg;
    };
    let Some(table) = value.as_table() else {
        issues.push(Issue::warning(
            format!("sidebar.{key}"),
            format!(
                "expected a table, found {}; using defaults",
                describe(value)
            ),
        ));
        return default_cfg;
    };
    let prefix = format!("sidebar.{key}");
    let hidden = take_bool(
        Some(table),
        "hidden",
        &format!("{prefix}.hidden"),
        default_hidden,
        issues,
    );
    let collapsed = take_bool(
        Some(table),
        "collapsed",
        &format!("{prefix}.collapsed"),
        true,
        issues,
    );
    let icon = normalize_icon_id(
        take_string(Some(table), "icon", &format!("{prefix}.icon"), issues).as_deref(),
    );
    let color = normalize_hex_color(
        take_string(Some(table), "color", &format!("{prefix}.color"), issues).as_deref(),
    );
    BuiltinSectionConfig {
        hidden,
        collapsed,
        icon,
        color,
    }
}

fn take_sidebar(section: Option<&Table>, issues: &mut Vec<Issue>) -> SidebarConfig {
    let initialized = take_bool(section, "initialized", "sidebar.initialized", false, issues);
    let collapsed_default_applied = take_bool(
        section,
        "collapsed_default_applied",
        "sidebar.collapsed_default_applied",
        false,
        issues,
    );
    let bookmarks = take_builtin_sidebar_section(section, "bookmarks", false, issues);
    let devices = take_builtin_sidebar_section(section, "devices", false, issues);
    let tags = take_builtin_sidebar_section(section, "tags", true, issues);
    let recents = take_builtin_sidebar_section(section, "recents", true, issues);
    let bottom_order = match section.and_then(|table| table.get("bottom_order")) {
        None => None,
        Some(Value::Array(list)) => Some(
            list.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
        ),
        Some(other) => {
            issues.push(Issue::warning(
                "sidebar.bottom_order",
                format!(
                    "expected an array of strings, found {}; using default",
                    describe(other)
                ),
            ));
            None
        }
    };
    let show_clean = take_bool(section, "show_clean", "sidebar.show_clean", true, issues);
    let show_trash = take_bool(section, "show_trash", "sidebar.show_trash", true, issues);
    let show_capacity = take_bool(
        section,
        "show_capacity",
        "sidebar.show_capacity",
        true,
        issues,
    );
    let show_device_bars = take_bool(
        section,
        "show_device_bars",
        "sidebar.show_device_bars",
        true,
        issues,
    );
    let show_hidden_devices = take_bool(
        section,
        "show_hidden_devices",
        "sidebar.show_hidden_devices",
        false,
        issues,
    );
    let show_dividers = take_bool(
        section,
        "show_dividers",
        "sidebar.show_dividers",
        false,
        issues,
    );
    let density = match take_string(section, "density", "sidebar.density", issues) {
        None => SidebarDensity::default(),
        Some(text) => match SidebarDensity::from_name(&text) {
            Some(mode) => mode,
            None => {
                issues.push(Issue::warning(
                    "sidebar.density",
                    format!(
                        "unknown value `{text}` (expected normal, compact, icons_only); using `normal`"
                    ),
                ));
                SidebarDensity::default()
            }
        },
    };
    let icon_style = match take_string(section, "icon_style", "sidebar.icon_style", issues) {
        None => SidebarIconStyle::default(),
        Some(text) => match SidebarIconStyle::from_name(&text) {
            Some(style) => style,
            None => {
                issues.push(Issue::warning(
                    "sidebar.icon_style",
                    format!(
                        "unknown value `{text}` (expected classic, symbols, outline, filled, rounded, minimal, crescent); using `classic`"
                    ),
                ));
                SidebarIconStyle::default()
            }
        },
    };
    let mut aliases = BTreeMap::new();
    match section.and_then(|table| table.get("aliases")) {
        None => {}
        Some(Value::Table(table)) => {
            for (raw_path, value) in table {
                let Some(label) = value.as_str() else {
                    issues.push(Issue::warning(
                        format!("sidebar.aliases.{raw_path}"),
                        format!("expected a string alias, found {}", describe(value)),
                    ));
                    continue;
                };
                let label = label.trim();
                if label.is_empty() {
                    continue;
                }
                if let Some(normalized) = normalize_absolute(std::path::Path::new(raw_path)) {
                    aliases.insert(normalized.to_string_lossy().into_owned(), label.to_owned());
                }
            }
        }
        Some(other) => {
            issues.push(Issue::warning(
                "sidebar.aliases",
                format!("expected a table, found {}; using none", describe(other)),
            ));
        }
    }
    let mut hidden_devices = Vec::new();
    match section.and_then(|table| table.get("hidden_devices")) {
        None => {}
        Some(Value::Array(list)) => {
            let mut dropped = 0u32;
            for entry in list {
                match entry.as_str() {
                    Some(text) => {
                        let key = text.trim();
                        if !key.is_empty() && !hidden_devices.iter().any(|item| item == key) {
                            hidden_devices.push(key.to_owned());
                        }
                    }
                    None => dropped += 1,
                }
            }
            if dropped > 0 {
                issues.push(Issue::warning(
                    "sidebar.hidden_devices",
                    format!("ignoring {dropped} non-string device key(s); expected strings"),
                ));
            }
        }
        Some(other) => {
            issues.push(Issue::warning(
                "sidebar.hidden_devices",
                format!(
                    "expected an array of strings, found {}; using none",
                    describe(other)
                ),
            ));
        }
    }
    let background_color = normalize_hex_color(
        take_string(
            section,
            "background_color",
            "sidebar.background_color",
            issues,
        )
        .as_deref(),
    );
    let accent_color = normalize_hex_color(
        take_string(section, "accent_color", "sidebar.accent_color", issues).as_deref(),
    );
    let order = match section.and_then(|table| table.get("order")) {
        None => Vec::new(),
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        Some(other) => {
            issues.push(Issue::warning(
                "sidebar.order",
                format!(
                    "expected an array of strings, found {}; using default order",
                    describe(other)
                ),
            ));
            Vec::new()
        }
    };

    let places_order = match section.and_then(|table| table.get("places_order")) {
        None => Vec::new(),
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        Some(_) => Vec::new(),
    };

    let mut raw = Vec::new();
    match section.and_then(|table| table.get("sections")) {
        None => {}
        Some(Value::Array(items)) => {
            for (index, item) in items.iter().enumerate() {
                let Some(table) = item.as_table() else {
                    issues.push(Issue::warning(
                        format!("sidebar.sections[{index}]"),
                        format!("expected a table, found {}; skipping", describe(item)),
                    ));
                    continue;
                };
                let path_prefix = format!("sidebar.sections[{index}]");
                let id = take_string(Some(table), "id", &format!("{path_prefix}.id"), issues)
                    .unwrap_or_default();
                let name = take_string(Some(table), "name", &format!("{path_prefix}.name"), issues)
                    .unwrap_or_default();
                if name.trim().is_empty() {
                    issues.push(Issue::warning(
                        format!("{path_prefix}.name"),
                        "section name is empty; skipping",
                    ));
                    continue;
                }
                let icon = take_string(Some(table), "icon", &format!("{path_prefix}.icon"), issues);
                let color = normalize_hex_color(
                    take_string(
                        Some(table),
                        "color",
                        &format!("{path_prefix}.color"),
                        issues,
                    )
                    .as_deref(),
                );
                let hidden = take_bool(
                    Some(table),
                    "hidden",
                    &format!("{path_prefix}.hidden"),
                    false,
                    issues,
                );
                let collapsed = take_bool(
                    Some(table),
                    "collapsed",
                    &format!("{path_prefix}.collapsed"),
                    true,
                    issues,
                );
                let paths = match table.get("paths") {
                    None => Vec::new(),
                    Some(Value::Array(list)) => {
                        let mut out = Vec::new();
                        let mut dropped = 0u32;
                        for entry in list {
                            match entry.as_str() {
                                Some(text) => out.push(PathBuf::from(text)),
                                None => dropped += 1,
                            }
                        }
                        if dropped > 0 {
                            issues.push(Issue::warning(
                                format!("{path_prefix}.paths"),
                                format!("ignoring {dropped} non-string path(s); expected strings"),
                            ));
                        }
                        out
                    }
                    Some(other) => {
                        issues.push(Issue::warning(
                            format!("{path_prefix}.paths"),
                            format!(
                                "expected an array of strings, found {}; using none",
                                describe(other)
                            ),
                        ));
                        Vec::new()
                    }
                };
                raw.push(SidebarSectionConfig {
                    id,
                    name,
                    icon,
                    color,
                    hidden,
                    collapsed,
                    paths,
                });
            }
        }
        Some(other) => {
            issues.push(Issue::warning(
                "sidebar.sections",
                format!(
                    "expected an array of tables, found {}; using none",
                    describe(other)
                ),
            ));
        }
    }

    let mut cfg = SidebarConfig::from_sections(raw);
    cfg.initialized = initialized;
    cfg.collapsed_default_applied = collapsed_default_applied;
    cfg.order = order;
    cfg.places_order = places_order;
    cfg.bottom_order = bottom_order;
    cfg.bookmarks = bookmarks;
    cfg.devices = devices;
    cfg.tags = tags;
    cfg.recents = recents;
    cfg.background_color = background_color;
    cfg.accent_color = accent_color;
    cfg.show_clean = show_clean;
    cfg.show_trash = show_trash;
    cfg.show_capacity = show_capacity;
    cfg.show_device_bars = show_device_bars;
    cfg.aliases = aliases;
    cfg.hidden_devices = hidden_devices;
    cfg.show_hidden_devices = show_hidden_devices;
    cfg.density = density;
    cfg.icon_style = icon_style;
    cfg.show_dividers = show_dividers;
    cfg
}

fn take_icon_overrides(section: Option<&Table>, issues: &mut Vec<Issue>) -> IconOverrides {
    let Some(table) = section else {
        return IconOverrides::default();
    };
    let mut pairs = Vec::new();
    for (key, value) in table {
        match value.as_str() {
            Some(file) => pairs.push((key.clone(), file.to_owned())),
            None => issues.push(Issue::warning(
                format!("icon-overrides.{key}"),
                format!("expected a string file name, found {}", describe(value)),
            )),
        }
    }
    let overrides = IconOverrides::from_entries(pairs);
    for (key, value) in table {
        let Some(file) = value.as_str() else { continue };
        if !overrides.contains(key) {
            issues.push(Issue::warning(
                format!("icon-overrides.{key}"),
                format!("ignoring `{file}`: not a plain file name"),
            ));
        }
    }
    overrides
}

fn take_keymap(section: Option<&Table>, issues: &mut Vec<Issue>) -> BTreeMap<String, String> {
    let Some(value) = section.and_then(|table| table.get("override")) else {
        return BTreeMap::new();
    };
    let Some(table) = value.as_table() else {
        issues.push(Issue::warning(
            "keymap.override",
            format!("expected a table, found {}", describe(value)),
        ));
        return BTreeMap::new();
    };
    let mut overrides = BTreeMap::new();
    for (action, chord) in table {
        match chord.as_str() {
            Some(chord) => {
                overrides.insert(action.clone(), chord.to_owned());
            }
            None => issues.push(Issue::warning(
                format!("keymap.override.{action}"),
                format!("expected a string chord, found {}", describe(chord)),
            )),
        }
    }
    overrides
}

fn take_layouts(document: &Table, issues: &mut Vec<Issue>) -> Vec<SavedLayout> {
    let Some(value) = document.get("layouts") else {
        return Vec::new();
    };
    let Some(items) = value.as_array() else {
        issues.push(Issue::warning(
            "layouts",
            format!(
                "expected an array of tables, found {}; using none",
                describe(value)
            ),
        ));
        return Vec::new();
    };
    let mut layouts = Vec::new();
    for (index, item) in items.iter().enumerate() {
        match item.clone().try_into::<SavedLayout>() {
            Ok(layout) => {
                let name = layout.name.trim().to_owned();
                if name.is_empty() {
                    issues.push(Issue::warning(
                        format!("layouts[{index}].name"),
                        "ignoring saved layout with empty name",
                    ));
                    continue;
                }
                match layout.root.sanitized() {
                    Some(root) => layouts.push(SavedLayout { name, root }),
                    None => issues.push(Issue::warning(
                        format!("layouts[{index}].root"),
                        "ignoring saved layout exceeding pane or nesting limits",
                    )),
                }
            }
            Err(error) => issues.push(Issue::warning(
                format!("layouts[{index}]"),
                format!("ignoring invalid saved layout: {error}"),
            )),
        }
    }
    layouts
}

/// Report keys outside the features §10 schema. They stay in the document (the save
/// merges known keys only), so this is a warning, never a startup failure.
fn warn_unknown_keys(document: &Table, issues: &mut Vec<Issue>) {
    for (section, value) in document {
        let known = KNOWN_KEYS
            .iter()
            .find(|(name, _)| *name == section.as_str())
            .map(|(_, keys)| *keys);
        let Some(known) = known else {
            issues.push(Issue::warning(
                section,
                "unknown key; ignored (kept on save)",
            ));
            continue;
        };
        let Some(table) = value.as_table() else {
            continue; // already reported as "expected a table"
        };
        for key in table.keys() {
            if section == "icon-overrides" || section == "text-tags" {
                continue; // target keys are user data, not schema keys
            }
            if section == "keymap" && key == "override" {
                continue; // action names are user data, not schema keys
            }
            if !known.contains(&key.as_str()) {
                issues.push(Issue::warning(
                    format!("{section}.{key}"),
                    "unknown key; ignored (kept on save)",
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Severity;

    fn parse(source: &str) -> (Config, Vec<Issue>) {
        let document: Table = source.parse().expect("test TOML must be valid");
        Config::from_document(&document)
    }

    #[test]
    fn sidebar_collapsed_default_applied_is_a_known_key() {
        let (config, issues) = parse("[sidebar]\ncollapsed_default_applied = true\n");
        assert!(issues.is_empty(), "no unknown-key warning: {issues:?}");
        assert!(config.sidebar.collapsed_default_applied);
    }

    #[test]
    fn folder_size_modes_roundtrip() {
        assert_eq!(parse("").0.appearance.folder_sizes, FolderSizes::Smart);
        for mode in FolderSizes::ALL {
            let (config, issues) =
                parse(&format!("[appearance]\nfolder_sizes = '{}'", mode.name()));
            assert!(issues.is_empty());
            assert_eq!(config.appearance.folder_sizes, *mode);
            assert_eq!(parse(&toml::to_string(&config).unwrap()).0, config);
        }
    }

    #[test]
    fn window_opacity_defaults_clamps_and_roundtrips() {
        assert_eq!(parse("").0.appearance.opacity, OPACITY_MAX);
        for (source, expected, warns) in [
            ("85", 85, false),
            ("40", 40, false),
            ("100", 100, false),
            ("0", OPACITY_MIN, true),
            ("-5", OPACITY_MIN, true),
            ("250", OPACITY_MAX, true),
            ("0.5", OPACITY_MAX, true),
            ("'half'", OPACITY_MAX, true),
        ] {
            let (config, issues) = parse(&format!("[appearance]\nopacity = {source}"));
            assert_eq!(config.appearance.opacity, expected, "{source}");
            assert_eq!(!issues.is_empty(), warns, "{source}");
            assert_eq!(parse(&toml::to_string(&config).unwrap()).0, config);
        }
    }

    #[test]
    fn easy_group_config_roundtrips_on_disk() {
        let source = r##"
[general]
language = "ar"
[appearance]
theme = "dalil-gold"
ubuntu_default_applied = true
glass = 70
folder_color = "#89B4FA"
[appearance.folder_colors]
"/home/u/Projects" = "#A6E3A1"
[views]
default_mode = "icons"
pinned_default = true
automatic_view = false
[views.per_folder]
"/home/u/Pictures" = "photos"
[starred]
paths = ["/home/u/a.pdf", "/home/u/Projects"]
[text-tags]
"/home/u/a.pdf" = ["work", "urgent"]
[[smart-folders.folders]]
name = "Work PDFs"
query = "ext:pdf tag:work"
root = "/home/u"
[[saved-searches.searches]]
name = "Big"
query = "size:>10mb"
root = "/home/u"
"##;
        let (config, issues) = parse(source);
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(config.general.language, Language::Ar);
        assert_eq!(config.appearance.theme, Theme::DalilGold);
        assert_eq!(config.appearance.glass, 70);
        assert_eq!(config.appearance.folder_colors.len(), 1);
        assert!(config.views.pinned_default);
        assert_eq!(config.views.per_folder.len(), 1);
        assert_eq!(config.starred.paths.len(), 2);
        assert_eq!(config.text_tags.all_tags(), vec!["urgent", "work"]);
        assert_eq!(config.smart_folders.folders[0].name, "Work PDFs");
        assert_eq!(config.saved_searches.searches[0].query, "size:>10mb");
        // Full TOML round-trip: survives a restart / power-off.
        assert_eq!(parse(&toml::to_string(&config).unwrap()).0, config);
        for theme in Theme::ALL {
            let (config, issues) = parse(&format!(
                "[appearance]\ntheme = '{}'\nubuntu_default_applied = true",
                theme.name()
            ));
            assert!(issues.is_empty(), "{}", theme.name());
            assert_eq!(config.appearance.theme, *theme);
        }
    }

    #[test]
    fn defaults_match_the_settings_table() {
        let config = Config::default();
        assert_eq!(config.general.language, Language::En);
        assert_eq!(config.general.session_restore, SessionRestore::Last);
        assert_eq!(config.appearance.theme, Theme::YaruDark);
        assert_eq!(config.appearance.icon_size, 64);
        assert!(!config.appearance.show_hidden);
        assert!(config.appearance.folders_first);
        assert_eq!(config.views.default_mode, DefaultView::Icons);
        assert_eq!(config.views.default_sort, SortKey::Name);
        assert_eq!(config.views.default_sort_direction, SortDirection::Asc);
        assert!(!config.search.recursive_default);
        assert_eq!(config.navigation.terminal, "auto");
        assert_eq!(config.navigation.terminal_command(), None);
        assert!(config.keymap.overrides.is_empty());
    }

    #[test]
    fn ubuntu_files_default_migrates_existing_config_once() {
        // Pre-0.6.23 config: old look choices adopt Ubuntu Files once.
        let (config, issues) = parse(
            "[appearance]\ntheme = \"mocha\"\nfolder_icon_style = \"classic\"\nfolder_crescent = true\nicon_size = 80\n[views]\ndefault_mode = \"details\"\n",
        );
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(config.appearance.theme, Theme::YaruDark);
        assert_eq!(config.appearance.folder_icon_style, FolderIconStyle::Yaru);
        assert!(!config.appearance.folder_crescent);
        assert_eq!(config.appearance.icon_size, 80);
        assert_eq!(config.views.default_mode, DefaultView::Icons);
        assert!(config.appearance.ubuntu_default_applied);
        // After the migration the user's own choices win again.
        let (config, _) = parse(
            "[appearance]\ntheme = \"mocha\"\nubuntu_default_applied = true\n[views]\ndefault_mode = \"details\"\n",
        );
        assert_eq!(config.appearance.theme, Theme::Mocha);
        assert_eq!(config.views.default_mode, DefaultView::Details);
    }

    #[test]
    fn sidebar_icon_colors_migrate_existing_config_once() {
        // 0.6.23 config with a monochrome sidebar style: icons return
        // to distinct per-kind colors once (0.6.24).
        let (config, issues) = parse(
            "[appearance]\nubuntu_default_applied = true\n[sidebar]\nicon_style = \"sunset\"\n",
        );
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(config.sidebar.icon_style, SidebarIconStyle::Rainbow);
        assert!(config.appearance.sidebar_icon_colors_applied);
        // After the migration the user's own choice wins again.
        let (config, _) = parse(
            "[appearance]\nubuntu_default_applied = true\nsidebar_icon_colors_applied = true\n[sidebar]\nicon_style = \"sunset\"\n",
        );
        assert_eq!(config.sidebar.icon_style, SidebarIconStyle::Sunset);
        // New configs default to the distinct colors.
        assert_eq!(
            Config::default().sidebar.icon_style,
            SidebarIconStyle::Rainbow
        );
    }

    #[test]
    fn defaults_roundtrip_through_toml() {
        let config = Config::default();
        let document = config.to_document().unwrap();
        let text = toml::to_string_pretty(&document).unwrap();
        let reparsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(reparsed, config);

        let (from_document, issues) = Config::from_document(&document);
        assert_eq!(from_document, config);
        assert!(issues.is_empty());
    }

    #[test]
    fn partial_file_keeps_defaults() {
        let (config, issues) = parse("[general]\nlanguage = \"es\"\n");
        assert_eq!(config.general.language, Language::Es);
        assert_eq!(config.general.session_restore, SessionRestore::Last);
        assert_eq!(config.appearance.icon_size, 64);
        assert!(issues.is_empty());
    }

    #[test]
    fn icon_size_is_clamped() {
        let (config, issues) = parse("[appearance]\nicon_size = 9999\n");
        assert_eq!(config.appearance.icon_size, 256);
        assert_eq!(issues.len(), 1);

        let (config, issues) = parse("[appearance]\nicon_size = 4\n");
        assert_eq!(config.appearance.icon_size, 16);
        assert_eq!(issues.len(), 1);

        let (config, issues) = parse("[appearance]\nicon_size = \"big\"\n");
        assert_eq!(config.appearance.icon_size, 64);
        assert_eq!(issues.len(), 1);
    }

    #[test]
    fn invalid_enums_fall_back_to_defaults() {
        let (config, issues) = parse(
            "[general]\nlanguage = \"fr\"\n[appearance]\ntheme = \"neon\"\n[views]\ndefault_mode = 3\n",
        );
        assert_eq!(config.general.language, Language::En);
        assert_eq!(config.appearance.theme, Theme::YaruDark);
        assert_eq!(config.views.default_mode, DefaultView::Icons);
        assert_eq!(issues.len(), 3);
    }

    #[test]
    fn enums_accept_any_case() {
        let (config, issues) = parse(
            "[general]\nlanguage = \"ES\"\n[appearance]\ntheme = \"Light\"\nubuntu_default_applied = true\n",
        );
        assert_eq!(config.general.language, Language::Es);
        assert_eq!(config.appearance.theme, Theme::Light);
        assert!(issues.is_empty());
    }

    #[test]
    fn unknown_keys_warn_but_do_not_fail() {
        let (config, issues) = parse(
            "[general]\nlanguage = \"es\"\nhand_written = 1\n[custom]\nx = 2\n[keymap.override]\n\"app.quit\" = \"ctrl+q\"\n",
        );
        assert_eq!(config.general.language, Language::Es);
        assert_eq!(issues.len(), 2);
        assert!(
            issues
                .iter()
                .all(|issue| issue.severity == Severity::Warning)
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.key.as_deref() == Some("general.hand_written"))
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.key.as_deref() == Some("custom"))
        );
    }

    #[test]
    fn negative_icon_size_is_clamped() {
        let (config, issues) = parse("[appearance]\nicon_size = -5\n");
        assert_eq!(config.appearance.icon_size, 16);
        assert_eq!(issues.len(), 1);
    }

    fn normalized_path(raw: &str) -> PathBuf {
        crate::config::favorites::normalize_absolute(std::path::Path::new(raw)).unwrap()
    }

    #[test]
    fn favorites_parse_dedup_and_drop_relative_paths() {
        let root = if cfg!(windows) { "C:/tmp" } else { "/tmp" };
        let a = format!("{root}/a");
        let b = format!("{root}/b");
        let (config, issues) = parse(&format!(
            "[favorites]\npaths = [\"{a}\", \"{a}\", \"rel\", \"{b}\"]\n"
        ));
        assert_eq!(
            config.favorites.paths(),
            [normalized_path(&a), normalized_path(&b)]
        );
        assert!(issues.is_empty());
    }

    #[test]
    fn favorites_with_wrong_types_fall_back_to_none() {
        let (config, issues) = parse("[favorites]\npaths = 3\n");
        assert!(config.favorites.paths().is_empty());
        assert_eq!(issues.len(), 1);

        let root = if cfg!(windows) { "C:/tmp" } else { "/tmp" };
        let a = format!("{root}/a");
        let (config, issues) = parse(&format!("[favorites]\npaths = [\"{a}\", 7]\n"));
        assert_eq!(config.favorites.paths(), [normalized_path(&a)]);
        assert_eq!(issues.len(), 1);
    }

    #[test]
    fn booleans_with_wrong_type_keep_default() {
        let (config, issues) = parse("[appearance]\nfolders_first = \"yes\"\nshow_hidden = 1\n");
        assert!(config.appearance.folders_first);
        assert!(!config.appearance.show_hidden);
        assert_eq!(issues.len(), 2);
    }

    #[test]
    fn keymap_override_parses_and_skips_bad_chords() {
        let (config, issues) =
            parse("[keymap.override]\n\"app.quit\" = \"ctrl+q\"\n\"app.open\" = 7\n");
        assert_eq!(config.keymap.overrides.len(), 1);
        assert_eq!(
            config.keymap.overrides.get("app.quit").map(String::as_str),
            Some("ctrl+q")
        );
        assert_eq!(issues.len(), 1);
    }

    #[test]
    fn terminal_auto_means_detect() {
        assert_eq!(Navigation::default().terminal_command(), None);
        let navigation = Navigation {
            terminal: "konsole --workdir %d".to_owned(),
        };
        assert_eq!(navigation.terminal_command(), Some("konsole --workdir %d"));
    }

    #[test]
    fn validate_clamps_programmatic_values() {
        let mut config = Config::default();
        config.appearance.icon_size = 1000;
        let issues = config.validate();
        assert_eq!(config.appearance.icon_size, 256);
        assert_eq!(issues.len(), 1);
        assert!(config.validate().is_empty());
    }

    #[test]
    fn icon_overrides_parse_flat_section_and_drop_path_like_values() {
        let (config, issues) = parse(
            "[icon-overrides]\n\"path:/tmp/a\" = \"one.png\"\n\"uuid:U1\" = \"two.png\"\n\"bad\" = \"../x.png\"\n",
        );
        assert_eq!(config.icon_overrides.len(), 2);
        assert_eq!(config.icon_overrides.get("path:/tmp/a"), Some("one.png"));
        assert_eq!(config.icon_overrides.get("uuid:U1"), Some("two.png"));
        assert_eq!(
            issues.len(),
            1,
            "the path-like value is reported: {issues:?}"
        );
    }

    #[test]
    fn icon_overrides_survive_a_document_round_trip() {
        let mut config = Config::default();
        config
            .icon_overrides
            .set("mount:/run/media/me/USB", "hash.png");
        let document = config.to_document().expect("serializes");
        let section = document
            .get("icon-overrides")
            .and_then(|value| value.as_table())
            .expect("flat section");
        assert_eq!(
            section
                .get("mount:/run/media/me/USB")
                .and_then(|value| value.as_str()),
            Some("hash.png")
        );
        let (parsed, issues) = Config::from_document(&document);
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(parsed.icon_overrides, config.icon_overrides);
    }

    #[test]
    fn saved_layouts_roundtrip_through_toml() {
        use crate::config::SavedLayoutNode;
        use crate::model::SplitAxis;

        let mut config = Config::default();
        config.layouts.push(SavedLayout {
            name: "Dev 3-pane".to_owned(),
            root: SavedLayoutNode::Split {
                axis: SplitAxis::Horizontal,
                ratio: 0.45,
                first: Box::new(SavedLayoutNode::Leaf {
                    path: PathBuf::from("/tmp/src"),
                }),
                second: Box::new(SavedLayoutNode::Split {
                    axis: SplitAxis::Vertical,
                    ratio: 0.6,
                    first: Box::new(SavedLayoutNode::Leaf {
                        path: PathBuf::from("/tmp/tests"),
                    }),
                    second: Box::new(SavedLayoutNode::Leaf {
                        path: PathBuf::from("/tmp/docs"),
                    }),
                }),
            },
        });
        config.layouts.push(SavedLayout {
            name: "Quad".to_owned(),
            root: SavedLayoutNode::Split {
                axis: SplitAxis::Vertical,
                ratio: 0.5,
                first: Box::new(SavedLayoutNode::Split {
                    axis: SplitAxis::Horizontal,
                    ratio: 0.5,
                    first: Box::new(SavedLayoutNode::Leaf {
                        path: PathBuf::from("/tmp/a"),
                    }),
                    second: Box::new(SavedLayoutNode::Leaf {
                        path: PathBuf::from("/tmp/b"),
                    }),
                }),
                second: Box::new(SavedLayoutNode::Split {
                    axis: SplitAxis::Horizontal,
                    ratio: 0.5,
                    first: Box::new(SavedLayoutNode::Leaf {
                        path: PathBuf::from("/tmp/c"),
                    }),
                    second: Box::new(SavedLayoutNode::Leaf {
                        path: PathBuf::from("/tmp/d"),
                    }),
                }),
            },
        });

        let document = config.to_document().expect("serializes");
        let text = toml::to_string_pretty(&document).expect("toml");
        let (parsed, issues) = parse(&text);
        assert!(issues.is_empty(), "issues: {issues:?}");
        assert_eq!(parsed.layouts, config.layouts);
    }

    #[test]
    fn invalid_saved_layouts_warn_and_are_skipped() {
        let (config, issues) = parse("layouts = 42\n");
        assert!(config.layouts.is_empty());
        assert_eq!(issues.len(), 1);

        let (config, issues) = parse(
            r#"
[[layouts]]
name = "   "
[layouts.root]
type = "leaf"
path = "/tmp"

[[layouts]]
name = "Valid"
[layouts.root]
type = "leaf"
path = "/tmp/ok"
"#,
        );
        assert_eq!(config.layouts.len(), 1);
        assert_eq!(config.layouts[0].name, "Valid");
        assert_eq!(issues.len(), 1);
    }

    #[test]
    fn sidebar_sections_roundtrip_and_warn_on_bad_entries() {
        let root = if cfg!(windows) { "C:/tmp" } else { "/tmp" };
        let work = format!("{root}/work");
        let (config, issues) = parse(&format!(
            "[sidebar]\ninitialized = true\n\n[[sidebar.sections]]\nid = \"s1\"\nname = \"Work\"\nicon = \"briefcase\"\ncollapsed = true\npaths = [\"{work}\", \"rel\"]\n\n[[sidebar.sections]]\nname = \"  \"\npaths = []\n"
        ));
        assert!(config.sidebar.initialized);
        assert_eq!(config.sidebar.sections().len(), 1);
        let section = &config.sidebar.sections()[0];
        assert_eq!(section.id, "s1");
        assert_eq!(section.name, "Work");
        assert_eq!(section.icon.as_deref(), Some("briefcase"));
        assert!(section.collapsed);
        assert_eq!(section.paths, [normalized_path(&work)]);
        assert_eq!(issues.len(), 1, "empty name warns: {issues:?}");

        let document = config.to_document().expect("serializes");
        let (parsed, issues) = Config::from_document(&document);
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(parsed.sidebar, config.sidebar);
    }

    #[test]
    fn sidebar_customization_roundtrip_and_opt_in_defaults() {
        let (defaults, issues) = parse("");
        assert!(issues.is_empty(), "{issues:?}");
        assert!(defaults.sidebar.show_clean);
        assert!(defaults.sidebar.show_trash);
        assert!(defaults.sidebar.show_capacity);
        assert!(defaults.sidebar.show_device_bars);
        assert!(!defaults.sidebar.show_hidden_devices);
        assert!(!defaults.sidebar.show_dividers);
        assert_eq!(defaults.sidebar.density, SidebarDensity::Normal);
        assert!(defaults.sidebar.tags.hidden);
        assert!(defaults.sidebar.recents.hidden);
        assert!(defaults.sidebar.aliases.is_empty());
        assert!(defaults.sidebar.hidden_devices.is_empty());

        let root = if cfg!(windows) { "C:/tmp" } else { "/tmp" };
        let folder = format!("{root}/work");
        let (config, issues) = parse(&format!(
            r##"
[sidebar]
show_clean = false
show_trash = false
show_capacity = false
show_device_bars = false
show_hidden_devices = true
show_dividers = true
density = "icons_only"
hidden_devices = ["UUID-1", "UUID-1", "  /mnt/data  "]

[sidebar.tags]
hidden = false
icon = "tag"
color = "#ff5500"

[sidebar.recents]
hidden = false
collapsed = true

[sidebar.aliases]
"{folder}" = "  Client Work  "
"##
        ));
        assert!(issues.is_empty(), "{issues:?}");
        assert!(!config.sidebar.show_clean);
        assert!(!config.sidebar.show_trash);
        assert!(!config.sidebar.show_capacity);
        assert!(!config.sidebar.show_device_bars);
        assert!(config.sidebar.show_hidden_devices);
        assert!(config.sidebar.show_dividers);
        assert_eq!(config.sidebar.density, SidebarDensity::IconsOnly);
        assert_eq!(config.sidebar.hidden_devices, ["UUID-1", "/mnt/data"]);
        assert!(!config.sidebar.tags.hidden);
        assert_eq!(config.sidebar.tags.color.as_deref(), Some("#FF5500"));
        assert!(!config.sidebar.recents.hidden);
        assert!(config.sidebar.recents.collapsed);
        assert_eq!(
            config.sidebar.alias_for(std::path::Path::new(&folder)),
            Some("Client Work")
        );

        let document = config.to_document().expect("serializes");
        let text = toml::to_string_pretty(&document).expect("toml");
        let (parsed, issues) = parse(&text);
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(parsed.sidebar, config.sidebar);
    }
}
