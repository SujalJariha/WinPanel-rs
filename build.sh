cargo build --release
cp target/release/winpanel-rs ~/.local/bin/

# Start the background watcher daemon (export GIPHY_API_KEY for the GIF tab)
export GIPHY_API_KEY="GIPHY_API_KEY"
winpanel-rs --daemon &
