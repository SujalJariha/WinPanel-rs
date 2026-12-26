use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use crate::settings::{AccentPreset, AppSettings, GifPasteMode, GifRating};
use eframe::egui;

use crate::clipboard::{ClipContent, ClipItem, ClipboardManager, app_data_dir};
use crate::data::{
    EMOJI_COMBOS, EMOJI_GROUPS, KAOMOJI_CATEGORIES, RecentsStore, SKIN_TONE_SWATCHES,
    SYMBOL_CATEGORIES, apply_skin_tone,
};
use crate::gif::{GifEvent, GifWorker};
use crate::smart::{self, SmartAction};
use crate::{IpcCommand, Tab};

#[derive(Clone, Copy, PartialEq, Eq)]
enum EmojiFilter {
    All,
    Combos,
    Group(usize),
}

struct AnimatedGifTile {
    id: String,
    title: String,
    share_url: String,
    textures: Vec<(egui::TextureHandle, Duration)>,
    frame_idx: usize,
    last_advance: Instant,
}

pub struct WinPanelApp {
    tab: Tab,
    prev_tab: Tab,
    search: String,
    focus_search: bool,

    // Settings & scale state
    settings: AppSettings,
    pending_scale: f32,
    applied_scale: f32,
    theme_dirty: bool,
    show_api_key: bool,

    // Emoji / Kaomoji / Symbol state
    emoji_filter: EmojiFilter,
    skin_tone_idx: usize,
    kaomoji_cat_idx: Option<usize>,
    symbol_cat_idx: usize,
    recents: RecentsStore,

    // Clipboard state
    clipboard: ClipboardManager,
    clip_textures: HashMap<u64, egui::TextureHandle>,

    // GIF state
    gif_worker: GifWorker,
    gif_tiles: Vec<AnimatedGifTile>,
    gif_loading: bool,
    gif_error: Option<String>,
    gif_loaded_initial: bool,
    last_gif_query: String,
    gif_debounce: Option<Instant>,

    // Window / IPC state
    ipc_rx: mpsc::Receiver<IpcCommand>,
    visible_flag: Arc<AtomicBool>,
    enforce_hidden_frames: u8,
    toast: Option<(String, Instant)>,
}

impl WinPanelApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_tab: Tab,
        ipc_rx: mpsc::Receiver<IpcCommand>,
        visible_flag: Arc<AtomicBool>,
    ) -> Self {
        let settings = AppSettings::load();
        configure_fonts(&cc.egui_ctx);
        apply_polished_theme(&cc.egui_ctx, &settings);
        cc.egui_ctx.set_zoom_factor(settings.ui_scale);

        let clipboard = ClipboardManager::start(cc.egui_ctx.clone(), settings.max_clipboard_items);
        let gif_worker = GifWorker::spawn(cc.egui_ctx.clone());
        let initial_scale = settings.ui_scale;
        let start_hidden = !visible_flag.load(Ordering::Relaxed);
        if start_hidden {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        Self {
            tab: initial_tab,
            prev_tab: if initial_tab == Tab::Settings {
                Tab::Emoji
            } else {
                initial_tab
            },
            search: String::new(),
            focus_search: true,
            settings,
            pending_scale: initial_scale,
            applied_scale: initial_scale,
            theme_dirty: false,
            show_api_key: false,
            emoji_filter: EmojiFilter::All,
            skin_tone_idx: 0,
            kaomoji_cat_idx: None,
            symbol_cat_idx: 0,
            recents: RecentsStore::load(),
            clipboard,
            clip_textures: HashMap::new(),
            gif_worker,
            gif_tiles: Vec::new(),
            gif_loading: false,
            gif_error: None,
            gif_loaded_initial: false,
            last_gif_query: String::new(),
            gif_debounce: None,
            ipc_rx,
            visible_flag,
            enforce_hidden_frames: if start_hidden { 4 } else { 0 },
            toast: None,
        }
    }
    fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn set_scale(&mut self, new_scale: f32) {
        self.settings.ui_scale = new_scale;
        self.settings.sanitize();
        self.pending_scale = self.settings.ui_scale;
        self.settings.save();
        self.set_toast(format!("Scale {}%", (self.settings.ui_scale * 100.0).round() as i32));
    }

    fn hide_window(&mut self, ctx: &egui::Context) {
        self.visible_flag.store(false, Ordering::Relaxed);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn show_window(&mut self, ctx: &egui::Context, tab: Tab) {
        if tab != Tab::Settings {
            self.prev_tab = tab;
        }
        self.tab = tab;
        self.search.clear();
        self.focus_search = true;
        self.visible_flag.store(true, Ordering::Relaxed);
        self.enforce_hidden_frames = 0;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn handle_ipc(&mut self, ctx: &egui::Context) {
        while let Ok(cmd) = self.ipc_rx.try_recv() {
            let currently_visible = self.visible_flag.load(Ordering::Relaxed);
            if cmd.toggle && currently_visible && self.tab == cmd.tab {
                self.hide_window(ctx);
            } else {
                self.show_window(ctx, cmd.tab);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (esc, zoom_in, zoom_out, zoom_reset) = ctx.input(|i| {
            let cmd = i.modifiers.ctrl || i.modifiers.command;
            (
                i.key_pressed(egui::Key::Escape),
                cmd && (i.key_pressed(egui::Key::Equals) || i.key_pressed(egui::Key::Plus)),
                cmd && i.key_pressed(egui::Key::Minus),
                cmd && i.key_pressed(egui::Key::Num0),
            )
        });

        if esc {
            if self.tab == Tab::Settings {
                self.tab = self.prev_tab;
            } else {
                self.hide_window(ctx);
            }
        }
        if zoom_in {
            self.set_scale(self.settings.ui_scale + 0.05);
        } else if zoom_out {
            self.set_scale(self.settings.ui_scale - 0.05);
        } else if zoom_reset {
            self.set_scale(1.0);
        }
    }

fn poll_gif_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.gif_worker.event_rx.try_recv() {
            match ev {
                GifEvent::Clear => {
                    self.gif_tiles.clear();
                    self.gif_error = None;
                    self.gif_loading = true;
                }
                GifEvent::Loaded(decoded) => {
                    let textures = decoded
                        .frames
                        .into_iter()
                        .enumerate()
                        .map(|(i, (img, dur))| {
                            let tex = ctx.load_texture(
                                format!("gif_{}_{i}", decoded.id),
                                img,
                                egui::TextureOptions::LINEAR,
                            );
                            (tex, dur)
                        })
                        .collect();

                    self.gif_tiles.push(AnimatedGifTile {
                        id: decoded.id,
                        title: decoded.title,
                        share_url: decoded.share_url,
                        textures,
                        frame_idx: 0,
                        last_advance: Instant::now(),
                    });
                }
                GifEvent::Done => self.gif_loading = false,
                GifEvent::Error(err) => {
                    self.gif_loading = false;
                    self.gif_error = Some(err);
                }
            }
        }

        if self.tab == Tab::Gif {
            if !self.gif_loaded_initial {
                self.gif_loaded_initial = true;
                self.last_gif_query = self.search.clone();
                self.gif_loading = true;
                self.gif_worker.search(
                    &self.search,
                    &self.settings.giphy_api_key,
                    self.settings.gif_rating.api_param(),
                );
            } else if self.search != self.last_gif_query {
                self.last_gif_query = self.search.clone();
                self.gif_debounce = Some(Instant::now());
            }

            if let Some(t) = self.gif_debounce {
                if t.elapsed() >= Duration::from_millis(350) {
                    self.gif_debounce = None;
                    self.gif_loading = true;
                    self.gif_worker.search(
                        &self.search,
                        &self.settings.giphy_api_key,
                        self.settings.gif_rating.api_param(),
                    );
                } else {
                    ctx.request_repaint_after(Duration::from_millis(80));
                }
            }
        }
    }
    fn commit_text(&mut self, ctx: &egui::Context, text: &str) {
        self.clipboard.copy_text(
            text,
            self.settings.auto_paste,
            self.settings.auto_paste_delay_ms,
        );
        self.set_toast("Copied!");
        if self.settings.hide_on_copy {
            self.hide_window(ctx);
        }
    }

    fn commit_clip_item(&mut self, ctx: &egui::Context, item: &ClipItem) {
        self.clipboard.copy_item(
            item,
            self.settings.auto_paste,
            self.settings.auto_paste_delay_ms,
        );
        self.set_toast("Restored to clipboard");
        if self.settings.hide_on_copy {
            self.hide_window(ctx);
        }
    }

    fn copy_smart_value(&mut self, text: &str, label: &str) {
        self.clipboard.copy_text(text, false, 0);
        self.set_toast(format!("Copied {label}"));
    }

    fn render_header(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let accent = self.settings.accent.color();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;

            let drag = ui.add(
                egui::Label::new(
                    egui::RichText::new("⋮⋮")
                        .size(14.0)
                        .color(egui::Color32::from_gray(115)),
                )
                .sense(egui::Sense::drag()),
            );
            if drag.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }

            let tabs = [
                (Tab::Emoji, "😀", "Emoji"),
                (Tab::Gif, "GIF", "GIFs"),
                (Tab::Kaomoji, ";-)", "ASCII & Kaomoji"),
                (Tab::Symbols, "Ω", "Symbols"),
                (Tab::Clipboard, "📋", "Clipboard"),
            ];
            let tab_w = ((ui.available_width() - 96.0) / 5.0).clamp(32.0, 44.0);
            for (t, icon, tip) in tabs {
                let selected = self.tab == t;
                let fill = if selected {
                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18)
                } else {
                    egui::Color32::TRANSPARENT
                };
                let btn = egui::Button::new(egui::RichText::new(icon).size(15.0))
                    .fill(fill)
                    .corner_radius(egui::CornerRadius::same(8))
                    .min_size(egui::vec2(tab_w, 32.0));

                let resp = ui.add(btn).on_hover_text(tip);
                if selected {
                    let rect = resp.rect;
                    let bar = egui::Rect::from_center_size(
                        egui::pos2(rect.center().x, rect.bottom() - 2.0),
                        egui::vec2(18.0, 2.5),
                    );
                    ui.painter()
                        .rect_filled(bar, egui::CornerRadius::same(2), accent);
                }
                if resp.clicked() {
                    self.prev_tab = t;
                    self.tab = t;
                    self.search.clear();
                    self.focus_search = true;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;

                let close = egui::Button::new(
                    egui::RichText::new("✕")
                        .size(13.5)
                        .color(egui::Color32::from_gray(180)),
                )
                .fill(egui::Color32::TRANSPARENT)
                .corner_radius(egui::CornerRadius::same(8))
                .min_size(egui::vec2(30.0, 30.0));
                if ui.add(close).on_hover_text("Hide (Esc)").clicked() {
                    self.hide_window(&ctx);
                }

                let in_settings = self.tab == Tab::Settings;
                let gear_fill = if in_settings {
                    accent.linear_multiply(0.35)
                } else {
                    egui::Color32::TRANSPARENT
                };
                let gear = egui::Button::new(egui::RichText::new("⚙").size(15.5))
                    .fill(gear_fill)
                    .corner_radius(egui::CornerRadius::same(8))
                    .min_size(egui::vec2(30.0, 30.0));
                if ui.add(gear).on_hover_text("Settings").clicked() {
                    if in_settings {
                        self.tab = self.prev_tab;
                        self.focus_search = true;
                    } else {
                        self.prev_tab = self.tab;
                        self.tab = Tab::Settings;
                    }
                }
            });
        });

        if self.tab == Tab::Settings {
            return;
        }

        ui.add_space(8.0);

        // Polished pill-style search bar
        let hint = match self.tab {
            Tab::Emoji => "Search all 1,800+ emojis & combos...",
            Tab::Gif => "Search GIPHY...",
            Tab::Kaomoji => "Search ASCII emotes & kaomoji...",
            Tab::Symbols => "Search symbols...",
            Tab::Clipboard => "Filter clipboard history...",
            Tab::Settings => "",
        };

        let search_frame = egui::Frame::NONE
            .fill(egui::Color32::from_rgb(36, 36, 44))
            .corner_radius(egui::CornerRadius::same(10))
            .stroke(egui::Stroke::new(
                1.0,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            ))
            .inner_margin(egui::Margin::symmetric(10, 6));

        search_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("🔍")
                        .size(13.0)
                        .color(egui::Color32::from_gray(145)),
                );
                let has_text = !self.search.is_empty();
                let edit_w = (ui.available_width() - if has_text { 24.0 } else { 4.0 }).max(40.0);
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text(hint)
                        .frame(egui::Frame::NONE)
                        .desired_width(edit_w),
                );
                if self.focus_search {
                    resp.request_focus();
                    self.focus_search = false;
                }
                if has_text {
                    let clear = egui::Button::new(
                        egui::RichText::new("✕")
                            .size(11.5)
                            .color(egui::Color32::from_gray(165)),
                    )
                    .fill(egui::Color32::TRANSPARENT)
                    .min_size(egui::vec2(20.0, 20.0));
                    if ui.add(clear).on_hover_text("Clear search").clicked() {
                        self.search.clear();
                        self.focus_search = true;
                    }
                }
            });
        });
    }

    fn render_footer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui
                .checkbox(&mut self.settings.auto_paste, "Auto-paste")
                .changed()
            {
                self.settings.save();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(14.0);
                if let Some((msg, at)) = &self.toast {
                    if at.elapsed() < Duration::from_secs(2) {
                        ui.label(
                            egui::RichText::new(msg)
                                .small()
                                .color(egui::Color32::from_rgb(134, 239, 172)),
                        );
                        return;
                    }
                }
                ui.label(
                    egui::RichText::new(format!(
                        "{}%  •  Ctrl +/-",
                        (self.settings.ui_scale * 100.0).round() as i32
                    ))
                    .small()
                    .color(egui::Color32::from_gray(120)),
                );
            });
        });
    }

    fn render_emoji_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let query = self.search.trim().to_lowercase();

        if query.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                if pill_icon_btn(ui, "🌐", self.emoji_filter == EmojiFilter::All, "All emojis (1,800+)", self.settings.accent.color()) {
                    self.emoji_filter = EmojiFilter::All;
                }
                if pill_icon_btn(ui, "✨", self.emoji_filter == EmojiFilter::Combos, "Emoji Combos", self.settings.accent.color()) {
                    self.emoji_filter = EmojiFilter::Combos;
                }
                for (idx, (_, icon, name)) in EMOJI_GROUPS.iter().enumerate() {
                    let selected = self.emoji_filter == EmojiFilter::Group(idx);
                    if pill_icon_btn(ui, icon, selected, name, self.settings.accent.color()) {
                        self.emoji_filter = EmojiFilter::Group(idx);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let current = SKIN_TONE_SWATCHES[self.skin_tone_idx];
                    let btn = egui::Button::new(egui::RichText::new(current).size(15.0))
                        .fill(egui::Color32::from_rgb(42, 42, 50))
                        .corner_radius(egui::CornerRadius::same(8))
                        .min_size(egui::vec2(30.0, 28.0));
                    if ui.add(btn).on_hover_text("Cycle skin tone").clicked() {
                        self.skin_tone_idx = (self.skin_tone_idx + 1) % SKIN_TONE_SWATCHES.len();
                    }
                });
            });
            ui.add_space(4.0);
            ui.separator();
        }

        let mut picked: Option<String> = None;

        if query.is_empty() && !self.recents.emojis.is_empty() {
            ui.label(
                egui::RichText::new("Recently used")
                    .small()
                    .color(egui::Color32::from_gray(145)),
            );
            let cell = 36.0_f32;
            let gap = 4.0_f32;
            let avail_w = (ui.available_width() - 6.0).max(cell);
            let max_recent = (((avail_w + gap) / (cell + gap)).floor() as usize).max(1);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                for em in self.recents.emojis.iter().take(max_recent) {
                    if emoji_tile(ui, em, cell, None) {
                        picked = Some(em.clone());
                    }
                }
            });
            ui.separator();
        }

        if query.is_empty() && self.emoji_filter == EmojiFilter::Combos {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for (combo, kw) in EMOJI_COMBOS {
                        let btn = egui::Button::new(egui::RichText::new(*combo).size(18.0))
                            .fill(egui::Color32::from_rgb(40, 40, 48))
                            .corner_radius(egui::CornerRadius::same(8))
                            .min_size(egui::vec2(78.0, 38.0));
                        if ui.add(btn).on_hover_text(*kw).clicked() {
                            picked = Some((*combo).to_owned());
                        }
                    }
                });
            });
        } else {
            if !query.is_empty() {
                let matched_combos: Vec<(&str, &str)> = EMOJI_COMBOS
                    .iter()
                    .copied()
                    .filter(|(c, kw)| kw.contains(&query) || c.contains(&query))
                    .collect();
                if !matched_combos.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                        for (combo, kw) in matched_combos.into_iter().take(6) {
                            let btn = egui::Button::new(egui::RichText::new(combo).size(16.0))
                                .fill(egui::Color32::from_rgb(40, 40, 48))
                                .corner_radius(egui::CornerRadius::same(8));
                            if ui.add(btn).on_hover_text(kw).clicked() {
                                picked = Some(combo.to_owned());
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            }

            let list: Vec<&'static emojis::Emoji> = if !query.is_empty() {
                emojis::iter()
                    .filter(|e| {
                        e.name().to_lowercase().contains(&query)
                            || e.shortcodes().any(|s| s.to_lowercase().contains(&query))
                    })
                    .collect()
            } else {
                match self.emoji_filter {
                    EmojiFilter::All => emojis::iter().collect(),
                    EmojiFilter::Group(idx) => EMOJI_GROUPS[idx].0.emojis().collect(),
                    EmojiFilter::Combos => Vec::new(),
                }
            };

            let heading = if !query.is_empty() {
                format!("{} matches", list.len())
            } else {
                match self.emoji_filter {
                    EmojiFilter::All => format!("All emojis ({})", list.len()),
                    EmojiFilter::Group(idx) => {
                        format!("{} ({})", EMOJI_GROUPS[idx].2, list.len())
                    }
                    EmojiFilter::Combos => "Combos".to_owned(),
                }
            };
            ui.label(
                egui::RichText::new(heading)
                    .small()
                    .color(egui::Color32::from_gray(145)),
            );

            let cell = 42.0_f32;
            let gap = 4.0_f32;
            let avail_w = (ui.available_width() - 8.0).max(cell);
            let cols = (((avail_w + gap) / (cell + gap)).floor() as usize).max(1);
            let row_count = list.len().div_ceil(cols);

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(ui, cell + gap, row_count, |ui, row_range| {
                    for row in row_range {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                            let start = row * cols;
                            let end = (start + cols).min(list.len());
                            for em in &list[start..end] {
                                let glyph = apply_skin_tone(em, self.skin_tone_idx);
                                let tip = match em.shortcode() {
                                    Some(sc) => format!("{}  (:{sc}:)", em.name()),
                                    None => em.name().to_owned(),
                                };
                                if emoji_tile(ui, glyph, cell, Some(&tip)) {
                                    picked = Some(glyph.to_owned());
                                }
                            }
                        });
                    }
                });
            }
        if let Some(em) = picked {
            self.recents.push_emoji(&em);
            self.commit_text(&ctx, &em);
        }
    }

    fn render_gif_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();

        if let Some(err) = &self.gif_error {
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(240, 178, 98)));
                ui.add_space(10.0);
                if ui.button("Open Settings (⚙)").clicked() {
                    self.prev_tab = Tab::Gif;
                    self.tab = Tab::Settings;
                }
            });
            return;
        }

        if self.gif_loading && self.gif_tiles.is_empty() {
            ui.add_space(28.0);
            ui.vertical_centered(|ui| {
                ui.spinner();
                ui.add_space(6.0);
                ui.label("Loading GIFs...");
            });
            return;
        }

        let mut picked_media: Option<(String, String)> = None;
        let mut picked_url: Option<String> = None;
        let mut min_next_repaint = Duration::from_millis(200);

        egui::ScrollArea::vertical().show(ui, |ui| {
            let col_w = ((ui.available_width() - 8.0) / 2.0).max(120.0);

            egui::Grid::new("gif_grid")
                .num_columns(2)
                .spacing([8.0, 8.0])
                .show(ui, |ui| {
                    for (idx, tile) in self.gif_tiles.iter_mut().enumerate() {
                        if tile.textures.is_empty() {
                            continue;
                        }

                        let (_, dur) = &tile.textures[tile.frame_idx];
                        if tile.last_advance.elapsed() >= *dur {
                            tile.frame_idx = (tile.frame_idx + 1) % tile.textures.len();
                            tile.last_advance = Instant::now();
                        }
                        min_next_repaint = min_next_repaint.min(*dur);

                        let tex = &tile.textures[tile.frame_idx].0;
                        let sized = egui::load::SizedTexture::from_handle(tex);
                        let img = egui::Image::from_texture(sized)
                            .max_size(egui::vec2(col_w, 120.0))
                            .corner_radius(egui::CornerRadius::same(10))
                            .sense(egui::Sense::click());

                        let tip = format!(
                            "{}\nLeft-click: paste GIF  •  Right-click: copy link",
                            tile.title
                        );
                        let resp = ui.add(img).on_hover_text(tip);
                        if resp.clicked() {
                            if self.settings.gif_paste_mode == GifPasteMode::Link {
                                picked_url = Some(tile.share_url.clone());
                            } else {
                                picked_media = Some((tile.id.clone(), tile.share_url.clone()));
                            }
                        } else if resp.secondary_clicked() {
                            picked_url = Some(tile.share_url.clone());
                        }

                        if idx % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
        });

        if !self.gif_tiles.is_empty() {
            ctx.request_repaint_after(min_next_repaint);
        }

        if let Some((id, url)) = picked_media {
            let raw_mime = self.settings.gif_paste_mode == GifPasteMode::RawGif;
            self.clipboard.copy_gif_from_url(
                id,
                url,
                raw_mime,
                self.settings.auto_paste,
                self.settings.auto_paste_delay_ms,
            );
            self.set_toast("Pasting GIF media...");
            if self.settings.hide_on_copy {
                self.hide_window(&ctx);
            }
        } else if let Some(url) = picked_url {
            self.commit_text(&ctx, &url);
        }
    }
    // fn render_gif_tab(&mut self, ui: &mut egui::Ui) {
    //     let ctx = ui.ctx().clone();

    //     if let Some(err) = &self.gif_error {
    //         ui.add_space(24.0);
    //         ui.vertical_centered(|ui| {
    //             ui.label(egui::RichText::new(err).color(egui::Color32::from_rgb(240, 178, 98)));
    //             ui.add_space(10.0);
    //             if ui.button("Open Settings (⚙)").clicked() {
    //                 self.prev_tab = Tab::Gif;
    //                 self.tab = Tab::Settings;
    //             }
    //         });
    //         return;
    //     }

    //     if self.gif_loading && self.gif_tiles.is_empty() {
    //         ui.add_space(28.0);
    //         ui.vertical_centered(|ui| {
    //             ui.spinner();
    //             ui.add_space(6.0);
    //             ui.label("Loading GIFs...");
    //         });
    //         return;
    //     }

    //     let mut picked_url: Option<String> = None;
    //     let mut min_next_repaint = Duration::from_millis(200);

    //     egui::ScrollArea::vertical().show(ui, |ui| {
    //         let col_w = ((ui.available_width() - 8.0) / 2.0).max(120.0);

    //         egui::Grid::new("gif_grid")
    //             .num_columns(2)
    //             .spacing([8.0, 8.0])
    //             .show(ui, |ui| {
    //                 for (idx, tile) in self.gif_tiles.iter_mut().enumerate() {
    //                     if tile.textures.is_empty() {
    //                         continue;
    //                     }

    //                     let (_, dur) = &tile.textures[tile.frame_idx];
    //                     if tile.last_advance.elapsed() >= *dur {
    //                         tile.frame_idx = (tile.frame_idx + 1) % tile.textures.len();
    //                         tile.last_advance = Instant::now();
    //                     }
    //                     min_next_repaint = min_next_repaint.min(*dur);

    //                     let tex = &tile.textures[tile.frame_idx].0;
    //                     let sized = egui::load::SizedTexture::from_handle(tex);
    //                     let img = egui::Image::from_texture(sized)
    //                         .max_size(egui::vec2(col_w, 120.0))
    //                         .corner_radius(egui::CornerRadius::same(10))
    //                         .sense(egui::Sense::click());

    //                     if ui.add(img).on_hover_text(&tile.title).clicked() {
    //                         picked_url = Some(tile.share_url.clone());
    //                     }

    //                     if idx % 2 == 1 {
    //                         ui.end_row();
    //                     }
    //                 }
    //             });
    //     });

    //     if !self.gif_tiles.is_empty() {
    //         ctx.request_repaint_after(min_next_repaint);
    //     }

    //     if let Some(url) = picked_url {
    //         self.commit_text(&ctx, &url);
    //     }
    // }

    fn render_kaomoji_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let query = self.search.trim().to_lowercase();
        let accent = self.settings.accent.color();

        if query.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                if pill_text_btn(ui, "All", self.kaomoji_cat_idx.is_none(), accent) {
                    self.kaomoji_cat_idx = None;
                }
                for (idx, cat) in KAOMOJI_CATEGORIES.iter().enumerate() {
                    if pill_text_btn(ui, cat.name, self.kaomoji_cat_idx == Some(idx), accent) {
                        self.kaomoji_cat_idx = Some(idx);
                    }
                }
            });
            ui.add_space(4.0);
            ui.separator();
        }

        let mut picked: Option<String> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            if query.is_empty() && !self.recents.kaomoji.is_empty() {
                ui.label(
                    egui::RichText::new("Recently used")
                        .small()
                        .color(egui::Color32::from_gray(145)),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    for face in self.recents.kaomoji.iter().take(8) {
                        let btn = egui::Button::new(egui::RichText::new(face).size(14.0))
                            .fill(egui::Color32::from_rgb(46, 46, 56))
                            .corner_radius(egui::CornerRadius::same(8))
                            .min_size(egui::vec2(54.0, 32.0));
                        if ui.add(btn).clicked() {
                            picked = Some(face.clone());
                        }
                    }
                });
                ui.add_space(6.0);
            }

            let items: Vec<(&str, &str)> = if !query.is_empty() {
                KAOMOJI_CATEGORIES
                    .iter()
                    .flat_map(|c| c.items.iter().copied())
                    .filter(|(k, kw)| {
                        kw.to_lowercase().contains(&query) || k.to_lowercase().contains(&query)
                    })
                    .collect()
            } else if let Some(idx) = self.kaomoji_cat_idx {
                KAOMOJI_CATEGORIES[idx].items.iter().copied().collect()
            } else {
                KAOMOJI_CATEGORIES
                    .iter()
                    .flat_map(|c| c.items.iter().copied())
                    .collect()
            };

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for (face, kw) in items {
                    let btn = egui::Button::new(egui::RichText::new(face).size(14.5))
                        .fill(egui::Color32::from_rgb(40, 40, 48))
                        .corner_radius(egui::CornerRadius::same(8))
                        .min_size(egui::vec2(62.0, 34.0));
                    if ui.add(btn).on_hover_text(kw).clicked() {
                        picked = Some(face.to_owned());
                    }
                }
            });
        });

        if let Some(val) = picked {
            self.recents.push_kaomoji(&val);
            self.commit_text(&ctx, &val);
        }
    }

    fn render_symbols_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let query = self.search.trim().to_lowercase();
        let accent = self.settings.accent.color();

        if query.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for (idx, cat) in SYMBOL_CATEGORIES.iter().enumerate() {
                    let label = format!("{} {}", cat.icon, cat.name);
                    if pill_text_btn(ui, &label, self.symbol_cat_idx == idx, accent) {
                        self.symbol_cat_idx = idx;
                    }
                }
            });
            ui.add_space(4.0);
            ui.separator();
        }

        let mut picked: Option<String> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            let items: Vec<(&str, &str)> = if query.is_empty() {
                SYMBOL_CATEGORIES[self.symbol_cat_idx]
                    .items
                    .iter()
                    .copied()
                    .collect()
            } else {
                SYMBOL_CATEGORIES
                    .iter()
                    .flat_map(|c| c.items.iter().copied())
                    .filter(|(sym, kw)| kw.contains(&query) || sym.contains(&query))
                    .collect()
            };

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                for (sym, kw) in items {
                    let btn = egui::Button::new(egui::RichText::new(sym).size(20.0))
                        .fill(egui::Color32::from_rgb(40, 40, 48))
                        .corner_radius(egui::CornerRadius::same(8))
                        .min_size(egui::vec2(42.0, 42.0));
                    if ui.add(btn).on_hover_text(kw).clicked() {
                        picked = Some(sym.to_owned());
                    }
                }
            });
        });

        if let Some(val) = picked {
            self.recents.push_symbol(&val);
            self.commit_text(&ctx, &val);
        }
    }

    fn render_clipboard_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let query = self.search.trim().to_lowercase();
        let accent = self.settings.accent.color();

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Clipboard").strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let clear = egui::Button::new(egui::RichText::new("Clear unpinned").small())
                    .fill(egui::Color32::from_rgb(42, 42, 50))
                    .corner_radius(egui::CornerRadius::same(7));
                if ui.add(clear).clicked() {
                    self.clipboard.clear_unpinned();
                    self.set_toast("Cleared unpinned items");
                }
            });
        });
        ui.add_space(6.0);

        let items: Vec<ClipItem> = self
            .clipboard
            .state
            .lock()
            .map(|g| g.items.clone())
            .unwrap_or_default();

        let mut filtered: Vec<ClipItem> = items
            .into_iter()
            .filter(|item| {
                if query.is_empty() {
                    return true;
                }
                match &item.content {
                    ClipContent::Text(t) => t.to_lowercase().contains(&query),
                    ClipContent::Image { .. } => "image".contains(&query),
                }
            })
            .collect();
        filtered.sort_by_key(|i| !i.pinned);

        if filtered.is_empty() {
            ui.add_space(36.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("Nothing here yet. Copy text, a color, a link, or an image!")
                        .color(egui::Color32::from_gray(140)),
                );
            });
            return;
        }

        let mut action_copy: Option<ClipItem> = None;
        let mut action_pin: Option<u64> = None;
        let mut action_del: Option<u64> = None;
        let mut smart_copy: Option<(String, &'static str)> = None;
        let mut smart_open: Option<String> = None;

        let card_pad = if self.settings.compact_cards { 7 } else { 10 };
        let preview_lines = if self.settings.compact_cards { 2 } else { 3 };

        egui::ScrollArea::vertical().show(ui, |ui| {
            for item in &filtered {
                let smart_info = if self.settings.smart_actions {
                    match &item.content {
                        ClipContent::Text(t) => smart::detect(t),
                        ClipContent::Image { .. } => None,
                    }
                } else {
                    None
                };

                let mut sub_button_clicked = false;

                let card = egui::Frame::NONE
                    .fill(egui::Color32::from_rgb(38, 38, 46))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(card_pad))
                    .stroke(egui::Stroke::new(
                        1.0,
                        if item.pinned {
                            accent
                        } else {
                            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18)
                        },
                    ));

                let resp = card
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_max_width((ui.available_width() - 62.0).max(80.0));
                                match &item.content {
                                    ClipContent::Text(text) => {
                                        let preview: String = text
                                            .lines()
                                            .take(preview_lines)
                                            .collect::<Vec<_>>()
                                            .join("\n")
                                            .chars()
                                            .take(180)
                                            .collect();
                                        ui.add(egui::Label::new(preview).wrap());
                                    }
                                    ClipContent::Image {
                                        path,
                                        width,
                                        height,
                                    } => {
                                        let tex = self.clip_textures.entry(item.hash).or_insert_with(
                                            || load_png_texture(&ctx, item.hash, path),
                                        );
                                        let sized = egui::load::SizedTexture::from_handle(tex);
                                        ui.add(
                                            egui::Image::from_texture(sized)
                                                .max_size(egui::vec2((ui.available_width() - 8.0).clamp(80.0, 250.0), 96.0))
                                                .corner_radius(egui::CornerRadius::same(6)),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!("{width} × {height} px"))
                                                .small()
                                                .color(egui::Color32::from_gray(145)),
                                        );
                                    }
                                }
                            });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let del_btn = egui::Button::new("🗑")
                                    .fill(egui::Color32::TRANSPARENT)
                                    .corner_radius(egui::CornerRadius::same(6));
                                if ui.add(del_btn).on_hover_text("Delete").clicked() {
                                    action_del = Some(item.id);
                                    sub_button_clicked = true;
                                }

                                let pin_icon = if item.pinned { "📌" } else { "📍" };
                                let pin_btn = egui::Button::new(pin_icon)
                                    .fill(egui::Color32::TRANSPARENT)
                                    .corner_radius(egui::CornerRadius::same(6));
                                if ui
                                    .add(pin_btn)
                                    .on_hover_text(if item.pinned { "Unpin" } else { "Pin" })
                                    .clicked()
                                {
                                    action_pin = Some(item.id);
                                    sub_button_clicked = true;
                                }
                            });
                        });

                        // Smart Actions bar (Colors, Links, Emails, JSON, Paths, Phones)
                        if let Some(info) = smart_info {
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);

                                if let Some([r, g, b, a]) = info.swatch {
                                    let (swatch_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(16.0, 16.0),
                                        egui::Sense::hover(),
                                    );
                                    let col = egui::Color32::from_rgba_unmultiplied(r, g, b, a);
                                    ui.painter().rect_filled(
                                        swatch_rect,
                                        egui::CornerRadius::same(4),
                                        col,
                                    );
                                    ui.painter().rect_stroke(
                                        swatch_rect,
                                        egui::CornerRadius::same(4),
                                        egui::Stroke::new(
                                            1.0,
                                            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 80),
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                }

                                let badge_frame = egui::Frame::NONE
                                    .fill(accent.linear_multiply(0.24))
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(6, 2));
                                badge_frame.show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(info.badge)
                                            .small()
                                            .strong()
                                            .color(egui::Color32::from_gray(235)),
                                    );
                                });

                                for act in info.actions {
                                    match act {
                                        SmartAction::OpenExternal { label, target } => {
                                            let btn = egui::Button::new(
                                                egui::RichText::new(format!("↗ {label}")).small(),
                                            )
                                            .fill(egui::Color32::from_rgb(52, 52, 64))
                                            .corner_radius(egui::CornerRadius::same(6));
                                            if ui.add(btn).clicked() {
                                                smart_open = Some(target);
                                                sub_button_clicked = true;
                                            }
                                        }
                                        SmartAction::CopyValue { label, value } => {
                                            let btn = egui::Button::new(
                                                egui::RichText::new(label).small(),
                                            )
                                            .fill(egui::Color32::from_rgb(52, 52, 64))
                                            .corner_radius(egui::CornerRadius::same(6));
                                            if ui.add(btn).clicked() {
                                                smart_copy = Some((value, label));
                                                sub_button_clicked = true;
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    })
                    .response;

                if resp.interact(egui::Sense::click()).clicked() && !sub_button_clicked {
                    action_copy = Some(item.clone());
                }

                ui.add_space(6.0);
            }
        });

        if let Some(id) = action_pin {
            self.clipboard.toggle_pin(id);
        }
        if let Some(id) = action_del {
            self.clipboard.delete_item(id);
        }
        if let Some((val, label)) = smart_copy {
            self.copy_smart_value(&val, label);
        }
        if let Some(target) = smart_open {
            smart::open_external(&target);
            self.set_toast("Opened externally");
        }
        if let Some(item) = action_copy {
            self.commit_clip_item(&ctx, &item);
        }
    }

    fn render_settings_tab(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        let accent = self.settings.accent.color();

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Settings").size(16.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let done = egui::Button::new("Done")
                    .fill(accent)
                    .corner_radius(egui::CornerRadius::same(8));
                if ui.add(done).clicked() {
                    self.tab = self.prev_tab;
                    self.focus_search = true;
                }
            });
        });
        ui.add_space(6.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            // 1. UI Scale
            settings_card(ui, "Display & UI Scale", |ui| {
                ui.horizontal(|ui| {
                    ui.label("Scale");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("+").clicked() {
                            self.set_scale(self.settings.ui_scale + 0.05);
                        }
                        ui.label(
                            egui::RichText::new(format!(
                                "{}%",
                                (self.pending_scale * 100.0).round() as i32
                            ))
                            .strong(),
                        );
                        if ui.button("−").clicked() {
                            self.set_scale(self.settings.ui_scale - 0.05);
                        }
                    });
                });

                let slider = ui.add(
                    egui::Slider::new(&mut self.pending_scale, 0.80..=1.50)
                        .step_by(0.05)
                        .show_value(false),
                );
                if slider.drag_stopped() || slider.lost_focus() {
                    self.set_scale(self.pending_scale);
                }

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                    for (label, val) in [
                        ("85%", 0.85_f32),
                        ("100%", 1.00),
                        ("115%", 1.15),
                        ("130%", 1.30),
                        ("150%", 1.50),
                    ] {
                        let active = (self.settings.ui_scale - val).abs() < 0.01;
                        if pill_text_btn(ui, label, active, accent) {
                            self.set_scale(val);
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // 2. Appearance
            settings_card(ui, "Appearance", |ui| {
                ui.label("Accent color");
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for &preset in AccentPreset::ALL {
                        let selected = self.settings.accent == preset;
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
                        ui.painter().rect_filled(
                            rect,
                            egui::CornerRadius::same(12),
                            preset.color(),
                        );
                        if selected {
                            ui.painter().rect_stroke(
                                rect.expand(2.0),
                                egui::CornerRadius::same(14),
                                egui::Stroke::new(2.0, egui::Color32::WHITE),
                                egui::StrokeKind::Outside,
                            );
                        }
                        if resp.on_hover_text(preset.name()).clicked() {
                            self.settings.accent = preset;
                            self.theme_dirty = true;
                            changed = true;
                        }
                    }
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Panel opacity");
                    let resp = ui.add(
                        egui::Slider::new(&mut self.settings.opacity, 0.72..=1.00)
                            .step_by(0.02)
                            .custom_formatter(|v, _| format!("{}%", (v * 100.0).round() as i32)),
                    );
                    if resp.changed() {
                        self.theme_dirty = true;
                        changed = true;
                    }
                });

                if ui
                    .checkbox(&mut self.settings.compact_cards, "Compact clipboard cards")
                    .changed()
                {
                    changed = true;
                }
            });

            ui.add_space(8.0);

            // 3. Clipboard & Smart Actions
            settings_card(ui, "Clipboard & Smart Actions", |ui| {
                if ui
                    .checkbox(
                        &mut self.settings.smart_actions,
                        "Smart actions (colors, links, email, JSON, paths)",
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(
                        &mut self.settings.hide_on_copy,
                        "Hide panel automatically after selecting an item",
                    )
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(&mut self.settings.auto_paste, "Auto-paste (simulate Ctrl+V)")
                    .changed()
                {
                    changed = true;
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Auto-paste delay");
                    if ui
                        .add(
                            egui::Slider::new(&mut self.settings.auto_paste_delay_ms, 30..=300)
                                .suffix(" ms"),
                        )
                        .changed()
                    {
                        changed = true;
                    }
                });

                ui.horizontal(|ui| {
                    ui.label("Max history items");
                    if ui
                        .add(egui::Slider::new(
                            &mut self.settings.max_clipboard_items,
                            20..=200,
                        ))
                        .changed()
                    {
                        self.clipboard
                            .set_max_items(self.settings.max_clipboard_items);
                        changed = true;
                    }
                });
            });

            ui.add_space(8.0);

            // 4. GIF API Key
            settings_card(ui, "GIF Search (GIPHY)", |ui| {
                ui.label(
                    egui::RichText::new("Optional: overrides GIPHY_API_KEY environment variable")
                        .small()
                        .color(egui::Color32::from_gray(145)),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let edit = egui::TextEdit::singleline(&mut self.settings.giphy_api_key)
                        .password(!self.show_api_key)
                        .hint_text("Paste GIPHY API key...")
                        .desired_width((ui.available_width() - 62.0).max(100.0));
                    if ui.add(edit).changed() {
                        self.gif_loaded_initial = false;
                        self.gif_error = None;
                        changed = true;
                    }
                    let eye = if self.show_api_key { "Hide" } else { "Show" };
                    if ui.button(eye).clicked() {
                        self.show_api_key = !self.show_api_key;
                    }
                });
            });
            ui.add_space(8.0);
                ui.label("Max content rating");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                    for &preset in GifRating::ALL {
                        let active = self.settings.gif_rating == preset;
                        if pill_text_btn(ui, preset.label(), active, accent) {
                            self.settings.gif_rating = preset;
                            self.gif_loaded_initial = false;
                            self.gif_error = None;
                            changed = true;
                        }
                    }
                });
            ui.add_space(8.0);
                ui.label("Paste mode");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                    for &mode in GifPasteMode::ALL {
                        let active = self.settings.gif_paste_mode == mode;
                        if pill_text_btn(ui, mode.label(), active, accent) {
                            self.settings.gif_paste_mode = mode;
                            changed = true;
                        }
                    }
                });
            ui.add_space(8.0);

            // 5. Maintenance
            settings_card(ui, "Data & Reset", |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Open data folder").clicked() {
                        smart::open_external(&app_data_dir().to_string_lossy());
                    }
                    if ui.button("Clear recents").clicked() {
                        self.recents = RecentsStore::default();
                        let _ = std::fs::remove_file(app_data_dir().join("recents.json"));
                        self.set_toast("Cleared recents");
                    }
                    if ui.button("Reset defaults").clicked() {
                        let keep_key = self.settings.giphy_api_key.clone();
                        self.settings = AppSettings {
                            giphy_api_key: keep_key,
                            ..AppSettings::default()
                        };
                        self.pending_scale = self.settings.ui_scale;
                        self.clipboard
                            .set_max_items(self.settings.max_clipboard_items);
                        self.theme_dirty = true;
                        changed = true;
                        self.set_toast("Settings reset");
                    }
                });
            });
        });

        if changed {
            self.settings.sanitize();
            self.settings.save();
        }
    }
}

impl eframe::App for WinPanelApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_ipc(&ctx);
        if !self.visible_flag.load(Ordering::Relaxed) {
            if self.enforce_hidden_frames > 0 {
                self.enforce_hidden_frames -= 1;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            return;
        }
        self.handle_shortcuts(&ctx);
        self.poll_gif_events(&ctx);

        if self.theme_dirty {
            apply_polished_theme(&ctx, &self.settings);
            self.theme_dirty = false;
        }
        if (self.applied_scale - self.settings.ui_scale).abs() > 0.001 {
            ctx.set_zoom_factor(self.settings.ui_scale);
            self.applied_scale = self.settings.ui_scale;
        }

        let shell_rect = ctx.viewport_rect().shrink(1.0);
        let alpha = (self.settings.opacity * 255.0).round() as u8;
        let panel_bg = egui::Color32::from_rgba_unmultiplied(24, 24, 30, alpha);

        // Paint rounded background strictly inside the real viewport bounds
        ui.painter()
        .rect_filled(shell_rect, egui::CornerRadius::same(14), panel_bg);

        egui::Panel::top("inner_header")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 12,
                bottom: 8,
            }))
            .show(ui, |ui| {
                self.render_header(ui);
            });

        egui::Panel::bottom("inner_footer")
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 6,
                bottom: 10,
            }))
            .show(ui, |ui| {
                self.render_footer(ui);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.inner_margin(egui::Margin {
                left: 14,
                right: 14,
                top: 6,
                bottom: 4,
            }))
            .show(ui, |ui| match self.tab {
                Tab::Emoji => self.render_emoji_tab(ui),
                Tab::Gif => self.render_gif_tab(ui),
                Tab::Kaomoji => self.render_kaomoji_tab(ui),
                Tab::Symbols => self.render_symbols_tab(ui),
                Tab::Clipboard => self.render_clipboard_tab(ui),
                Tab::Settings => self.render_settings_tab(ui),
            });
        // Paint the 1px rounded border on top of the panels
        ui.painter().rect_stroke(
            shell_rect,
            egui::CornerRadius::same(14),
            egui::Stroke::new(
                1.0,
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 28),
            ),
            egui::StrokeKind::Inside,
        );
        // // Paint the 1px rounded border on top so nothing can break the edge
        // ctx.layer_painter(egui::LayerId::new(
        //     egui::Order::Foreground,
        //     egui::Id::new("winpanel_border"),
        // ))
        // .rect_stroke(
        //     shell_rect,
        //     egui::CornerRadius::same(14),
        //     egui::Stroke::new(
        //         1.0,
        //         egui::Color32::from_rgba_unmultiplied(255, 255, 255, 28),
        //     ),
        //     egui::StrokeKind::Inside,
        // );

        handle_window_resize(&ctx);
    }
}

fn emoji_tile(ui: &mut egui::Ui, glyph: &str, size: f32, tooltip: Option<&str>) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    if resp.is_pointer_button_down_on() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(8),
            egui::Color32::from_rgb(72, 72, 88),
        );
    } else if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(8),
            egui::Color32::from_rgb(56, 56, 70),
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(22.0),
        egui::Color32::WHITE,
    );
    if let Some(tip) = tooltip {
        resp.on_hover_text(tip).clicked()
    } else {
        resp.clicked()
    }
}

fn pill_icon_btn(
    ui: &mut egui::Ui,
    icon: &str,
    selected: bool,
    tooltip: &str,
    accent: egui::Color32,
) -> bool {
    let fill = if selected {
        accent
    } else {
        egui::Color32::TRANSPARENT
    };
    let btn = egui::Button::new(egui::RichText::new(icon).size(15.5))
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(8))
        .min_size(egui::vec2(30.0, 28.0));
    ui.add(btn).on_hover_text(tooltip).clicked()
}

fn pill_text_btn(ui: &mut egui::Ui, label: &str, selected: bool, accent: egui::Color32) -> bool {
    let fill = if selected {
        accent
    } else {
        egui::Color32::from_rgb(40, 40, 48)
    };
    let text_col = if selected {
        egui::Color32::WHITE
    } else {
        egui::Color32::from_gray(210)
    };
    let btn = egui::Button::new(egui::RichText::new(label).small().color(text_col))
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(8))
        .min_size(egui::vec2(0.0, 26.0));
    ui.add(btn).clicked()
}

fn settings_card(ui: &mut egui::Ui, title: &str, content: impl FnOnce(&mut egui::Ui)) {
    let frame = egui::Frame::NONE
        .fill(egui::Color32::from_rgb(34, 34, 42))
        .corner_radius(egui::CornerRadius::same(10))
        .stroke(egui::Stroke::new(
            1.0,
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 16),
        ))
        .inner_margin(egui::Margin::same(10));

    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            egui::RichText::new(title)
                .small()
                .strong()
                .color(egui::Color32::from_gray(175)),
        );
        ui.add_space(6.0);
        content(ui);
    });
}

fn load_png_texture(
    ctx: &egui::Context,
    hash: u64,
    path: &std::path::Path,
) -> egui::TextureHandle {
    let color_img = image::open(path)
        .map(|img| {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw())
        })
        .unwrap_or_else(|_| egui::ColorImage::new([1, 1], vec![egui::Color32::DARK_GRAY]));

    ctx.load_texture(
        format!("clip_{hash:016x}"),
        color_img,
        egui::TextureOptions::LINEAR,
    )
}

fn find_color_emoji_font() -> Option<Vec<u8>> {
    if let Ok(out) = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", "emoji"])
        .output()
    {
        if out.status.success() {
            let path = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !path.is_empty() {
                if let Ok(bytes) = std::fs::read(&path) {
                    return Some(bytes);
                }
            }
        }
    }

    let candidates = [
        "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(bytes);
        }
    }
    None
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    fonts
        .font_data
        .retain(|name, _| !name.to_lowercase().contains("emoji"));
    for family in fonts.families.values_mut() {
        family.retain(|name| !name.to_lowercase().contains("emoji"));
    }

    if let Some(bytes) = find_color_emoji_font() {
        fonts.font_data.insert(
            "noto_color_emoji".to_owned(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );

        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            let list = fonts.families.entry(family).or_default();
            let insert_at = list.len().min(1);
            list.insert(insert_at, "noto_color_emoji".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

fn apply_polished_theme(ctx: &egui::Context, settings: &AppSettings) {
    let accent = settings.accent.color();
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();

    style.spacing.scroll = egui::style::ScrollStyle::floating();
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.interaction.tooltip_delay = 0.25;

    let mut visuals = egui::Visuals::dark();
    visuals.window_corner_radius = egui::CornerRadius::same(14);
    visuals.panel_fill = egui::Color32::TRANSPARENT;
    visuals.extreme_bg_color = egui::Color32::from_rgb(32, 32, 40);
    visuals.selection.bg_fill = accent;

    // Subtle translucent hairlines instead of harsh gray dividers
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(
        1.0,
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18),
    );
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(44, 44, 54);
    visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(58, 58, 72);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(
        1.0,
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 36),
    );
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(8);

    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(72, 72, 88);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, accent);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(8);

    style.visuals = visuals;
    let style = Arc::new(style);
    ctx.set_style_of(egui::Theme::Dark, Arc::clone(&style));
    ctx.set_style_of(egui::Theme::Light, style);
}

fn handle_window_resize(ctx: &egui::Context) {
    let rect = ctx.viewport_rect();
    let edge = 6.0;
    let corner = 12.0;
    let br_corner = 18.0;

    // Subtle diagonal grip in the bottom-right corner
    let grip_painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        //egui::Id::new("resize_grip"),
        egui::Id::unique("resize_grip"),
    ));
    let grip_stroke = egui::Stroke::new(
        1.3,
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 70),
    );
    let br = rect.max - egui::vec2(6.0, 6.0);
    grip_painter.line_segment(
        [br - egui::vec2(9.0, 0.0), br - egui::vec2(0.0, 9.0)],
        grip_stroke,
    );
    grip_painter.line_segment(
        [br - egui::vec2(4.5, 0.0), br - egui::vec2(0.0, 4.5)],
        grip_stroke,
    );

    let (hover_pos, primary_pressed, dragging_other) = ctx.input(|i| {
        (
            i.pointer.hover_pos(),
            i.pointer.primary_pressed(),
            i.pointer.any_down() && !i.pointer.primary_pressed(),
        )
    });

    // Do not hijack pointer if the user is mid-drag on a slider or scrollbar
    let Some(pos) = hover_pos else {
        return;
    };
    if dragging_other {
        return;
    }

    let in_br = pos.x >= rect.right() - br_corner && pos.y >= rect.bottom() - br_corner;
    let left = pos.x <= rect.left() + edge;
    let right = pos.x >= rect.right() - edge;
    let top = pos.y <= rect.top() + edge;
    let bottom = pos.y >= rect.bottom() - edge;

    let near_left = pos.x <= rect.left() + corner;
    let near_right = pos.x >= rect.right() - corner;
    let near_top = pos.y <= rect.top() + corner;
    let near_bottom = pos.y >= rect.bottom() - corner;

    let hit = if in_br {
        Some((egui::ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe))
    } else if (left && near_top) || (top && near_left) {
        Some((egui::ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe))
    } else if (right && near_top) || (top && near_right) {
        Some((egui::ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw))
    } else if (left && near_bottom) || (bottom && near_left) {
        Some((egui::ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw))
    } else if left {
        Some((egui::ResizeDirection::West, egui::CursorIcon::ResizeHorizontal))
    } else if right {
        Some((egui::ResizeDirection::East, egui::CursorIcon::ResizeHorizontal))
    } else if top {
        Some((egui::ResizeDirection::North, egui::CursorIcon::ResizeVertical))
    } else if bottom {
        Some((egui::ResizeDirection::South, egui::CursorIcon::ResizeVertical))
    } else {
        None
    };

    if let Some((dir, cursor)) = hit {
        ctx.set_cursor_icon(cursor);
        if primary_pressed {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }
}