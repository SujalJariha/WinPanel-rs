# WinPanel-rs

A fast, native Windows 11-style **Clipboard (`Super + V`)**, **Emoji (`Super + .`)**, **GIF**, **Kaomoji**, and **Symbols** floating panel for Linux, written in Rust with `eframe`/`egui`.

It runs silently as a background daemon in your system tray, records clipboard history across sessions, and toggles instantly via global desktop shortcuts over a local Unix socket.

---

## Features

### Clipboard History & Smart Actions
* **Text & Image History:** Continuously monitors your clipboard and saves text snippets and screenshots to persistent local storage (`20–200` configurable items).
* **Pin & Manage:** Pin frequently used entries so they survive history trims and "Clear unpinned" actions.
* **Smart Actions:** Automatically recognizes colors (with live swatch previews), links/URLs, email addresses, JSON payloads, file paths, and phone numbers.
* **Auto-Paste:** Optionally hides the panel and pastes the selected item directly into your active window with configurable delay.

### Emoji, Kaomoji & Symbols
* **Full-Color Emojis:** Searchable grid of 1,800+ Unicode emojis & combos with `Noto Color Emoji` rendering, category tabs, skin-tone modifiers, and a "Recently used" strip.
* **ASCII / Kaomoji & Symbols:** Categorized quick-pickers for kaomoji, math operators, arrows, currency, and typography symbols.

### Animated GIFs (GIPHY)
* **Live Animated Previews:** Browse trending GIFs or search GIPHY with debounced live queries.
* **Direct Media Pasting:**
  * **Left-click** downloads/caches the `.gif` locally (auto-pruned to the 30 most recent files) and pastes the **actual animated GIF media** (`Media file` via `text/uri-list` or `Raw GIF` via `image/gif`).
  * **Right-click** copies the direct GIPHY link instead.
* **Content Rating Filter:** Switch between `G`, `PG`, `PG-13`, `R`, and `All` directly in Settings.

### Fluent UI & System Integration
* **Frameless & Resizable:** Rounded, translucent dark shell with native corner/edge resizing and a subtle bottom-right grip.
* **GUI Settings (`⚙`):** Live UI scaling (`80%–150%`, also via `Ctrl + +/-`), window opacity (`72%–100%`), compact cards toggle, and 5 accent presets (`Blue`, `Violet`, `Emerald`, `Rose`, `Amber`).
* **Tray-Only Daemon:** Starts silently in the system tray via `ksni` (StatusNotifierItem) with left-click toggle, right-click tab switcher, and custom icon support.

---

## Requirements

### Build Dependencies
* [Rust toolchain](https://rustup.rs/) (`cargo`, `rustc`)

### Runtime Dependencies (Recommended)
* **Color Emojis:** `fonts-noto-color-emoji` (or your distro's Noto Color Emoji package)
* **Auto-Paste & Raw GIF Clipboard:**
  * **X11:** `xdotool` (auto-paste) and `xclip` (optional `Raw GIF` paste mode)
  * **Wayland:** `wtype` (auto-paste) and `wl-clipboard` (`wl-copy`, optional `Raw GIF` paste mode)

On Debian / Ubuntu / Linux Mint:

```bash
sudo apt install fonts-noto-color-emoji xdotool xclip
```

---

## Installation

1. **Clone and build**

```bash
git clone [https://github.com/SujalJariha/WinPanel-rs.git](https://github.com/SujalJariha/WinPanel-rs.git)
cd WinPanel-rs
cargo build --release
```

2. **Install the binary**

```bash
mkdir -p ~/.local/bin
install -m755 target/release/winpanel-rs ~/.local/bin/winpanel-rs
```

3. **Add the desktop launcher (optional, lets you pin WinPanel to your taskbar)**

```bash
mkdir -p ~/.local/share/applications

cat << EOF > ~/.local/share/applications/winpanel-rs.desktop
[Desktop Entry]
Type=Application
Name=WinPanel
Comment=Windows-style Clipboard, Emoji, and GIF Panel
Exec=$HOME/.local/bin/winpanel-rs --tab clipboard
Icon=$HOME/.local/share/icons/hicolor/128x128/apps/winpanel-rs.png
Terminal=false
Categories=Utility;
StartupWMClass=winpanel-rs
StartupNotify=false
EOF

update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

---

## Background Daemon (Autostart in Tray Only)

Create a `systemd` user service so WinPanel starts silently in your system tray on login and keeps clipboard history running in the background:

```bash
mkdir -p ~/.config/systemd/user

cat << 'EOF' > ~/.config/systemd/user/winpanel-rs.service
[Unit]
Description=WinPanel-rs Clipboard, Emoji, and GIF Daemon
After=graphical-session.target

[Service]
Type=simple
ExecStart=%h/.local/bin/winpanel-rs --daemon
Restart=on-failure
RestartSec=2

[Install]
WantedBy=default.target
EOF

systemctl --user daemon-reload
systemctl --user enable --now winpanel-rs
```

---

## Global Keyboard Shortcuts

Bind these commands in your desktop environment's **Keyboard → Custom Shortcuts** settings (use the full path `/home/<you>/.local/bin/winpanel-rs` rather than `~`):

| Shortcut | Action | Command |
| :--- | :--- | :--- |
| **`Super + V`** | Toggle Clipboard tab | `/home/<you>/.local/bin/winpanel-rs --tab clipboard` |
| **`Super + .`** | Toggle Emoji tab | `/home/<you>/.local/bin/winpanel-rs --tab emoji` |

### Fix `Super + .` conflict with IBus
If pressing `Super + .` inserts an underlined `e` instead of opening WinPanel, disable IBus's default emoji binding:

```bash
gsettings set org.freedesktop.ibus.panel.emoji hotkey "[]"
```

---

## Usage & CLI Flags

```bash
winpanel-rs --daemon               # Start silently in the system tray
winpanel-rs --tab clipboard        # Toggle the running panel on the Clipboard tab
winpanel-rs --tab emoji            # Toggle on the Emoji tab
winpanel-rs --tab gif              # Toggle on the GIF tab
winpanel-rs --tab kaomoji          # Toggle on the Kaomoji tab
winpanel-rs --tab symbols          # Toggle on the Symbols tab
winpanel-rs --tab settings         # Open Settings
```

**In-app shortcuts:**
* `Ctrl + +` / `Ctrl + -` — Adjust UI scale
* `Esc` — Hide the panel
* **Left-click tray icon** — Toggle panel
* **Right-click tray icon** — Jump directly to any tab or quit

---

## Configuration & Data Storage

All user data and cached media are stored outside the repository in `~/.local/share/winpanel-rs/`:

| Path | Purpose |
| :--- | :--- |
| `settings.json` | UI scale, opacity, accent color, auto-paste, GIPHY API key, GIF rating & paste mode |
| `clipboard_history.json` | Saved clipboard history & pinned items |
| `recents.json` | Recently used emojis, kaomoji, and symbols |
| `images/` | Saved clipboard image thumbnails/PNGs |
| `gifs/` | Cached animated GIFs (automatically pruned to 30 files) |
| `icon.png` | *(Optional)* Drop any custom square PNG here and restart the service to override the default icon |

### Setting up GIPHY
1. Create a free API key at [developers.giphy.com](https://developers.giphy.com/).
2. Open **Settings (`⚙`) → GIF Search (GIPHY)** inside WinPanel and paste your key (or export `GIPHY_API_KEY` in your session environment).

---

## Tech Stack

* **GUI:** `eframe` / `egui`
* **Clipboard:** `arboard` (X11 & Wayland)
* **System Tray:** `ksni` (D-Bus StatusNotifierItem)
* **Emojis:** `emojis` crate
* **Networking & Media:** `reqwest`, `image`
* **Serialization & IPC:** `serde`, `serde_json`, Unix domain sockets (`\$XDG_RUNTIME_DIR/winpanel-rs.sock`)