//! Settings and Shortcuts window with separated sidebar tabs and interactive HSV color wheels.
//!
//! Draft changes stay local until the atomic configuration write succeeds.

use std::sync::OnceLock;

use super::*;
use dalil_core::config::{
    Appearance as AppearanceConfig, Config, ICON_SIZE_MAX, ICON_SIZE_MIN, Language, OPACITY_MAX,
    OPACITY_MIN, Theme,
};
use rune::{Phase, Pixels, SurfaceFit};

/// Active tab inside the Settings window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    General,
    Colors,
    Files,
    Shortcuts,
    Updates,
}

/// Sub-tab inside Appearance, so theme, folders, background and colors
/// each get their own premium page instead of one long scroll.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppearanceTab {
    #[default]
    Theme,
    Folders,
    Background,
    Colors,
}

#[derive(Clone, Debug)]
pub enum Panel {
    Settings {
        config: Box<Config>,
        tab: SettingsTab,
        appearance_tab: AppearanceTab,
    },
    Shortcuts,
    Saving(Box<AppearanceConfig>),
}

impl Panel {
    pub fn preview_theme(&self) -> Option<theme::ThemeMode> {
        match self {
            Self::Settings { config, .. } => Some(config.appearance.theme.into()),
            Self::Saving(a) => Some(a.theme.into()),
            Self::Shortcuts => None,
        }
    }

    pub fn preview_appearance(&self) -> Option<&AppearanceConfig> {
        match self {
            Self::Settings { config, .. } => Some(&config.appearance),
            Self::Saving(a) => Some(a),
            Self::Shortcuts => None,
        }
    }
}

/// Sizes the icon-size option steps through (config range 16..=256).
const ICON_SIZE_PRESETS: [u16; 9] = [16, 24, 32, 48, 64, 96, 128, 192, 256];

fn icon_size_up(current: u16) -> u16 {
    ICON_SIZE_PRESETS
        .iter()
        .copied()
        .find(|&v| v > current)
        .unwrap_or(ICON_SIZE_MAX)
}

fn icon_size_down(current: u16) -> u16 {
    ICON_SIZE_PRESETS
        .iter()
        .rev()
        .copied()
        .find(|&v| v < current)
        .unwrap_or(ICON_SIZE_MIN)
}

/// Generates a crisp 240×240 anti-aliased hue/saturation color wheel image once.
fn color_wheel_pixels() -> &'static Pixels {
    static WHEEL: OnceLock<Pixels> = OnceLock::new();
    WHEEL.get_or_init(|| {
        const SIZE: u32 = 240;
        let center = (SIZE as f32 - 1.0) * 0.5;
        let radius = SIZE as f32 * 0.5 - 2.0;
        let mut rgba = vec![0u8; (SIZE * SIZE * 4) as usize];
        for y in 0..SIZE {
            for x in 0..SIZE {
                let dx = x as f32 - center;
                let dy = y as f32 - center;
                let dist = (dx * dx + dy * dy).sqrt();
                let alpha = ((radius + 1.0 - dist).clamp(0.0, 1.5) / 1.5 * 255.0).round() as u8;
                if alpha == 0 {
                    continue;
                }
                let sat = (dist / radius).clamp(0.0, 1.0);
                let hue = dy.atan2(dx).to_degrees().rem_euclid(360.0);
                let lightness = 0.94 - sat * 0.40;
                let c = theme::hsl_to_rgb(hue, sat, lightness);
                let idx = ((y * SIZE + x) * 4) as usize;
                rgba[idx] = c.r;
                rgba[idx + 1] = c.g;
                rgba[idx + 2] = c.b;
                rgba[idx + 3] = alpha;
            }
        }
        Pixels::from_rgba(SIZE, SIZE, rgba)
    })
}

/// Converts a local point `(x, y)` inside a wheel of diameter `size` into a `theme::Color`.
fn color_from_wheel_point(x: f32, y: f32, size: f32, dark_tint: bool) -> theme::Color {
    let center = size * 0.5;
    let radius = (size * 0.5 - 2.0).max(1.0);
    let dx = x - center;
    let dy = y - center;
    let dist = (dx * dx + dy * dy).sqrt();
    let sat = (dist / radius).clamp(0.0, 1.0);
    let hue = dy.atan2(dx).to_degrees().rem_euclid(360.0);
    let lightness = if dark_tint {
        0.55 - sat * 0.22
    } else {
        0.92 - sat * 0.38
    };
    theme::hsl_to_rgb(hue, sat, lightness)
}

/// Converts a `theme::Color` back to `(x, y)` inside a wheel of diameter `size`.
fn wheel_point_for_color(color: theme::Color, size: f32) -> (f32, f32) {
    let (h, s, _l) = theme::rgb_to_hsl(color);
    let center = size * 0.5;
    let radius = (size * 0.5 - 4.0).max(1.0);
    let rad = h.to_radians();
    let r = s.clamp(0.0, 1.0) * radius;
    (center + rad.cos() * r, center + rad.sin() * r)
}

pub fn open(s: &mut AppState, settings: bool) {
    let panel = if !settings {
        Panel::Shortcuts
    } else if s.saving.is_some() {
        return;
    } else {
        let mut config = s
            .config
            .as_ref()
            .map(|f| f.config().clone())
            .unwrap_or_default();
        config.general.language = match i18n::current() {
            i18n::Locale::Ar => Language::Ar,
            i18n::Locale::Es => Language::Es,
            i18n::Locale::En => Language::En,
        };
        let initial_accent = config.appearance.accent.clone().unwrap_or_default();
        let initial_tint = config
            .appearance
            .background_tint
            .clone()
            .unwrap_or_default();
        s.accent_hex_edit = rune::TextEdit::new(initial_accent);
        s.tint_hex_edit = rune::TextEdit::new(initial_tint);
        Panel::Settings {
            config: Box::new(config),
            tab: SettingsTab::General,
            appearance_tab: AppearanceTab::default(),
        }
    };
    s.shell.overlays.preferences = Some(panel);
}

fn save(s: &mut AppState, tx: &mut Tx) {
    let Some(Panel::Settings { config: draft, .. }) = &s.shell.overlays.preferences else {
        return;
    };
    let Some(mut file) = s.config.clone() else {
        s.push_toast(ToastLevel::Error, t("settings.unavailable"));
        return;
    };
    let appearance = Box::new(draft.appearance.clone());
    file.set((**draft).clone());
    match rune::task::spawn_reply("save-settings", s.wake.clone(), move || {
        file.save().map_err(|e| e.to_string())?;
        Ok(file)
    }) {
        Ok(job) => {
            s.saving = Some(job);
            if s.shell.overlays.window.visible {
                tx.close_window()
            }
            s.shell.overlays.preferences = Some(Panel::Saving(appearance));
        }
        Err(error) => s.push_toast(ToastLevel::Error, error.to_string()),
    }
}

pub fn settle(s: &mut AppState) -> bool {
    let Some(result) = s.saving.as_mut().and_then(|job| job.take()) else {
        return false;
    };
    s.saving = None;
    if matches!(s.shell.overlays.preferences, Some(Panel::Saving(_))) {
        s.shell.overlays.preferences = None;
    }
    match result.unwrap_or_else(|e| Err(e.to_string())) {
        Err(error) => s.push_toast(ToastLevel::Error, error),
        Ok(file) => {
            let config = file.config();
            i18n::init(Some(config.general.language.name()));
            s.set_icon_size(config.appearance.icon_size);
            s.recursive_search = config.search.recursive_default;
            let hidden = config.appearance.show_hidden;
            s.config = Some(file);
            crate::poll::apply_theme(s);
            let appearance = s.appearance();
            for files in s.files.values_mut() {
                files.set_appearance(appearance);
            }
            s.shell.localize_sidebar();
            if hidden != s.show_hidden {
                s.set_show_hidden(hidden);
            } else {
                s.sync_shell();
            }
            s.push_toast(ToastLevel::Success, t("settings.saved"));
        }
    }
    true
}

fn pick_sidebar_icon_style(s: &mut AppState, index: usize) {
    let style = dalil_core::config::sidebar::SidebarIconStyle::ALL
        .get(index)
        .copied()
        .unwrap_or_default();
    if let Some(Panel::Settings { config: d, .. }) = &mut s.shell.overlays.preferences {
        d.sidebar.icon_style = style;
    }
    // Applies immediately and is saved right away, not only on Save.
    super::sidebar_sections::set_icon_style(s, style);
}

fn pick_language(s: &mut AppState, index: usize) {
    if let Some(Panel::Settings { config: d, .. }) = &mut s.shell.overlays.preferences {
        d.general.language = match index {
            1 => Language::Ar,
            2 => Language::Es,
            _ => Language::En,
        };
    }
}

const THEME_CHOICES: [Theme; 33] = [
    Theme::System,
    Theme::Mocha,
    Theme::DalilGold,
    Theme::Latte,
    Theme::Dracula,
    Theme::Nord,
    Theme::TokyoNight,
    Theme::RosePine,
    Theme::Gruvbox,
    Theme::Dark,
    Theme::DarkGray,
    Theme::Light,
    Theme::YaruDark,
    Theme::YaruLight,
    Theme::Frappe,
    Theme::Macchiato,
    Theme::RosePineMoon,
    Theme::RosePineDawn,
    Theme::SolarizedDark,
    Theme::SolarizedLight,
    Theme::OneDark,
    Theme::AyuMirage,
    Theme::AyuLight,
    Theme::MaterialOcean,
    Theme::Everforest,
    Theme::Kanagawa,
    Theme::Nightfox,
    Theme::Monokai,
    Theme::NightOwl,
    Theme::GitHubDark,
    Theme::GitHubLight,
    Theme::Synthwave,
    Theme::Cobalt,
];

fn theme_labels() -> Vec<String> {
    vec![
        t("settings.theme.system"),
        "Mocha".into(),
        "Dalil Gold".into(),
        "Latte".into(),
        "Dracula".into(),
        "Nord".into(),
        "Tokyo Night".into(),
        "Rosé Pine".into(),
        "Gruvbox".into(),
        t("settings.theme.dark"),
        t("settings.theme.dark_gray"),
        t("settings.theme.light"),
        "Yaru Dark (Ubuntu)".into(),
        "Yaru Light (Ubuntu)".into(),
        "Catppuccin Frappé".into(),
        "Catppuccin Macchiato".into(),
        "Rosé Pine Moon".into(),
        "Rosé Pine Dawn".into(),
        "Solarized Dark".into(),
        "Solarized Light".into(),
        "One Dark".into(),
        "Ayu Mirage".into(),
        "Ayu Light".into(),
        "Material Ocean".into(),
        "Everforest".into(),
        "Kanagawa".into(),
        "Nightfox".into(),
        "Monokai".into(),
        "Night Owl".into(),
        "GitHub Dark".into(),
        "GitHub Light".into(),
        "Synthwave '84".into(),
        "Cobalt2".into(),
    ]
}

fn pick_theme_choice(s: &mut AppState, index: usize) {
    if let Some(Panel::Settings { config: d, .. }) = &mut s.shell.overlays.preferences {
        d.appearance.theme = THEME_CHOICES[index.min(THEME_CHOICES.len() - 1)];
    }
}

fn theme_index(theme: Theme) -> usize {
    THEME_CHOICES.iter().position(|t| *t == theme).unwrap_or(0)
}

/// Dark / Light / System, front and center in Settings (not buried in
/// the theme list). Picking one selects the matching Yaru pair member;
/// named themes stay available in the Theme select below.
fn appearance_mode_index(theme: Theme) -> usize {
    match theme {
        Theme::System => 2,
        Theme::Latte
        | Theme::Light
        | Theme::YaruLight
        | Theme::RosePineDawn
        | Theme::SolarizedLight
        | Theme::AyuLight
        | Theme::GitHubLight => 1,
        _ => 0,
    }
}

fn pick_appearance_mode(s: &mut AppState, index: usize) {
    if let Some(Panel::Settings { config: d, .. }) = &mut s.shell.overlays.preferences {
        d.appearance.theme = match index {
            1 => Theme::YaruLight,
            2 => Theme::System,
            _ => Theme::YaruDark,
        };
    }
    crate::poll::apply_theme(s);
}

/// Sidebar color presets: dark and light, colorful beyond gray.
/// `None` (Default) is near-black #191919 in dark mode and light gray
/// in light mode.
pub(super) const SIDEBAR_COLOR_PRESETS: [(&str, &str); 16] = [
    ("Near Black", "#191919"),
    ("Charcoal", "#262626"),
    ("Navy", "#16233F"),
    ("Indigo", "#25224A"),
    ("Plum", "#35203E"),
    ("Forest", "#17352A"),
    ("Teal", "#123A3A"),
    ("Burgundy", "#3D1E28"),
    ("Bronze", "#3A2C1C"),
    ("Slate", "#2B3440"),
    ("Light Gray", "#F0F0F0"),
    ("Warm Sand", "#F3EAD8"),
    ("Sky", "#DCEEFF"),
    ("Mint", "#DFF5E8"),
    ("Rose", "#FBE3EC"),
    ("Lavender", "#E9E4FF"),
];

fn pick_backdrop_image(s: &mut AppState, tx: &mut Tx) {
    let directory = s.home.clone();
    let options = rune::FileDialogOptions {
        title: t("settings.colors.background_image"),
        directory,
        ..Default::default()
    }
    .filter(
        t("dialog.icon.filter"),
        &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tiff"],
    );
    tx.open_file(options, |s: &mut AppState, result, _tx| match result {
        Ok(Some(path)) => {
            if let Some(Panel::Settings { config: d, .. }) = &mut s.shell.overlays.preferences {
                d.appearance.background_image = Some(path.to_string_lossy().into_owned());
            }
        }
        Ok(None) => {}
        Err(error) => s.push_toast(ToastLevel::Error, error.to_string()),
    });
}

fn pick_backdrop_folder(s: &mut AppState, tx: &mut Tx) {
    let options = rune::FileDialogOptions {
        title: t("settings.backdrop.folder"),
        directory: s.home.clone(),
        ..Default::default()
    };
    tx.open_folder(options, |s: &mut AppState, result, _tx| match result {
        Ok(Some(path)) => {
            let images = crate::backdrops::folder_images(&path.to_string_lossy());
            if let Some(Panel::Settings { config: d, .. }) = &mut s.shell.overlays.preferences {
                d.appearance.backdrop_folder = Some(path.to_string_lossy().into_owned());
                if let Some(first) = images.first() {
                    d.appearance.background_image = Some(first.to_string_lossy().into_owned());
                }
            }
            crate::poll::apply_theme(s);
        }
        Ok(None) => {}
        Err(error) => s.push_toast(ToastLevel::Error, error.to_string()),
    });
}

pub fn switch_tab(s: &mut AppState, next: SettingsTab) {
    s.shell.overlays.window.choice.close();
    if let Some(Panel::Settings { tab, .. }) = &mut s.shell.overlays.preferences {
        *tab = next;
    }
}

pub fn switch_appearance_tab(s: &mut AppState, next: AppearanceTab) {
    s.shell.overlays.window.choice.close();
    if let Some(Panel::Settings { appearance_tab, .. }) = &mut s.shell.overlays.preferences {
        *appearance_tab = next;
    }
}

pub fn launch(s: &mut AppState, tx: &mut Tx, settings: bool) {
    if s.shell.overlays.window.visible {
        tx.focus_window("settings");
        return;
    }
    open(s, settings);
    if s.shell.overlays.preferences.is_none() {
        return;
    }
    let window = rune_settings::Window::open(
        s,
        tx,
        &t(if settings {
            "app.settings"
        } else {
            "app.shortcuts"
        }),
        |s| &mut s.shell.overlays.window,
        |s, _| {
            s.shell.overlays.window = Default::default();
            if s.saving.is_none() {
                s.shell.overlays.preferences = None;
            }
        },
        window_view,
    );
    if window.is_some() {
        s.settings_window = window;
    }
}

fn shortcuts_group(look: rune_settings::Look, title: &str) -> El {
    let mut body = look.group(title).key("preferences/shortcuts").py(4.);
    for (key, chord) in [
        ("app.settings", "Ctrl+,"),
        ("panes.split", "F3"),
        ("panes.focus_pane", "Alt+1..4"),
        ("layouts.split_right", "Alt+Shift+→"),
        ("layouts.split_down", "Alt+Shift+↓"),
        ("layouts.close_pane", "Alt+Shift+W"),
        ("layouts.preset.single", "Alt+Shift+U"),
        ("layouts.preset.dual_vertical", "Alt+Shift+V"),
        ("layouts.preset.dual_horizontal", "Alt+Shift+H"),
        ("layouts.preset.three", "Alt+Shift+T"),
        ("layouts.preset.quad", "Alt+Shift+C"),
        ("preview.title", "F11"),
        ("nav.reload", "F5"),
        ("ops.open_terminal", "F4"),
        ("ops.new_folder", "Ctrl+Shift+N"),
        ("ops.new_file", "Ctrl+Alt+N"),
        ("ops.rename", "F2"),
        ("ops.undo", "Ctrl+Z"),
        ("ops.redo", "Ctrl+Shift+Z"),
        ("undo.title", "Ctrl+Alt+Z"),
        ("ops.duplicate", "Ctrl+D"),
        ("ops.copy_path", "Ctrl+Shift+C"),
        ("drawer.add", "Ctrl+Alt+B"),
        ("ops.trash", "Del"),
        ("ops.delete", "Shift+Del"),
        ("view.show_hidden", "Ctrl+H"),
    ] {
        body = body.child(rune_settings::shortcut(
            txt(t(key), TYPE_BODY, look.text),
            mono(chord, TYPE_MONO, look.muted),
        ));
    }
    body
}

/// Interactive color wheel card (wheel + live preview swatch + vertically-centered hex input + reset).
#[allow(clippy::too_many_arguments)]
/// Updater state and options. Unlike the rest of the window these act at once:
/// the updater keeps its own flags next to the executable, outside `config.toml`.
/// `status` is `None` when this copy does not update itself.
fn updates_group(
    look: rune_settings::Look,
    title: &str,
    status: Option<rune_updater::Status>,
    ready: Option<String>,
    idle: bool,
) -> El {
    use rune_updater::{Action, Phase as Update};

    let hint = |key: &str| {
        rune_settings::field().py(8.).child(
            txt(t(key), TYPE_SMALL, look.muted)
                .key("settings-updates/hint")
                .wrap()
                .min_w(0.)
                .grow(1.),
        )
    };
    let group = look.group(title).key("preferences/updates").py(4.);
    let Some(status) = status else {
        return group.child(hint("settings.updates.unmanaged"));
    };

    let message = match (&ready, status.phase) {
        (_, Update::Checking) => t("settings.updates.checking"),
        (_, Update::Error) => t("settings.updates.error"),
        (Some(version), _) => t_args("settings.updates.ready", &[("version", version.clone())]),
        (None, Update::Current) => t("settings.updates.current"),
        (None, _) => t("settings.updates.idle"),
    };
    let button = |key: &'static str, label: &str, enabled: bool| {
        let button = look.button(label, false).key(key);
        if enabled {
            button
        } else {
            button
                .disabled(true)
                .focusable(false)
                .opacity(theme::OPACITY_MUTED)
        }
    };
    let checking = status.phase == Update::Checking;
    let action = if ready.is_some() && !checking {
        button(
            "settings-updates/restart",
            &t("settings.updates.restart"),
            idle,
        )
        .on_press(|s: &mut AppState, tx: &mut Tx| {
            // Checked again here: an operation may have started since the last frame.
            if s.ops.is_empty() && rune_updater::restart() {
                tx.quit();
            }
        })
    } else {
        button(
            "settings-updates/check",
            &t("settings.updates.check"),
            !checking,
        )
        .on_press(move |_: &mut AppState| {
            if !checking {
                rune_updater::request(Action::Check);
            }
        })
    };
    let option = |key: &'static str, on: bool, change: Action| {
        let title = t(key);
        look.row(
            &title,
            rune_settings::toggle(&title, on, look)
                .key(key)
                .on_press(move |_: &mut AppState| rune_updater::request(change)),
        )
    };

    group
        .child(look.row(&message, action).py(6.))
        .child(rune_settings::divider(look.border))
        .child(option(
            "settings.updates.automatic",
            status.automatic,
            Action::Automatic(!status.automatic),
        ))
        .child(rune_settings::divider(look.border))
        .child(option(
            "settings.updates.on_quit",
            status.on_quit,
            Action::OnQuit(!status.on_quit),
        ))
        .child(rune_settings::divider(look.border))
        .child(hint("settings.updates.immediate"))
}

/// Vivid preset colors offered beside every color wheel: one press picks
/// the color, the wheel and hex field keep working for anything else.
pub(super) const COLOR_PRESETS: [(&str, &str); 12] = [
    ("Red", "#EF4444"),
    ("Orange", "#F97316"),
    ("Amber", "#F59E0B"),
    ("Gold", "#EAB308"),
    ("Lime", "#84CC16"),
    ("Green", "#22C55E"),
    ("Teal", "#14B8A6"),
    ("Cyan", "#06B6D4"),
    ("Blue", "#3B82F6"),
    ("Violet", "#8B5CF6"),
    ("Magenta", "#D946EF"),
    ("Pink", "#EC4899"),
];

fn preset_swatches(
    key_prefix: &'static str,
    current: Option<theme::Color>,
    p: &theme::Palette,
    on_pick: impl Fn(&mut AppState, theme::Color) + Copy + 'static,
) -> El {
    let mut row = row()
        .key(format!("{key_prefix}/presets"))
        .gap(6.0)
        .center_y();
    for (name, hex) in COLOR_PRESETS {
        let color = theme::Color::from_hex(hex);
        let selected = current == Some(color);
        row = row.child(
            el().key(format!("{key_prefix}/preset-{name}"))
                .size(22.0, 22.0)
                .radius(theme::RADIUS_PILL)
                .fill(color.ink())
                .border(
                    if selected { 2.5 } else { 1.0 },
                    if selected {
                        p.text_primary.ink()
                    } else {
                        p.border_strong.ink()
                    },
                )
                .focusable(true)
                .role("button")
                .label(name)
                .help(name)
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut AppState, _: &mut Tx| on_pick(s, color)),
        );
    }
    row
}

#[allow(clippy::too_many_arguments)]
fn color_wheel_card(
    key_prefix: &'static str,
    title: String,
    current: Option<theme::Color>,
    fallback: theme::Color,
    edit_value: &rune::TextEdit,
    placeholder: &'static str,
    dark_tint: bool,
    p: &theme::Palette,
    on_pick: impl Fn(&mut AppState, theme::Color) + Copy + 'static,
    on_reset: impl Fn(&mut AppState) + 'static,
    edit_accessor: fn(&mut AppState) -> &mut rune::TextEdit,
    on_submit_hex: fn(&mut AppState, &mut Tx),
) -> El {
    const WHEEL_PX: f32 = 128.0;
    let shown = current.unwrap_or(fallback);
    let (rx, ry) = wheel_point_for_color(shown, WHEEL_PX);

    let wheel = el()
        .key(format!("{key_prefix}/wheel"))
        .size(WHEEL_PX, WHEEL_PX)
        .radius(theme::RADIUS_PILL)
        .pixels_fit(color_wheel_pixels(), SurfaceFit::Fit)
        .on_drag(move |s: &mut AppState, d, _tx| {
            if matches!(d.phase, Phase::Down | Phase::Move) {
                let picked = color_from_wheel_point(d.x, d.y, WHEEL_PX, dark_tint);
                on_pick(s, picked);
            }
        })
        .child(
            el().key(format!("{key_prefix}/reticle"))
                .pin(Some(rx - 7.0), Some(ry - 7.0), None, None)
                .size(14.0, 14.0)
                .radius(theme::RADIUS_PILL)
                .fill(shown.ink())
                .border(2.0, rune::Color::WHITE)
                .a11y_hidden(),
        );

    let hex_field = row()
        .w(98.0)
        .h(28.0)
        .px(8.0)
        .center_y()
        .radius(theme::RADIUS_SM)
        .fill(p.surface_inset.ink())
        .border(1.0, p.border.ink())
        .child(
            rune::text_input(edit_value, TYPE_MONO.rune())
                .key(format!("{key_prefix}/hex"))
                .label(title.clone())
                .single_line()
                .w_full()
                .h(18.0)
                .pt(1.0)
                .color(p.text_primary.ink())
                .placeholder(placeholder, p.text_muted.ink())
                .on_edit(edit_accessor)
                .on_submit(on_submit_hex),
        );

    let preview_dot = el()
        .size(22.0, 22.0)
        .radius(theme::RADIUS_PILL)
        .fill(shown.ink())
        .border(1.5, p.border_strong.ink())
        .a11y_hidden();

    let mut input_row = row()
        .gap(8.0)
        .center_y()
        .child(preview_dot)
        .child(hex_field);

    if current.is_some() {
        input_row = input_row.child(
            row()
                .key(format!("{key_prefix}/clear"))
                .size(28.0, 28.0)
                .center()
                .radius(theme::RADIUS_SM)
                .fill(p.surface_hover.ink())
                .hover_fill(p.surface_active.ink())
                .border(1.0, p.border_subtle.ink())
                .focusable(true)
                .role("button")
                .label(t("settings.colors.clear"))
                .help(t("settings.colors.clear"))
                .on_press(on_reset)
                .child(super::glyph(&icons::CLOSE, 12.0, p.text_secondary.ink())),
        );
    }

    let controls = col()
        .gap(8.0)
        .grow(1.0)
        .child(txt(title, TYPE_BODY_MEDIUM, p.text_primary.ink()))
        .child(input_row)
        .child(preset_swatches(key_prefix, current, p, on_pick));

    row()
        .w_full()
        .padding(14.0)
        .gap(16.0)
        .center_y()
        .child(wheel)
        .child(controls)
}

/// Interactive HSV color wheel card for overlays whose `TextEdit` lives inside an `Option`.
#[allow(clippy::too_many_arguments)]
pub(super) fn color_wheel_card_opt(
    key_prefix: &'static str,
    title: String,
    current: Option<theme::Color>,
    fallback: theme::Color,
    edit_value: &rune::TextEdit,
    placeholder: &'static str,
    dark_tint: bool,
    p: &theme::Palette,
    on_pick: impl Fn(&mut AppState, theme::Color) + Copy + 'static,
    on_reset: impl Fn(&mut AppState) + 'static,
    edit_accessor: fn(&mut AppState) -> Option<&mut rune::TextEdit>,
    on_submit_hex: fn(&mut AppState, &mut Tx),
) -> El {
    const WHEEL_PX: f32 = 128.0;
    let shown = current.unwrap_or(fallback);
    let (rx, ry) = wheel_point_for_color(shown, WHEEL_PX);

    let wheel = el()
        .key(format!("{key_prefix}/wheel"))
        .size(WHEEL_PX, WHEEL_PX)
        .radius(theme::RADIUS_PILL)
        .pixels_fit(color_wheel_pixels(), SurfaceFit::Fit)
        .on_drag(move |s: &mut AppState, d, _tx| {
            if matches!(d.phase, Phase::Down | Phase::Move) {
                let picked = color_from_wheel_point(d.x, d.y, WHEEL_PX, dark_tint);
                on_pick(s, picked);
            }
        })
        .child(
            el().key(format!("{key_prefix}/reticle"))
                .pin(Some(rx - 7.0), Some(ry - 7.0), None, None)
                .size(14.0, 14.0)
                .radius(theme::RADIUS_PILL)
                .fill(shown.ink())
                .border(2.0, rune::Color::WHITE)
                .a11y_hidden(),
        );

    let hex_field = row()
        .w(98.0)
        .h(28.0)
        .px(8.0)
        .center_y()
        .radius(theme::RADIUS_SM)
        .fill(p.surface_inset.ink())
        .border(1.0, p.border.ink())
        .child(
            rune::text_input(edit_value, TYPE_MONO.rune())
                .key(format!("{key_prefix}/hex"))
                .label(title.clone())
                .single_line()
                .w_full()
                .h(18.0)
                .pt(1.0)
                .color(p.text_primary.ink())
                .placeholder(placeholder, p.text_muted.ink())
                .on_edit_opt(edit_accessor)
                .on_submit(on_submit_hex),
        );

    let preview_dot = el()
        .size(22.0, 22.0)
        .radius(theme::RADIUS_PILL)
        .fill(shown.ink())
        .border(1.5, p.border_strong.ink())
        .a11y_hidden();

    let mut input_row = row()
        .gap(8.0)
        .center_y()
        .child(preview_dot)
        .child(hex_field);

    if current.is_some() {
        input_row = input_row.child(
            row()
                .key(format!("{key_prefix}/clear"))
                .size(28.0, 28.0)
                .center()
                .radius(theme::RADIUS_SM)
                .fill(p.surface_hover.ink())
                .hover_fill(p.surface_active.ink())
                .border(1.0, p.border_subtle.ink())
                .focusable(true)
                .role("button")
                .label(t("settings.colors.clear"))
                .help(t("settings.colors.clear"))
                .on_press(on_reset)
                .child(super::glyph(&icons::CLOSE, 12.0, p.text_secondary.ink())),
        );
    }

    let controls = col()
        .gap(8.0)
        .grow(1.0)
        .child(txt(title, TYPE_BODY_MEDIUM, p.text_primary.ink()))
        .child(input_row)
        .child(preset_swatches(key_prefix, current, p, on_pick));

    row()
        .w_full()
        .padding(14.0)
        .gap(16.0)
        .center_y()
        .child(wheel)
        .child(controls)
}

pub(super) fn window_view(s: &AppState, cx: &mut rune::Cx<AppState>) -> El {
    let a = s.appearance();
    let p = a.palette();
    let look = rune_settings::Look {
        family: rune::Family::Sans,
        background: p.surface.ink(),
        surface: p.surface_overlay.ink(),
        text: p.text_primary.ink(),
        muted: p.text_secondary.ink(),
        accent: p.accent.ink(),
        border: p.border.ink(),
    };
    cx.caption_color(look.text);
    let chrome = cx.chrome_insets();
    let title = match &s.shell.overlays.preferences {
        Some(Panel::Shortcuts) => t("app.shortcuts"),
        _ => t("app.settings"),
    };
    rune_settings::wrap_titlebar::<AppState>(
        look,
        chrome,
        rune_settings::show_controls(chrome, cx.is_full_screen()).then(|| cx.is_maximized()),
        &title,
        include_bytes!("../../../../../assets/icons/png/dalil-64.png"),
        view(s, a),
    )
}

pub(super) fn view(s: &AppState, a: theme::Appearance) -> El {
    let p = a.palette();
    let look = rune_settings::Look {
        family: rune::Family::Sans,
        background: p.surface.ink(),
        surface: p.surface_overlay.ink(),
        text: p.text_primary.ink(),
        muted: p.text_secondary.ink(),
        accent: p.accent.ink(),
        border: p.border.ink(),
    };
    let mut form =
        rune_settings::Form::new(look, s.shell.overlays.window.choice, |s: &mut AppState| {
            &mut s.shell.overlays.window.choice
        });
    let Some(panel) = &s.shell.overlays.preferences else {
        return el();
    };
    let title = t("app.settings");
    let close = |s: &mut AppState, tx: &mut Tx| {
        s.shell.overlays.preferences = None;
        if s.shell.overlays.window.visible {
            tx.close_window()
        } else {
            super::keys::focus_file_view(s, tx)
        }
    };

    let footer = rune_settings::version(
        matches!(i18n::current(), i18n::Locale::Es),
        env!("CARGO_PKG_VERSION"),
        look.muted,
    );

    match panel {
        Panel::Shortcuts => {
            let section = t("app.shortcuts");
            let body = shortcuts_group(look, &section);
            let content = col()
                .min_h(0.)
                .grow(1.)
                .scroll(rune::ScrollSpec::default())
                .w_full()
                .gap(14.)
                .child(body);
            let content = look.frame(
                content,
                look.bar("").child(
                    look.button(&t("common.close"), true)
                        .key("preferences/close")
                        .on_press(close),
                ),
            );
            form.finish(
                look.single(
                    &title,
                    rune_settings::Section::Shortcuts,
                    &section,
                    footer,
                    content,
                )
                .on_escape(close),
            )
        }
        Panel::Saving(_) => {
            let section = t("settings.tab.general");
            let body = look
                .group(&section)
                .key("preferences/saving")
                .py(4.)
                .child(txt(t("common.loading"), TYPE_BODY, p.text_primary.ink()));
            let content = col()
                .min_h(0.)
                .grow(1.)
                .scroll(rune::ScrollSpec::default())
                .w_full()
                .gap(14.)
                .child(body);
            let content = look.frame(
                content,
                look.bar("").child(
                    look.button(&t("common.close"), true)
                        .key("preferences/close")
                        .on_press(close),
                ),
            );
            form.finish(
                look.single(
                    &title,
                    rune_settings::Section::General,
                    &section,
                    footer,
                    content,
                )
                .on_escape(close),
            )
        }
        Panel::Settings {
            config: c,
            tab,
            appearance_tab,
        } => {
            let active_tab = *tab;
            let appearance_tab = *appearance_tab;
            let section_title = match active_tab {
                SettingsTab::General => t("settings.tab.general"),
                SettingsTab::Colors => t("settings.tab.appearance"),
                SettingsTab::Files => t("settings.tab.files"),
                SettingsTab::Shortcuts => t("app.shortcuts"),
                SettingsTab::Updates => t("settings.tab.updates"),
            };

            let body = match active_tab {
                SettingsTab::General => {
                    let lang_label = t("settings.language");
                    let lang_index = match c.general.language {
                        Language::En => 0,
                        Language::Ar => 1,
                        Language::Es => 2,
                    };
                    let lang_select = form.select(
                        "settings-language",
                        &lang_label,
                        &["English", "العربية (RTL)", "Español"],
                        lang_index,
                        pick_language,
                    );
                    let mode_title = t("settings.appearance_mode");
                    let mode_select = form.select(
                        "settings-appearance-mode",
                        &mode_title,
                        &[
                            &t("settings.appearance_mode.dark"),
                            &t("settings.appearance_mode.light"),
                            &t("settings.appearance_mode.system"),
                        ],
                        appearance_mode_index(c.appearance.theme),
                        pick_appearance_mode,
                    );
                    let theme_title = t("settings.theme");
                    let theme_select = form.select(
                        "settings-theme",
                        &theme_title,
                        &theme_labels()
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                        theme_index(c.appearance.theme),
                        pick_theme_choice,
                    );
                    let icon_style_label = t("settings.sidebar_icon_style");
                    // Visual picker: every style shows real sample glyphs
                    // (folder, bookmark, star, drive) in that style.
                    let mut icon_style_grid = col().w_full().gap(6.0).center();
                    for (chunk_index, chunk) in dalil_core::config::sidebar::SidebarIconStyle::ALL
                        .chunks(4)
                        .enumerate()
                    {
                        let mut grid_row = row().gap(6.0).center_y();
                        for (offset, style) in chunk.iter().enumerate() {
                            let index = chunk_index * 4 + offset;
                            let selected = *style == c.sidebar.icon_style;
                            let name = t(&format!("sidebar.icon_style.{}", style.name()));
                            let mut samples = row().gap(4.0).center_y();
                            for glyph_kind in [
                                crate::views::sidebar::SidebarGlyph::Folder,
                                crate::views::sidebar::SidebarGlyph::Bookmark,
                                crate::views::sidebar::SidebarGlyph::Star,
                                crate::views::sidebar::SidebarGlyph::Drive,
                            ] {
                                samples = samples.child(crate::views::sidebar::styled_row_icon(
                                    glyph_kind,
                                    false,
                                    *style,
                                    p.text_secondary,
                                    &p,
                                ));
                            }
                            let mut cell = col()
                                .key(format!("settings-sidebar-icon-{}", style.name()))
                                .size(118.0, 64.0)
                                .center()
                                .gap(4.0)
                                .radius(theme::RADIUS_MD)
                                .focusable(true)
                                .role("button")
                                .label(name.clone())
                                .help(name.clone())
                                .cursor(rune::Cursor::Pointer)
                                .hover_fill(p.surface_hover.ink())
                                .on_press(move |s: &mut AppState| {
                                    pick_sidebar_icon_style(s, index);
                                })
                                .child(samples)
                                .child(
                                    txt(name, TYPE_MICRO, p.text_secondary.ink())
                                        .max_w(110.0)
                                        .truncate(),
                                );
                            if selected {
                                cell = cell.fill(p.accent_muted.ink()).border(1.5, p.accent.ink());
                            }
                            grid_row = grid_row.child(cell);
                        }
                        icon_style_grid = icon_style_grid.child(grid_row);
                    }
                    let icon_style_picker = col()
                        .w_full()
                        .gap(8.0)
                        .px(16.0)
                        .py(10.0)
                        .child(txt(
                            icon_style_label.clone(),
                            TYPE_BODY,
                            p.text_primary.ink(),
                        ))
                        .child(icon_style_grid);
                    look.group(&section_title)
                        .key("preferences/general")
                        .py(4.)
                        .child(look.row(&lang_label, lang_select))
                        .child(rune_settings::divider(look.border))
                        .child(look.row(&mode_title, mode_select))
                        .child(rune_settings::divider(look.border))
                        .child(look.row(&theme_title, theme_select))
                        .child(rune_settings::divider(look.border))
                        .child(icon_style_picker)
                        .child(rune_settings::divider(look.border))
                        .child(super::dalil_hard::default_manager_settings(s, look))
                }
                SettingsTab::Colors => {
                    let theme_title = t("settings.theme");
                    let theme_select = form.select(
                        "settings-theme",
                        &theme_title,
                        &theme_labels()
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>(),
                        theme_index(c.appearance.theme),
                        pick_theme_choice,
                    );

                    let mode_title = t("settings.appearance_mode");
                    let mode_select = form.select(
                        "settings-appearance-mode",
                        &mode_title,
                        &[
                            &t("settings.appearance_mode.dark"),
                            &t("settings.appearance_mode.light"),
                            &t("settings.appearance_mode.system"),
                        ],
                        appearance_mode_index(c.appearance.theme),
                        pick_appearance_mode,
                    );
                    // Sidebar color swatches (dark + light, beyond gray).
                    let sidebar_title = t("settings.sidebar_color");
                    let mut sidebar_swatches = col().gap(6.0).center();
                    let sidebar_choices: Vec<Option<(&str, &str)>> = std::iter::once(None)
                        .chain(SIDEBAR_COLOR_PRESETS.iter().map(|preset| Some(*preset)))
                        .collect();
                    for chunk in sidebar_choices.chunks(9) {
                        let mut swatch_row = row().gap(6.0).center_y();
                        for choice in chunk {
                            let (name, hex) = match choice {
                                None => (t("settings.sidebar_color.default"), None),
                                Some((name, hex)) => ((*name).to_owned(), Some(*hex)),
                            };
                            let selected = match hex {
                                None => c.appearance.sidebar_color.is_none(),
                                Some(hex) => c
                                    .appearance
                                    .sidebar_color
                                    .as_deref()
                                    .is_some_and(|v| v.eq_ignore_ascii_case(hex)),
                            };
                            let fill = hex.map(theme::Color::from_hex).unwrap_or(p.sidebar);
                            let picked = hex.map(str::to_owned);
                            swatch_row = swatch_row.child(
                                el().key(format!(
                                    "settings-sidebar-color-{}",
                                    hex.unwrap_or("default")
                                ))
                                .size(26.0, 26.0)
                                .radius(theme::RADIUS_PILL)
                                .fill(fill.ink())
                                .border(
                                    if selected { 2.5 } else { 1.0 },
                                    if selected {
                                        p.accent.ink()
                                    } else {
                                        p.border_strong.ink()
                                    },
                                )
                                .focusable(true)
                                .role("button")
                                .label(name.clone())
                                .help(name)
                                .cursor(rune::Cursor::Pointer)
                                .on_press(
                                    move |s: &mut AppState, _: &mut Tx| {
                                        if let Some(Panel::Settings { config: d, .. }) =
                                            &mut s.shell.overlays.preferences
                                        {
                                            d.appearance.sidebar_color = picked.clone();
                                        }
                                        crate::poll::apply_theme(s);
                                    },
                                ),
                            );
                        }
                        sidebar_swatches = sidebar_swatches.child(swatch_row);
                    }
                    let current_accent = c
                        .appearance
                        .accent
                        .as_deref()
                        .and_then(theme::Color::parse_hex);
                    let accent_wheel = color_wheel_card(
                        "settings.accent",
                        t("settings.colors.accent"),
                        current_accent,
                        p.accent,
                        &s.accent_hex_edit,
                        "#B9A5FF",
                        false,
                        &p,
                        |s, color| {
                            let hex = color.to_hex_rgb();
                            s.accent_hex_edit = rune::TextEdit::new(hex.clone());
                            if let Some(Panel::Settings { config: d, .. }) =
                                &mut s.shell.overlays.preferences
                            {
                                d.appearance.accent = Some(hex);
                            }
                        },
                        |s| {
                            s.accent_hex_edit = rune::TextEdit::new(String::new());
                            if let Some(Panel::Settings { config: d, .. }) =
                                &mut s.shell.overlays.preferences
                            {
                                d.appearance.accent = None;
                            }
                        },
                        |s| &mut s.accent_hex_edit,
                        |s, _| {
                            let raw = s.accent_hex_edit.text.trim().to_owned();
                            if raw.is_empty() {
                                if let Some(Panel::Settings { config: d, .. }) =
                                    &mut s.shell.overlays.preferences
                                {
                                    d.appearance.accent = None;
                                }
                            } else if let Some(parsed) = theme::Color::parse_hex(&raw) {
                                let hex = parsed.to_hex_rgb();
                                s.accent_hex_edit = rune::TextEdit::new(hex.clone());
                                if let Some(Panel::Settings { config: d, .. }) =
                                    &mut s.shell.overlays.preferences
                                {
                                    d.appearance.accent = Some(hex);
                                }
                            }
                        },
                    );

                    let current_tint = c
                        .appearance
                        .background_tint
                        .as_deref()
                        .and_then(theme::Color::parse_hex);
                    let tint_wheel = color_wheel_card(
                        "settings.tint",
                        t("settings.colors.background_tint"),
                        current_tint,
                        p.bg,
                        &s.tint_hex_edit,
                        "#1E3A8A",
                        true,
                        &p,
                        |s, color| {
                            let hex = color.to_hex_rgb();
                            s.tint_hex_edit = rune::TextEdit::new(hex.clone());
                            if let Some(Panel::Settings { config: d, .. }) =
                                &mut s.shell.overlays.preferences
                            {
                                d.appearance.background_tint = Some(hex);
                            }
                        },
                        |s| {
                            s.tint_hex_edit = rune::TextEdit::new(String::new());
                            if let Some(Panel::Settings { config: d, .. }) =
                                &mut s.shell.overlays.preferences
                            {
                                d.appearance.background_tint = None;
                            }
                        },
                        |s| &mut s.tint_hex_edit,
                        |s, _| {
                            let raw = s.tint_hex_edit.text.trim().to_owned();
                            if raw.is_empty() {
                                if let Some(Panel::Settings { config: d, .. }) =
                                    &mut s.shell.overlays.preferences
                                {
                                    d.appearance.background_tint = None;
                                }
                            } else if let Some(parsed) = theme::Color::parse_hex(&raw) {
                                let hex = parsed.to_hex_rgb();
                                s.tint_hex_edit = rune::TextEdit::new(hex.clone());
                                if let Some(Panel::Settings { config: d, .. }) =
                                    &mut s.shell.overlays.preferences
                                {
                                    d.appearance.background_tint = Some(hex);
                                }
                            }
                        },
                    );

                    let backdrop_label = c
                        .appearance
                        .background_image
                        .as_deref()
                        .and_then(|raw| std::path::Path::new(raw).file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| t("settings.colors.none"));
                    let has_backdrop = c.appearance.background_image.is_some();
                    let mut backdrop_controls = row()
                        .gap(10.0)
                        .center_y()
                        .child(
                            txt(backdrop_label, TYPE_SMALL, p.text_secondary.ink())
                                .max_w(160.0)
                                .truncate(),
                        )
                        .child(
                            look.button(&t("settings.colors.choose_image"), false)
                                .h(28.0)
                                .key("settings.backdrop.choose")
                                .on_press(pick_backdrop_image),
                        );
                    if has_backdrop {
                        backdrop_controls = backdrop_controls.child(
                            look.button(&t("settings.colors.clear"), false)
                                .h(28.0)
                                .key("settings.backdrop.clear")
                                .on_press(|s: &mut AppState| {
                                    if let Some(Panel::Settings { config: d, .. }) =
                                        &mut s.shell.overlays.preferences
                                    {
                                        d.appearance.background_image = None;
                                    }
                                }),
                        );
                    }

                    let opacity = c.appearance.opacity;
                    let opacity_title = t("settings.colors.opacity");
                    let percent = format!("{opacity}%");
                    let kit = rune_kit::Kit::from_palette(rune_kit::PaletteSeed {
                        bg: p.surface_overlay.with_alpha(255).to_rune(),
                        fg: p.text_primary.to_rune(),
                        accent: p.accent.to_rune(),
                    });
                    let opacity_slider =
                        rune_kit::Slider::new("settings.opacity", f32::from(opacity))
                            .range(f32::from(OPACITY_MIN)..=f32::from(OPACITY_MAX))
                            .step(1.0)
                            .label(opacity_title.clone())
                            .hide_label()
                            .value_text(percent.clone())
                            .on_change_tx(|s: &mut AppState, value, done, tx| {
                                if let Some(Panel::Settings { config: d, .. }) =
                                    &mut s.shell.overlays.preferences
                                {
                                    d.appearance.opacity = value.round() as u8;
                                }
                                // Windows rebuilds the window to change its transparency,
                                // which would break a drag in progress.
                                s.opacity_dragging = !done;
                                s.sync_window_transparency();
                                tx.request_poll();
                            })
                            .build(&kit);
                    let opacity_controls = row()
                        .gap(10.0)
                        .center_y()
                        .child(opacity_slider)
                        .child(txt(percent, TYPE_SMALL, p.text_secondary.ink()).min_w(36.0));

                    // Glass: separate from window opacity (surface/menu
                    // translucency + accent wash; blur is the compositor's).
                    let glass = c.appearance.glass;
                    let glass_title = t("settings.colors.glass");
                    let glass_percent = format!("{glass}%");
                    let glass_slider = rune_kit::Slider::new("settings.glass", f32::from(glass))
                        .range(0.0..=100.0)
                        .step(1.0)
                        .label(glass_title.clone())
                        .hide_label()
                        .value_text(glass_percent.clone())
                        .on_change_tx(|s: &mut AppState, value, done, tx| {
                            if let Some(Panel::Settings { config: d, .. }) =
                                &mut s.shell.overlays.preferences
                            {
                                d.appearance.glass = value.round() as u8;
                            }
                            s.opacity_dragging = !done;
                            s.sync_window_transparency();
                            tx.request_poll();
                        })
                        .build(&kit);
                    let glass_controls =
                        row().gap(10.0).center_y().child(glass_slider).child(
                            txt(glass_percent, TYPE_SMALL, p.text_secondary.ink()).min_w(36.0),
                        );

                    // All-folders color: a visual library of folders in
                    // every preset color, picked by sight, not by name.
                    let folder_title = t("settings.colors.folder_color");
                    let mut folder_color_grid = col().w_full().gap(6.0).center();
                    let folder_choices: Vec<Option<(&str, &str)>> = std::iter::once(None)
                        .chain(
                            dalil_core::easy::FOLDER_COLOR_PRESETS
                                .iter()
                                .map(|preset| Some(*preset)),
                        )
                        .collect();
                    for chunk in folder_choices.chunks(6) {
                        let mut grid_row = row().gap(6.0).center_y();
                        for choice in chunk {
                            let (name, hex) = match choice {
                                None => (t("settings.colors.folder_gold"), None),
                                // "yaru-gray" reads as "Yaru gray" under the folder.
                                Some((name, hex)) => {
                                    let pretty = name.replace('-', " ");
                                    let pretty =
                                        format!("{}{}", pretty[..1].to_uppercase(), &pretty[1..]);
                                    (pretty, Some(*hex))
                                }
                            };
                            let selected = match hex {
                                None => c.appearance.folder_color.is_none(),
                                Some(hex) => c
                                    .appearance
                                    .folder_color
                                    .as_deref()
                                    .is_some_and(|v| v.eq_ignore_ascii_case(hex)),
                            };
                            let picked = hex.map(str::to_owned);
                            let color = hex
                                .and_then(theme::Color::parse_hex)
                                .unwrap_or_else(|| theme::Color::from_hex("#F3B953"));
                            let mut cell = col()
                                .key(format!(
                                    "settings-folder-color-{}",
                                    hex.unwrap_or("default")
                                ))
                                .size(64.0, 72.0)
                                .center()
                                .gap(2.0)
                                .radius(theme::RADIUS_MD)
                                .focusable(true)
                                .role("button")
                                .label(name.clone())
                                .help(name.clone())
                                .cursor(rune::Cursor::Pointer)
                                .hover_fill(p.surface_hover.ink())
                                .on_press(move |s: &mut AppState| {
                                    if let Some(Panel::Settings { config: d, .. }) =
                                        &mut s.shell.overlays.preferences
                                    {
                                        d.appearance.folder_color = picked.clone();
                                    }
                                })
                                .child(
                                    if c.appearance.folder_icon_style
                                        == dalil_core::config::FolderIconStyle::Yaru
                                    {
                                        // Two-tone Ubuntu folder, so Yaru gray
                                        // looks like the real thing, not a
                                        // plain gray glyph.
                                        crate::views::files::yaru_folder_icon(44.0, Some(color))
                                    } else {
                                        crate::views::glyph(
                                            crate::views::files::folder_style_icon(
                                                c.appearance.folder_icon_style,
                                            ),
                                            44.0,
                                            color.ink(),
                                        )
                                    },
                                )
                                .child(
                                    txt(name, TYPE_MICRO, p.text_secondary.ink())
                                        .max_w(72.0)
                                        .truncate(),
                                );
                            if selected {
                                cell = cell.fill(p.accent_muted.ink()).border(1.5, p.accent.ink());
                            }
                            grid_row = grid_row.child(cell);
                        }
                        folder_color_grid = folder_color_grid.child(grid_row);
                    }

                    // Folder icon library: embedded styles, live preview strip.
                    let style_title = t("settings.folder_icon.title");
                    let preview_color = c
                        .appearance
                        .folder_color
                        .as_deref()
                        .and_then(theme::Color::parse_hex)
                        .unwrap_or(p.accent);
                    // Two wrapped rows of six: every style fully visible,
                    // nothing clipped at the edge, each cell pressable.
                    let mut preview_strip = col().w_full().gap(6.0).center();
                    for chunk in dalil_core::config::FolderIconStyle::ALL.chunks(6) {
                        let mut strip_row = row().gap(6.0).center_y();
                        for style in chunk {
                            let selected = *style == c.appearance.folder_icon_style;
                            let picked = *style;
                            let mut cell = col()
                                .key(format!("settings-folder-icon-{}", style.name()))
                                .size(76.0, 74.0)
                                .center()
                                .gap(2.0)
                                .radius(theme::RADIUS_MD)
                                .focusable(true)
                                .role("button")
                                .label(t(&format!("settings.folder_icon.{}", style.name())))
                                .cursor(rune::Cursor::Pointer)
                                .hover_fill(p.surface_hover.ink())
                                .on_press(move |s: &mut AppState| {
                                    if let Some(Panel::Settings { config: d, .. }) =
                                        &mut s.shell.overlays.preferences
                                    {
                                        d.appearance.folder_icon_style = picked;
                                    }
                                })
                                .child(if *style == dalil_core::config::FolderIconStyle::Yaru {
                                    crate::views::files::yaru_folder_icon(
                                        42.0,
                                        c.appearance
                                            .folder_color
                                            .as_deref()
                                            .and_then(theme::Color::parse_hex),
                                    )
                                } else {
                                    crate::views::glyph(
                                        crate::views::files::folder_style_icon(*style),
                                        42.0,
                                        preview_color.ink(),
                                    )
                                })
                                .child(
                                    txt(
                                        t(&format!("settings.folder_icon.{}", style.name())),
                                        TYPE_MICRO,
                                        p.text_secondary.ink(),
                                    )
                                    .max_w(72.0)
                                    .truncate(),
                                );
                            if selected {
                                cell = cell.fill(p.accent_muted.ink()).border(1.5, p.accent.ink());
                            }
                            if c.appearance.folder_crescent {
                                cell = cell.child(
                                    crate::views::glyph(
                                        &crate::views::icons::CRESCENT_BADGE,
                                        14.0,
                                        theme::Color::from_hex("#F3B953").ink(),
                                    )
                                    .pin(
                                        None,
                                        None,
                                        Some(8.0),
                                        Some(22.0),
                                    ),
                                );
                            }
                            strip_row = strip_row.child(cell);
                        }
                        preview_strip = preview_strip.child(strip_row);
                    }
                    let crescent_title = t("settings.folder_crescent");
                    let crescent_toggle =
                        rune_settings::toggle(&crescent_title, c.appearance.folder_crescent, look)
                            .key("settings.folder_crescent")
                            .on_press(|s: &mut AppState| {
                                if let Some(Panel::Settings { config: d, .. }) =
                                    &mut s.shell.overlays.preferences
                                {
                                    d.appearance.folder_crescent = !d.appearance.folder_crescent;
                                }
                            });

                    // Built-in premium dark backdrop library for the file
                    // area: thumbnails, Darkness slider, optional rotation.
                    let backdrop_title = t("settings.backdrop.title");
                    let mut backdrop_grid = col().w_full().gap(8.0).center();
                    let backdrop_ids: Vec<Option<&'static str>> = std::iter::once(None)
                        .chain(crate::backdrops::BACKDROPS.iter().map(|b| Some(b.id)))
                        .collect();
                    for chunk in backdrop_ids.chunks(4) {
                        let mut grid_row = row().gap(8.0).center_y();
                        for id in chunk {
                            let selected = match id {
                                None => c.appearance.backdrop == "none",
                                Some(id) => c.appearance.backdrop == *id,
                            };
                            let name = match id {
                                None => t("settings.backdrop.none"),
                                Some(id) => t(&format!("settings.backdrop.{id}")),
                            };
                            let picked = id.map(str::to_owned);
                            let mut cell = col()
                                .key(format!("settings-backdrop-{}", id.unwrap_or("none")))
                                .w(104.0)
                                .gap(4.0)
                                .center()
                                .radius(theme::RADIUS_MD)
                                .py(6.0)
                                .focusable(true)
                                .role("button")
                                .label(name.clone())
                                .cursor(rune::Cursor::Pointer)
                                .hover_fill(p.surface_hover.ink())
                                .on_press(move |s: &mut AppState| {
                                    if let Some(Panel::Settings { config: d, .. }) =
                                        &mut s.shell.overlays.preferences
                                    {
                                        d.appearance.backdrop =
                                            picked.clone().unwrap_or_else(|| "none".to_owned());
                                        d.appearance.background_image = None;
                                    }
                                    crate::poll::apply_theme(s);
                                });
                            cell = match id.and_then(crate::backdrops::thumb) {
                                Some(pixels) => cell.child(
                                    el().size(92.0, 58.0)
                                        .radius(6.0)
                                        .pixels_fit(pixels, rune::SurfaceFit::Fill),
                                ),
                                None => cell.child(
                                    el().size(92.0, 58.0)
                                        .radius(6.0)
                                        .fill(p.surface_inset.ink())
                                        .border(1.0, p.border.ink()),
                                ),
                            };
                            cell = cell
                                .child(txt(name, TYPE_MICRO, p.text_secondary.ink()).truncate());
                            if selected {
                                cell = cell.fill(p.accent_muted.ink()).border(1.5, p.accent.ink());
                            }
                            grid_row = grid_row.child(cell);
                        }
                        backdrop_grid = backdrop_grid.child(grid_row);
                    }
                    let darkness = c.appearance.backdrop_darkness;
                    let darkness_title = t("settings.backdrop.darkness");
                    let darkness_percent = format!("{darkness}%");
                    let darkness_slider =
                        rune_kit::Slider::new("settings.backdrop_darkness", f32::from(darkness))
                            .range(0.0..=100.0)
                            .step(1.0)
                            .label(darkness_title.clone())
                            .hide_label()
                            .value_text(darkness_percent.clone())
                            .on_change_tx(|s: &mut AppState, value, _done, tx| {
                                if let Some(Panel::Settings { config: d, .. }) =
                                    &mut s.shell.overlays.preferences
                                {
                                    d.appearance.backdrop_darkness = value.round() as u8;
                                }
                                tx.request_poll();
                            })
                            .build(&kit);
                    let darkness_controls =
                        row().gap(10.0).center_y().child(darkness_slider).child(
                            txt(darkness_percent, TYPE_SMALL, p.text_secondary.ink()).min_w(36.0),
                        );
                    let rotate_title = t("settings.backdrop.rotate");
                    let rotate_options = [0u32, 5, 15, 30, 60];
                    let rotate_labels: Vec<String> = rotate_options
                        .iter()
                        .map(|m| {
                            if *m == 0 {
                                t("settings.backdrop.rotate_off")
                            } else {
                                t_args(
                                    "settings.backdrop.rotate_every",
                                    &[("minutes", m.to_string())],
                                )
                            }
                        })
                        .collect();
                    let rotate_index = rotate_options
                        .iter()
                        .position(|m| *m == c.appearance.backdrop_rotate_minutes)
                        .unwrap_or(0);
                    let rotate_select = form.select(
                        "settings-backdrop-rotate",
                        &rotate_title,
                        &rotate_labels.iter().map(String::as_str).collect::<Vec<_>>(),
                        rotate_index,
                        |s, i| {
                            if let Some(Panel::Settings { config: d, .. }) =
                                &mut s.shell.overlays.preferences
                            {
                                d.appearance.backdrop_rotate_minutes =
                                    [0u32, 5, 15, 30, 60][i.min(4)];
                            }
                        },
                    );

                    let folder_label = c
                        .appearance
                        .backdrop_folder
                        .clone()
                        .unwrap_or_else(|| t("settings.colors.none"));
                    let mut backdrop_folder_controls = row()
                        .gap(10.0)
                        .center_y()
                        .child(
                            txt(folder_label, TYPE_SMALL, p.text_secondary.ink())
                                .max_w(220.0)
                                .truncate(),
                        )
                        .child(
                            look.button(&t("settings.backdrop.folder_choose"), false)
                                .h(28.0)
                                .key("settings.backdrop.folder_choose")
                                .on_press(pick_backdrop_folder),
                        );
                    if c.appearance.backdrop_folder.is_some() {
                        backdrop_folder_controls = backdrop_folder_controls.child(
                            look.button(&t("settings.colors.clear"), false)
                                .h(28.0)
                                .key("settings.backdrop.folder_clear")
                                .on_press(|s: &mut AppState| {
                                    if let Some(Panel::Settings { config: d, .. }) =
                                        &mut s.shell.overlays.preferences
                                    {
                                        d.appearance.backdrop_folder = None;
                                        d.appearance.background_image = None;
                                    }
                                    crate::poll::apply_theme(s);
                                }),
                        );
                    }

                    // Appearance sub-tabs: Theme / Folders / Background /
                    // Colors & Glass, each its own page.
                    let mut subtab_bar = row()
                        .key("preferences/appearance-tabs")
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .padding(6.0)
                        .radius(theme::RADIUS_LG)
                        .fill(p.surface_overlay.ink());
                    for (tab_id, label_key) in [
                        (AppearanceTab::Theme, "settings.appearance.theme_tab"),
                        (AppearanceTab::Folders, "settings.appearance.folders_tab"),
                        (
                            AppearanceTab::Background,
                            "settings.appearance.background_tab",
                        ),
                        (AppearanceTab::Colors, "settings.appearance.colors_tab"),
                    ] {
                        let selected = appearance_tab == tab_id;
                        let mut chip = row()
                            .key(format!("settings-appearance-tab-{label_key}"))
                            .grow(1.0)
                            .h(34.0)
                            .center()
                            .radius(theme::RADIUS_MD)
                            .focusable(true)
                            .role("button")
                            .label(t(label_key))
                            .cursor(rune::Cursor::Pointer)
                            .hover_fill(p.surface_hover.ink())
                            .on_press(move |s: &mut AppState| {
                                if let Some(Panel::Settings { appearance_tab, .. }) =
                                    &mut s.shell.overlays.preferences
                                {
                                    *appearance_tab = tab_id;
                                }
                            })
                            .child(txt(
                                t(label_key),
                                TYPE_BODY_MEDIUM,
                                if selected {
                                    p.accent.ink()
                                } else {
                                    p.text_secondary.ink()
                                },
                            ));
                        if selected {
                            chip = chip.fill(p.accent_muted.ink()).border(1.5, p.accent.ink());
                        }
                        subtab_bar = subtab_bar.child(chip);
                    }

                    let mut body = col()
                        .key("preferences/colors")
                        .w_full()
                        .gap(12.0)
                        .child(subtab_bar);
                    body = match appearance_tab {
                        AppearanceTab::Theme => body.child(
                            look.group(&t("settings.theme"))
                                .py(4.)
                                .child(look.row(&mode_title, mode_select))
                                .child(rune_settings::divider(look.border))
                                .child(look.row(&theme_title, theme_select))
                                .child(rune_settings::divider(look.border))
                                .child(look.row(&sidebar_title, sidebar_swatches))
                                .child(rune_settings::divider(look.border))
                                .child(
                                    look.row(
                                        &t("settings.colors.background_image"),
                                        backdrop_controls,
                                    )
                                    .py(8.0),
                                ),
                        ),
                        AppearanceTab::Folders => body
                            .child(
                                look.group(&style_title)
                                    .py(4.)
                                    .child(preview_strip)
                                    .child(rune_settings::divider(look.border))
                                    .child(look.row(&crescent_title, crescent_toggle)),
                            )
                            .child(look.group(&folder_title).py(4.).child(folder_color_grid)),
                        AppearanceTab::Background => body.child(
                            look.group(&backdrop_title)
                                .py(4.)
                                .child(backdrop_grid)
                                .child(rune_settings::divider(look.border))
                                .child(look.row(&darkness_title, darkness_controls))
                                .child(rune_settings::divider(look.border))
                                .child(look.row(&rotate_title, rotate_select))
                                .child(rune_settings::divider(look.border))
                                .child(
                                    look.row(
                                        &t("settings.backdrop.folder"),
                                        backdrop_folder_controls,
                                    ),
                                )
                                .child(rune_settings::divider(look.border))
                                .child(
                                    look.row(
                                        &t("settings.backdrop.download"),
                                        look.button(&t("settings.backdrop.download_button"), false)
                                            .h(28.0)
                                            .key("settings.backdrop.download")
                                            .on_press(|s: &mut AppState| {
                                                s.download_more_backdrops()
                                            }),
                                    ),
                                ),
                        ),
                        AppearanceTab::Colors => body.child(
                            look.group(&t("settings.colors.title"))
                                .py(4.)
                                .child(accent_wheel)
                                .child(rune_settings::divider(look.border))
                                .child(tint_wheel)
                                .child(rune_settings::divider(look.border))
                                .child(look.row(&opacity_title, opacity_controls))
                                .child(rune_settings::divider(look.border))
                                .child(look.row(&glass_title, glass_controls)),
                        ),
                    };
                    body
                }
                SettingsTab::Files => {
                    let folder_sizes_title = t("settings.folder_sizes");
                    let sizes = form.select(
                        "settings-folder-sizes",
                        &folder_sizes_title,
                        &[&t("sizes.off"), &t("sizes.manual"), &t("sizes.smart")],
                        c.appearance.folder_sizes as usize,
                        |s, i| {
                            if let Some(Panel::Settings { config: d, .. }) =
                                &mut s.shell.overlays.preferences
                            {
                                d.appearance.folder_sizes = dalil_core::config::FolderSizes::ALL[i];
                            }
                        },
                    );
                    let option = |key: &'static str, value: bool, change: fn(&mut Config)| {
                        let title = t(key);
                        look.row(
                            &title,
                            rune_settings::toggle(&title, value, look)
                                .key(key)
                                .on_press(move |s: &mut AppState| {
                                    if let Some(Panel::Settings { config: d, .. }) =
                                        &mut s.shell.overlays.preferences
                                    {
                                        change(d)
                                    }
                                }),
                        )
                    };
                    let icon_size = c.appearance.icon_size;
                    let mut decrease = look
                        .step("−")
                        .on_press(|s: &mut AppState| {
                            if let Some(Panel::Settings { config: c, .. }) =
                                &mut s.shell.overlays.preferences
                            {
                                c.appearance.icon_size = icon_size_down(c.appearance.icon_size);
                            }
                        })
                        .key("settings.icon_size.decrease");
                    if icon_size <= ICON_SIZE_MIN {
                        decrease = decrease
                            .disabled(true)
                            .focusable(false)
                            .opacity(theme::OPACITY_MUTED);
                    }
                    let mut increase = look
                        .step("+")
                        .on_press(|s: &mut AppState| {
                            if let Some(Panel::Settings { config: c, .. }) =
                                &mut s.shell.overlays.preferences
                            {
                                c.appearance.icon_size = icon_size_up(c.appearance.icon_size);
                            }
                        })
                        .key("settings.icon_size.increase");
                    if icon_size >= ICON_SIZE_MAX {
                        increase = increase
                            .disabled(true)
                            .focusable(false)
                            .opacity(theme::OPACITY_MUTED);
                    }
                    let icon_size_row = rune_settings::field()
                        .child(
                            txt(t("settings.icon_size"), TYPE_BODY, p.text_primary.ink())
                                .grow(1.0)
                                .truncate(),
                        )
                        .child(decrease)
                        .child(mono(format!("{icon_size} px"), TYPE_MONO, look.text))
                        .child(increase);

                    look.group(&section_title)
                        .key("preferences/files")
                        .py(4.)
                        .child(icon_size_row)
                        .child(rune_settings::divider(look.border))
                        .child(look.row(&folder_sizes_title, sizes))
                        .child(rune_settings::divider(look.border))
                        .child(option(
                            "settings.show_hidden",
                            c.appearance.show_hidden,
                            |c| c.appearance.show_hidden = !c.appearance.show_hidden,
                        ))
                        .child(rune_settings::divider(look.border))
                        .child(option(
                            "settings.search_recursive",
                            c.search.recursive_default,
                            |c| c.search.recursive_default = !c.search.recursive_default,
                        ))
                        .child(rune_settings::divider(look.border))
                        .child(option(
                            "settings.view_pinned",
                            c.views.pinned_default,
                            |c| {
                                c.views.pinned_default = !c.views.pinned_default;
                                if c.views.pinned_default {
                                    c.views.per_folder.clear();
                                }
                            },
                        ))
                        .child(rune_settings::divider(look.border))
                        .child(option(
                            "settings.view_automatic",
                            c.views.automatic_view,
                            |c| c.views.automatic_view = !c.views.automatic_view,
                        ))
                }
                SettingsTab::Shortcuts => shortcuts_group(look, &section_title),
                SettingsTab::Updates => updates_group(
                    look,
                    &section_title,
                    rune_updater::status(),
                    rune_updater::ready().map(|version| version.to_string()),
                    s.ops.is_empty(),
                ),
            };

            let scroll_body = col()
                .min_h(0.)
                .grow(1.)
                .scroll(rune::ScrollSpec::default())
                .w_full()
                .gap(14.)
                .child(body);
            let es = matches!(i18n::current(), i18n::Locale::Es);
            let framed = look.confirm(
                scroll_body,
                es,
                "preferences/close",
                "preferences/save",
                close,
                save,
            );

            let nav = col()
                .w_full()
                .px(8.)
                .gap(2.)
                .child(
                    look.nav_item(
                        rune_settings::Section::General,
                        &t("settings.tab.general"),
                        active_tab == SettingsTab::General,
                    )
                    .key("settings-tab/general")
                    .on_press(|s: &mut AppState| switch_tab(s, SettingsTab::General)),
                )
                .child(
                    look.nav_item(
                        rune_settings::Section::Appearance,
                        &t("settings.tab.appearance"),
                        active_tab == SettingsTab::Colors,
                    )
                    .key("settings-tab/colors")
                    .on_press(|s: &mut AppState| switch_tab(s, SettingsTab::Colors)),
                )
                .child(
                    look.nav_item(
                        rune_settings::Section::Files,
                        &t("settings.tab.files"),
                        active_tab == SettingsTab::Files,
                    )
                    .key("settings-tab/files")
                    .on_press(|s: &mut AppState| switch_tab(s, SettingsTab::Files)),
                )
                .child(
                    look.nav_item(
                        rune_settings::Section::Shortcuts,
                        &t("app.shortcuts"),
                        active_tab == SettingsTab::Shortcuts,
                    )
                    .key("settings-tab/shortcuts")
                    .on_press(|s: &mut AppState| switch_tab(s, SettingsTab::Shortcuts)),
                )
                .child(
                    look.nav_item(
                        rune_settings::Section::Updates,
                        &t("settings.tab.updates"),
                        active_tab == SettingsTab::Updates,
                    )
                    .key("settings-tab/updates")
                    .on_press(|s: &mut AppState| switch_tab(s, SettingsTab::Updates)),
                );

            let side = look
                .side(&title)
                .child(nav)
                .child(el().grow(1.).min_h(0.))
                .child(footer);

            let main_col = rune_settings::content()
                .w(0.)
                .child(
                    rune::text(section_title)
                        .font(rune_settings::TITLE.family(look.family))
                        .color(look.text),
                )
                .child(framed);

            form.finish(
                rune_settings::layout(side, main_col, look.border)
                    .fill(look.background)
                    .on_escape(close),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Env;

    type Shown = (Option<rune_updater::Status>, Option<&'static str>, bool);

    thread_local! {
        // Rune takes the view as a plain function, so the arguments travel here.
        static SHOWN: std::cell::Cell<Shown> = const { std::cell::Cell::new((None, None, true)) };
    }

    fn updates(
        phase: rune_updater::Phase,
        ready: Option<&'static str>,
        idle: bool,
    ) -> rune::Runtime<AppState> {
        let status = rune_updater::Status {
            automatic: true,
            on_quit: false,
            phase,
        };
        updates_runtime(Some(status), ready, idle)
    }

    fn updates_runtime(
        status: Option<rune_updater::Status>,
        ready: Option<&'static str>,
        idle: bool,
    ) -> rune::Runtime<AppState> {
        SHOWN.set((status, ready, idle));
        let size = (580., 420.);
        let mut rt = rune::App::new(rune::AppSpec::new(
            "Dalil",
            size,
            AppState::default,
            |_, _| {
                let look = rune_settings::Look {
                    family: rune::Family::Sans,
                    background: rune::Color::BLACK,
                    surface: rune::Color::BLACK,
                    text: rune::Color::WHITE,
                    muted: rune::Color::WHITE,
                    accent: rune::Color::WHITE,
                    border: rune::Color::WHITE,
                };
                let (status, ready, idle) = SHOWN.get();
                updates_group(look, "Updates", status, ready.map(str::to_owned), idle)
            },
        ))
        .headless_runtime(size, Env::new(true, 1.));
        let _ = rt.frame(0.0);
        rt
    }

    #[test]
    fn a_copy_that_cannot_update_itself_explains_it_and_offers_no_actions() {
        let rt = updates_runtime(None, None, true);
        assert!(rt.find("settings-updates/hint").is_some());
        for key in [
            "settings-updates/check",
            "settings-updates/restart",
            "settings.updates.automatic",
            "settings.updates.on_quit",
        ] {
            assert!(rt.find(key).is_none(), "{key} must not show");
        }
    }

    #[test]
    fn a_managed_copy_can_check_and_change_both_options() {
        use rune_updater::Phase as Update;
        for phase in [
            Update::Idle,
            Update::Checking,
            Update::Current,
            Update::Error,
        ] {
            let rt = updates(phase, None, true);
            assert!(rt.find("settings-updates/check").is_some(), "{phase:?}");
            assert!(rt.find("settings-updates/restart").is_none(), "{phase:?}");
            assert!(rt.find("settings.updates.automatic").is_some());
            assert!(rt.find("settings.updates.on_quit").is_some());
        }
    }

    #[test]
    fn a_ready_version_offers_the_restart_instead_of_the_check() {
        use rune_updater::Phase as Update;
        // A failed attempt keeps the downloaded version available.
        for phase in [Update::Ready, Update::Error] {
            let rt = updates(phase, Some("9.9.9"), true);
            assert!(rt.find("settings-updates/restart").is_some(), "{phase:?}");
            assert!(rt.find("settings-updates/check").is_none(), "{phase:?}");
        }
    }

    #[test]
    fn running_operations_disable_the_restart() {
        let mut rt = updates(rune_updater::Phase::Ready, Some("9.9.9"), false);
        rt.update(|_, tx| tx.focus("settings-updates/restart", true));
        let _ = rt.frame(0.0);
        assert_ne!(rt.presented_focus_key(), Some("settings-updates/restart"));
        let mut rt = updates(rune_updater::Phase::Ready, Some("9.9.9"), true);
        rt.update(|_, tx| tx.focus("settings-updates/restart", true));
        let _ = rt.frame(0.0);
        assert_eq!(rt.presented_focus_key(), Some("settings-updates/restart"));
    }

    #[test]
    fn icon_size_steppers_walk_the_presets() {
        assert_eq!(icon_size_up(16), 24);
        assert_eq!(icon_size_up(32), 48);
        assert_eq!(icon_size_up(128), 192);
        assert_eq!(icon_size_down(48), 32);
        assert_eq!(icon_size_down(24), 16);
    }

    #[test]
    fn icon_size_steppers_saturate_at_the_config_ends() {
        assert_eq!(icon_size_up(256), 256);
        assert_eq!(icon_size_up(999), 256);
        assert_eq!(icon_size_down(16), 16);
        assert_eq!(icon_size_down(0), 16);
    }

    #[test]
    fn icon_size_steppers_snap_non_preset_values_to_the_nearest_preset() {
        assert_eq!(icon_size_up(40), 48);
        assert_eq!(icon_size_down(40), 32);
        assert_eq!(icon_size_up(20), 24);
        assert_eq!(icon_size_down(20), 16);
        assert_eq!(icon_size_up(250), 256);
        assert_eq!(icon_size_down(250), 192);
    }
}
