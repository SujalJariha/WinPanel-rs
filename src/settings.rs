use std::path::PathBuf;

use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::clipboard::app_data_dir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccentPreset {
    Blue,
    Violet,
    Emerald,
    Rose,
    Amber,
}

impl AccentPreset {
    pub const ALL: &'static [Self] = &[
        Self::Blue,
        Self::Violet,
        Self::Emerald,
        Self::Rose,
        Self::Amber,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Blue => "Blue",
            Self::Violet => "Violet",
            Self::Emerald => "Emerald",
            Self::Rose => "Rose",
            Self::Amber => "Amber",
        }
    }

    pub fn color(self) -> egui::Color32 {
        match self {
            Self::Blue => egui::Color32::from_rgb(59, 130, 246),
            Self::Violet => egui::Color32::from_rgb(139, 92, 246),
            Self::Emerald => egui::Color32::from_rgb(16, 185, 129),
            Self::Rose => egui::Color32::from_rgb(244, 63, 94),
            Self::Amber => egui::Color32::from_rgb(245, 158, 11),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GifRating {
    G,
    Pg,
    Pg13,
    R,
    Unfiltered,
}

impl GifRating {
    pub const ALL: &'static [Self] = &[
        Self::G,
        Self::Pg,
        Self::Pg13,
        Self::R,
        Self::Unfiltered,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::G => "G",
            Self::Pg => "PG",
            Self::Pg13 => "PG-13",
            Self::R => "R",
            Self::Unfiltered => "All",
        }
    }

    pub fn api_param(self) -> Option<&'static str> {
        match self {
            Self::G => Some("g"),
            Self::Pg => Some("pg"),
            Self::Pg13 => Some("pg-13"),
            Self::R => Some("r"),
            Self::Unfiltered => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GifPasteMode {
    MediaFile,
    RawGif,
    Link,
}

impl GifPasteMode {
    pub const ALL: &'static [Self] = &[Self::MediaFile, Self::RawGif, Self::Link];

    pub fn label(self) -> &'static str {
        match self {
            Self::MediaFile => "Media file",
            Self::RawGif => "Raw GIF",
            Self::Link => "Link URL",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub ui_scale: f32,
    pub opacity: f32,
    pub accent: AccentPreset,
    pub compact_cards: bool,
    pub auto_paste: bool,
    pub hide_on_copy: bool,
    pub auto_paste_delay_ms: u64,
    pub smart_actions: bool,
    pub max_clipboard_items: usize,
    pub giphy_api_key: String,
    pub gif_rating: GifRating,
    pub gif_paste_mode: GifPasteMode,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            ui_scale: 1.0,
            opacity: 0.95,
            accent: AccentPreset::Blue,
            compact_cards: false,
            auto_paste: true,
            hide_on_copy: true,
            auto_paste_delay_ms: 90,
            smart_actions: true,
            max_clipboard_items: 60,
            giphy_api_key: String::new(),
            gif_rating: GifRating::R,
            gif_paste_mode: GifPasteMode::MediaFile,
        }
    }
}

impl AppSettings {
    fn path() -> PathBuf {
        app_data_dir().join("settings.json")
    }

    pub fn load() -> Self {
        let mut s: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        s.sanitize();
        s
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::path(), json);
        }
    }

    pub fn sanitize(&mut self) {
        self.ui_scale = (self.ui_scale.clamp(0.80, 1.50) * 20.0).round() / 20.0;
        self.opacity = self.opacity.clamp(0.72, 1.0);
        self.auto_paste_delay_ms = self.auto_paste_delay_ms.clamp(30, 400);
        self.max_clipboard_items = self.max_clipboard_items.clamp(20, 200);
    }
}