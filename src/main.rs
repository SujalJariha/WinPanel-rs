mod app;
mod clipboard;
mod data;
mod gif;
mod icon;
mod settings;
mod smart;
mod tray;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Emoji,
    Gif,
    Kaomoji,
    Symbols,
    Clipboard,
    Settings,
}

impl Tab {
    fn from_arg(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "clipboard" | "clip" => Self::Clipboard,
            "gif" | "gifs" => Self::Gif,
            "kaomoji" => Self::Kaomoji,
            "symbols" | "symbol" => Self::Symbols,
            "settings" | "prefs" => Self::Settings,
            _ => Self::Emoji,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Emoji => "emoji",
            Self::Gif => "gif",
            Self::Kaomoji => "kaomoji",
            Self::Symbols => "symbols",
            Self::Clipboard => "clipboard",
            Self::Settings => "settings",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct IpcCommand {
    pub tab: Tab,
    pub toggle: bool,
}

pub fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    dir.join("winpanel-rs.sock")
}

pub fn dispatch_command(
    tx: &mpsc::Sender<IpcCommand>,
    ctx_holder: &Arc<Mutex<Option<egui::Context>>>,
    visible_flag: &Arc<AtomicBool>,
    cmd: IpcCommand,
) {
    let _ = tx.send(cmd);
    if let Some(ctx) = ctx_holder.lock().ok().and_then(|g| g.clone()) {
        let currently_visible = visible_flag.load(Ordering::Relaxed);
        if !currently_visible || !cmd.toggle {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        ctx.request_repaint();
    }
}

fn parse_args() -> (Tab, bool) {
    let args: Vec<String> = std::env::args().collect();
    let mut tab = Tab::Clipboard;
    let mut start_hidden = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--tab" | "-t" => {
                if let Some(val) = args.get(i + 1) {
                    tab = Tab::from_arg(val);
                    i += 1;
                }
            }
            "--daemon" | "--hidden" => start_hidden = true,
            _ => {}
        }
        i += 1;
    }
    (tab, start_hidden)
}

fn try_signal_existing_instance(tab: Tab) -> bool {
    let path = socket_path();
    if let Ok(mut stream) = UnixStream::connect(&path) {
        let _ = writeln!(stream, "toggle:{}", tab.as_str());
        return true;
    }
    let _ = std::fs::remove_file(&path);
    false
}

fn spawn_ipc_server(
    tx: mpsc::Sender<IpcCommand>,
    ctx_holder: Arc<Mutex<Option<egui::Context>>>,
    visible_flag: Arc<AtomicBool>,
) {
    let path = socket_path();
    let Ok(listener) = UnixListener::bind(&path) else {
        eprintln!("Warning: could not bind IPC socket at {}", path.display());
        return;
    };

    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                let tab_name = line.trim().strip_prefix("toggle:").unwrap_or("clipboard");
                let tab = Tab::from_arg(tab_name);
                dispatch_command(
                    &tx,
                    &ctx_holder,
                    &visible_flag,
                    IpcCommand { tab, toggle: true },
                );
            }
        }
    });
}

fn main() -> eframe::Result {
    let (initial_tab, start_hidden) = parse_args();
    if start_hidden {
        if UnixStream::connect(socket_path()).is_ok() {
            return Ok(());
        }
        let _ = std::fs::remove_file(socket_path());
    } else if try_signal_existing_instance(initial_tab) {
        return Ok(());
    }

    if !start_hidden && try_signal_existing_instance(initial_tab) {
        return Ok(());
    }

    let app_icon_rgba = icon::load_or_generate_rgba();
    let win_icon = icon::window_icon(&app_icon_rgba);
    let tray_icon_pixmaps = icon::tray_icons(&app_icon_rgba);

    let (ipc_tx, ipc_rx) = mpsc::channel();
    let ctx_holder: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let visible_flag = Arc::new(AtomicBool::new(!start_hidden));

    spawn_ipc_server(
        ipc_tx.clone(),
        Arc::clone(&ctx_holder),
        Arc::clone(&visible_flag),
    );

    let _tray_handle = tray::spawn_tray(
        ipc_tx,
        Arc::clone(&ctx_holder),
        Arc::clone(&visible_flag),
        tray_icon_pixmaps,
    );

    let viewport = egui::ViewportBuilder::default()
        .with_title("WinPanel")
        .with_app_id("winpanel-rs")
        .with_icon(win_icon)
        .with_inner_size([410.0, 520.0])
        .with_min_inner_size([340.0, 420.0])
        .with_resizable(true)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_visible(!start_hidden);

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "winpanel-rs",
        options,
        Box::new(move |cc| {
            if let Ok(mut guard) = ctx_holder.lock() {
                *guard = Some(cc.egui_ctx.clone());
            }
            Ok(Box::new(app::WinPanelApp::new(
                cc,
                initial_tab,
                ipc_rx,
                visible_flag,
            )))
        }),
    )
}