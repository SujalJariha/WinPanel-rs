use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, mpsc};

use eframe::egui;
use ksni::blocking::TrayMethods;
use ksni::menu::StandardItem;
use ksni::{Icon, MenuItem, Tray};

use crate::{IpcCommand, Tab, dispatch_command, socket_path};

pub struct WinPanelTray {
    tx: mpsc::Sender<IpcCommand>,
    ctx_holder: Arc<Mutex<Option<egui::Context>>>,
    visible_flag: Arc<AtomicBool>,
    icons: Vec<Icon>,
}

impl WinPanelTray {
    fn open_tab(&self, tab: Tab, toggle: bool) {
        dispatch_command(
            &self.tx,
            &self.ctx_holder,
            &self.visible_flag,
            IpcCommand { tab, toggle },
        );
    }
}

impl Tray for WinPanelTray {
    fn id(&self) -> String {
        "winpanel-rs".into()
    }

    fn title(&self) -> String {
        "WinPanel".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.clone()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.open_tab(Tab::Clipboard, true);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Clipboard (Super+V)".into(),
                activate: Box::new(|this: &mut Self| this.open_tab(Tab::Clipboard, false)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Emoji (Super+.)".into(),
                activate: Box::new(|this: &mut Self| this.open_tab(Tab::Emoji, false)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "GIFs".into(),
                activate: Box::new(|this: &mut Self| this.open_tab(Tab::Gif, false)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "ASCII & Kaomoji".into(),
                activate: Box::new(|this: &mut Self| this.open_tab(Tab::Kaomoji, false)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Symbols".into(),
                activate: Box::new(|this: &mut Self| this.open_tab(Tab::Symbols, false)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Settings".into(),
                activate: Box::new(|this: &mut Self| this.open_tab(Tab::Settings, false)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit WinPanel".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|_| {
                    let _ = std::fs::remove_file(socket_path());
                    std::process::exit(0);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub fn spawn_tray(
    tx: mpsc::Sender<IpcCommand>,
    ctx_holder: Arc<Mutex<Option<egui::Context>>>,
    visible_flag: Arc<AtomicBool>,
    icons: Vec<Icon>,
) -> Option<ksni::blocking::Handle<WinPanelTray>> {
    let tray = WinPanelTray {
        tx,
        ctx_holder,
        visible_flag,
        icons,
    };

    match tray.spawn() {
        Ok(handle) => Some(handle),
        Err(e) => {
            eprintln!("Warning: could not register system tray icon: {e}");
            None
        }
    }
}