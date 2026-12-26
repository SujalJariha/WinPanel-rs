use std::borrow::Cow;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use arboard::{Clipboard, ImageData};
use serde::{Deserialize, Serialize};

const MAX_CACHED_GIFS: usize = 30;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClipContent {
    Text(String),
    Image {
        path: PathBuf,
        width: usize,
        height: usize,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipItem {
    pub id: u64,
    pub hash: u64,
    pub content: ClipContent,
    pub pinned: bool,
    pub timestamp: u64,
}

#[derive(Debug)]
pub struct ClipboardState {
    pub items: Vec<ClipItem>,
    pub last_seen_hash: u64,
    pub version: u64,
    pub max_items: usize,
}

enum WriteCmd {
    Text {
        text: String,
        auto_paste: bool,
        delay_ms: u64,
    },
    Image {
        path: PathBuf,
        auto_paste: bool,
        delay_ms: u64,
    },
    GifFile {
        path: PathBuf,
        raw_mime: bool,
        auto_paste: bool,
        delay_ms: u64,
    },
}

pub struct ClipboardManager {
    pub state: Arc<Mutex<ClipboardState>>,
    data_dir: PathBuf,
    writer_tx: mpsc::Sender<WriteCmd>,
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn app_data_dir() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    let dir = base.join("winpanel-rs");
    let _ = std::fs::create_dir_all(dir.join("images"));
    let _ = std::fs::create_dir_all(dir.join("gifs"));
    dir
}

impl ClipboardManager {
    pub fn start(egui_ctx: eframe::egui::Context, max_items: usize) -> Self {
        let data_dir = app_data_dir();
        let loaded = Self::load_from_disk(&data_dir);
        let initial_hash = loaded.first().map(|i| i.hash).unwrap_or(0);

        let state = Arc::new(Mutex::new(ClipboardState {
            items: loaded,
            last_seen_hash: initial_hash,
            version: 1,
            max_items: max_items.clamp(20, 200),
        }));

        // Dedicated persistent writer thread keeps X11/Wayland clipboard
        // ownership alive when serving file_list (text/uri-list) and images.
        let (writer_tx, writer_rx) = mpsc::channel::<WriteCmd>();
        std::thread::spawn(move || {
            let mut cb = Clipboard::new().ok();

            while let Ok(cmd) = writer_rx.recv() {
                if cb.is_none() {
                    cb = Clipboard::new().ok();
                }

                match cmd {
                    WriteCmd::Text {
                        text,
                        auto_paste,
                        delay_ms,
                    } => {
                        if let Some(c) = cb.as_mut() {
                            let _ = c.set_text(text);
                        }
                        if auto_paste {
                            trigger_auto_paste(delay_ms);
                        }
                    }
                    WriteCmd::Image {
                        path,
                        auto_paste,
                        delay_ms,
                    } => {
                        if let (Some(c), Ok(dyn_img)) = (cb.as_mut(), image::open(&path)) {
                            let rgba = dyn_img.to_rgba8();
                            let (w, h) = rgba.dimensions();
                            let img_data = ImageData {
                                width: w as usize,
                                height: h as usize,
                                bytes: Cow::Owned(rgba.into_raw()),
                            };
                            let _ = c.set_image(img_data);
                        }
                        if auto_paste {
                            trigger_auto_paste(delay_ms);
                        }
                    }
                    WriteCmd::GifFile {
                        path,
                        raw_mime,
                        auto_paste,
                        delay_ms,
                    } => {
                        let copied_raw = raw_mime && copy_raw_gif_mime(&path);
                        if !copied_raw {
                            if let Some(c) = cb.as_mut() {
                                let _ = c.set().file_list(&[path.as_path()]);
                            }
                        }
                        if auto_paste {
                            trigger_auto_paste(delay_ms);
                        }
                    }
                }
            }
        });

        let watcher_state = Arc::clone(&state);
        let watcher_dir = data_dir.clone();

        std::thread::spawn(move || {
            let mut cb = match Clipboard::new() {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("Clipboard init failed: {e}");
                    return;
                }
            };

            loop {
                std::thread::sleep(Duration::from_millis(350));

                if let Ok(text) = cb.get_text() {
                    if !text.trim().is_empty() {
                        let hash = fnv1a(text.as_bytes());
                        if Self::record_if_new(&watcher_state, &watcher_dir, hash, || {
                            Some(ClipContent::Text(text.clone()))
                        }) {
                            egui_ctx.request_repaint();
                        }
                        continue;
                    }
                }

                if let Ok(img) = cb.get_image() {
                    if !img.bytes.is_empty() && img.width > 0 && img.height > 0 {
                        let hash = fnv1a(&img.bytes);
                        if Self::record_if_new(&watcher_state, &watcher_dir, hash, || {
                            Self::save_rgba_png(&watcher_dir, hash, img.width, img.height, &img.bytes)
                                .map(|path| ClipContent::Image {
                                    path,
                                    width: img.width,
                                    height: img.height,
                                })
                        }) {
                            egui_ctx.request_repaint();
                        }
                    }
                }
            }
        });

        Self {
            state,
            data_dir,
            writer_tx,
        }
    }

    pub fn set_max_items(&self, max_items: usize) {
        if let Ok(mut guard) = self.state.lock() {
            guard.max_items = max_items.clamp(20, 200);
            Self::trim_locked(&mut guard);
            Self::save_to_disk(&self.data_dir, &guard.items);
        }
    }

    fn trim_locked(guard: &mut ClipboardState) {
        let limit = guard.max_items;
        while guard.items.len() > limit {
            if let Some(pos) = guard.items.iter().rposition(|i| !i.pinned) {
                let removed = guard.items.remove(pos);
                if let ClipContent::Image { path, .. } = removed.content {
                    let _ = std::fs::remove_file(path);
                }
            } else {
                break;
            }
        }
    }

    fn record_if_new<F>(
        state: &Arc<Mutex<ClipboardState>>,
        data_dir: &PathBuf,
        hash: u64,
        build_content: F,
    ) -> bool
    where
        F: FnOnce() -> Option<ClipContent>,
    {
        let Ok(mut guard) = state.lock() else {
            return false;
        };
        if guard.last_seen_hash == hash {
            return false;
        }
        guard.last_seen_hash = hash;

        if let Some(pos) = guard.items.iter().position(|item| item.hash == hash) {
            let mut existing = guard.items.remove(pos);
            existing.timestamp = now_secs();
            guard.items.insert(0, existing);
            guard.version += 1;
            Self::save_to_disk(data_dir, &guard.items);
            return true;
        }

        let Some(content) = build_content() else {
            return false;
        };

        let item = ClipItem {
            id: now_secs().wrapping_mul(1000) ^ (hash & 0xffff),
            hash,
            content,
            pinned: false,
            timestamp: now_secs(),
        };
        guard.items.insert(0, item);
        Self::trim_locked(&mut guard);

        guard.version += 1;
        Self::save_to_disk(data_dir, &guard.items);
        true
    }

    fn save_rgba_png(
        data_dir: &PathBuf,
        hash: u64,
        width: usize,
        height: usize,
        rgba: &[u8],
    ) -> Option<PathBuf> {
        let path = data_dir.join("images").join(format!("{hash:016x}.png"));
        if path.exists() {
            return Some(path);
        }
        let img = image::RgbaImage::from_raw(width as u32, height as u32, rgba.to_vec())?;
        img.save(&path).ok()?;
        Some(path)
    }

    pub fn copy_text(&self, text: &str, auto_paste: bool, delay_ms: u64) {
        let hash = fnv1a(text.as_bytes());
        if let Ok(mut guard) = self.state.lock() {
            guard.last_seen_hash = hash;
        }
        let _ = self.writer_tx.send(WriteCmd::Text {
            text: text.to_owned(),
            auto_paste,
            delay_ms,
        });
    }

    pub fn copy_item(&self, item: &ClipItem, auto_paste: bool, delay_ms: u64) {
        if let Ok(mut guard) = self.state.lock() {
            guard.last_seen_hash = item.hash;
        }
        match &item.content {
            ClipContent::Text(t) => {
                let _ = self.writer_tx.send(WriteCmd::Text {
                    text: t.clone(),
                    auto_paste,
                    delay_ms,
                });
            }
            ClipContent::Image { path, .. } => {
                let _ = self.writer_tx.send(WriteCmd::Image {
                    path: path.clone(),
                    auto_paste,
                    delay_ms,
                });
            }
        }
    }

    /// Downloads (or reuses cached) animated GIF and copies it as actual media.
    pub fn copy_gif_from_url(
        &self,
        id: String,
        url: String,
        raw_mime: bool,
        auto_paste: bool,
        delay_ms: u64,
    ) {
        let gifs_dir = self.data_dir.join("gifs");
        let writer_tx = self.writer_tx.clone();

        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&gifs_dir);
            let safe_id: String = id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            let file_stem = if safe_id.is_empty() {
                format!("{:016x}", fnv1a(url.as_bytes()))
            } else {
                safe_id
            };
            let path = gifs_dir.join(format!("{file_stem}.gif"));

            if !path.exists() {
                let Ok(client) = reqwest::blocking::Client::builder()
                    .timeout(Duration::from_secs(15))
                    .build()
                else {
                    return;
                };
                let Ok(bytes) = client.get(&url).send().and_then(|r| r.bytes()) else {
                    eprintln!("Failed to download GIF from {url}");
                    return;
                };

                let tmp = gifs_dir.join(format!("{file_stem}.gif.tmp"));
                if std::fs::write(&tmp, &bytes).is_err() || std::fs::rename(&tmp, &path).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                    return;
                }
                prune_gif_cache(&gifs_dir);
            }

            let abs_path = std::fs::canonicalize(&path).unwrap_or(path);
            let _ = writer_tx.send(WriteCmd::GifFile {
                path: abs_path,
                raw_mime,
                auto_paste,
                delay_ms,
            });
        });
    }

    pub fn toggle_pin(&self, id: u64) {
        if let Ok(mut guard) = self.state.lock() {
            if let Some(item) = guard.items.iter_mut().find(|i| i.id == id) {
                item.pinned = !item.pinned;
            }
            guard.version += 1;
            Self::save_to_disk(&self.data_dir, &guard.items);
        }
    }

    pub fn delete_item(&self, id: u64) {
        if let Ok(mut guard) = self.state.lock() {
            if let Some(pos) = guard.items.iter().position(|i| i.id == id) {
                let removed = guard.items.remove(pos);
                if let ClipContent::Image { path, .. } = removed.content {
                    let _ = std::fs::remove_file(path);
                }
                guard.version += 1;
                Self::save_to_disk(&self.data_dir, &guard.items);
            }
        }
    }

    pub fn clear_unpinned(&self) {
        if let Ok(mut guard) = self.state.lock() {
            let mut keep = Vec::new();
            for item in guard.items.drain(..) {
                if item.pinned {
                    keep.push(item);
                } else if let ClipContent::Image { path, .. } = item.content {
                    let _ = std::fs::remove_file(path);
                }
            }
            guard.items = keep;
            guard.version += 1;
            Self::save_to_disk(&self.data_dir, &guard.items);
        }
    }

    fn history_file(data_dir: &PathBuf) -> PathBuf {
        data_dir.join("clipboard_history.json")
    }

    fn load_from_disk(data_dir: &PathBuf) -> Vec<ClipItem> {
        let Ok(raw) = std::fs::read_to_string(Self::history_file(data_dir)) else {
            return Vec::new();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    fn save_to_disk(data_dir: &PathBuf, items: &[ClipItem]) {
        if let Ok(json) = serde_json::to_string_pretty(items) {
            let _ = std::fs::write(Self::history_file(data_dir), json);
        }
    }
}

fn copy_raw_gif_mime(path: &Path) -> bool {
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();

    if is_wayland {
        if let Ok(file) = File::open(path) {
            return Command::new("wl-copy")
                .args(["--type", "image/gif"])
                .stdin(Stdio::from(file))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
        }
        return false;
    }

    Command::new("xclip")
        .args(["-selection", "clipboard", "-t", "image/gif", "-i"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn prune_gif_cache(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(PathBuf, SystemTime)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|s| s.to_str()) != Some("gif") {
                return None;
            }
            let modified = e.metadata().ok()?.modified().unwrap_or(UNIX_EPOCH);
            Some((path, modified))
        })
        .collect();

    if files.len() <= MAX_CACHED_GIFS {
        return;
    }

    files.sort_by_key(|(_, m)| *m);
    let to_remove = files.len() - MAX_CACHED_GIFS;
    for (path, _) in files.into_iter().take(to_remove) {
        let _ = std::fs::remove_file(path);
    }
}

pub fn trigger_auto_paste(delay_ms: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(delay_ms));
        let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();

        if is_wayland {
            let _ = Command::new("wtype")
                .args(["-M", "ctrl", "-k", "v", "-m", "ctrl"])
                .status();
        } else {
            let _ = Command::new("xdotool")
                .args(["key", "--clearmodifiers", "ctrl+v"])
                .status();
        }
    });
}