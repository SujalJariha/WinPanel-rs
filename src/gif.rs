use std::io::Cursor;
use std::sync::mpsc;
use std::time::Duration;

use eframe::egui;
use image::AnimationDecoder;
use image::codecs::gif::GifDecoder;
use serde::Deserialize;

const MAX_GIF_FRAMES: usize = 16;

pub struct DecodedGif {
    pub id: String,
    pub title: String,
    pub share_url: String,
    pub frames: Vec<(egui::ColorImage, Duration)>,
}

pub enum GifEvent {
    Clear,
    Loaded(DecodedGif),
    Done,
    Error(String),
}

struct GifRequest {
    query: String,
    api_key: String,
    rating: Option<String>,
}

#[derive(Deserialize)]
struct GiphyResponse {
    data: Vec<GiphyItem>,
}

#[derive(Deserialize)]
struct GiphyItem {
    id: String,
    title: String,
    images: GiphyImages,
}

#[derive(Deserialize)]
struct GiphyImages {
    fixed_width_downsampled: GiphyVariant,
    original: GiphyVariant,
}

#[derive(Deserialize)]
struct GiphyVariant {
    url: String,
}

pub struct GifWorker {
    query_tx: mpsc::Sender<GifRequest>,
    pub event_rx: mpsc::Receiver<GifEvent>,
}

impl GifWorker {
    pub fn spawn(egui_ctx: egui::Context) -> Self {
        let (query_tx, query_rx) = mpsc::channel::<GifRequest>();
        let (event_tx, event_rx) = mpsc::channel::<GifEvent>();

        std::thread::spawn(move || {
            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .expect("HTTP client");

            while let Ok(mut req) = query_rx.recv() {
                while let Ok(newer) = query_rx.try_recv() {
                    req = newer;
                }

                let api_key = if !req.api_key.trim().is_empty() {
                    req.api_key.trim().to_owned()
                } else {
                    match std::env::var("GIPHY_API_KEY") {
                        Ok(k) if !k.trim().is_empty() => k,
                        _ => {
                            let _ = event_tx.send(GifEvent::Error(
                                "Add your GIPHY API key in Settings (⚙) or set GIPHY_API_KEY."
                                    .to_owned(),
                            ));
                            egui_ctx.request_repaint();
                            continue;
                        }
                    }
                };

                let _ = event_tx.send(GifEvent::Clear);
                egui_ctx.request_repaint();

                let trimmed_q = req.query.trim();
                let endpoint = if trimmed_q.is_empty() {
                    "https://api.giphy.com/v1/gifs/trending"
                } else {
                    "https://api.giphy.com/v1/gifs/search"
                };

                let mut params: Vec<(&str, &str)> =
                    vec![("api_key", api_key.as_str()), ("limit", "16")];
                if !trimmed_q.is_empty() {
                    params.push(("q", trimmed_q));
                }
                if let Some(r) = req.rating.as_deref() {
                    params.push(("rating", r));
                }

                let resp = match client
                    .get(endpoint)
                    .query(&params)
                    .send()
                    .and_then(|r| r.json::<GiphyResponse>())
                {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = event_tx.send(GifEvent::Error(format!("GIF fetch failed: {e}")));
                        egui_ctx.request_repaint();
                        continue;
                    }
                };

                for item in resp.data {
                    if query_rx.try_recv().is_ok() {
                        break;
                    }

                    let Ok(bytes) = client
                        .get(&item.images.fixed_width_downsampled.url)
                        .send()
                        .and_then(|r| r.bytes())
                    else {
                        continue;
                    };

                    if let Some(frames) = decode_gif_frames(&bytes) {
                        let _ = event_tx.send(GifEvent::Loaded(DecodedGif {
                            id: item.id,
                            title: item.title,
                            share_url: item.images.original.url,
                            frames,
                        }));
                        egui_ctx.request_repaint();
                    }
                }

                let _ = event_tx.send(GifEvent::Done);
                egui_ctx.request_repaint();
            }
        });

        Self { query_tx, event_rx }
    }

    pub fn search(&self, query: &str, api_key: &str, rating: Option<&str>) {
        let _ = self.query_tx.send(GifRequest {
            query: query.to_owned(),
            api_key: api_key.to_owned(),
            rating: rating.map(str::to_owned),
        });
    }
}

fn decode_gif_frames(bytes: &[u8]) -> Option<Vec<(egui::ColorImage, Duration)>> {
    let decoder = GifDecoder::new(Cursor::new(bytes)).ok()?;
    let raw_frames = decoder.into_frames().collect_frames().ok()?;
    let mut out = Vec::new();

    for frame in raw_frames.into_iter().take(MAX_GIF_FRAMES) {
        let (num, den) = frame.delay().numer_denom_ms();
        let ms = (num / den.max(1)).clamp(40, 500) as u64;
        let rgba = frame.into_buffer();
        let (w, h) = rgba.dimensions();
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
        out.push((img, Duration::from_millis(ms)));
    }

    if out.is_empty() { None } else { Some(out) }
}