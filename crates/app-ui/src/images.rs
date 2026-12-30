//! Asynchronous image download + decode cache.
//!
//! Workers fetch icons and screenshots over HTTPS (through `app-core`'s HTTP
//! helper), decode them with size limits, downscale, and hand RGBA pixels back
//! to the UI thread, where they are uploaded as egui textures.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use app_core::http;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::{ImageReader, Limits};

/// Longest side requested for app icons.
pub const ICON_PX: u32 = 160;
/// Longest side requested for screenshots.
pub const SCREENSHOT_PX: u32 = 1280;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    url: String,
    max_px: u32,
}

struct Decoded {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

struct Message {
    key: Key,
    result: Result<Decoded, String>,
}

/// Result of looking up an image in the cache.
#[derive(Clone)]
pub enum ImageState {
    Pending,
    Ready(TextureHandle),
    Failed,
}

#[derive(Default)]
struct Entries {
    map: HashMap<Key, ImageState>,
}

/// Texture cache with background network workers.
pub struct ImageCache {
    entries: Entries,
    tx: Sender<Message>,
    rx: Receiver<Message>,
    timeout_secs: u64,
    max_bytes: u64,
}

impl ImageCache {
    pub fn new(timeout_secs: u64, max_bytes: u64) -> Self {
        let (tx, rx) = channel();
        Self {
            entries: Entries::default(),
            tx,
            rx,
            timeout_secs: timeout_secs.clamp(5, 300),
            max_bytes,
        }
    }

    /// Look up a texture, starting a background download on first request.
    /// Calling this again for the same URL and size reuses the same request.
    pub fn state(&mut self, ctx: &Context, url: &str, max_px: u32) -> ImageState {
        let key = Key {
            url: url.to_string(),
            max_px,
        };
        if !self.entries.map.contains_key(&key) {
            self.entries.map.insert(key.clone(), ImageState::Pending);
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            let timeout = self.timeout_secs;
            let max_bytes = self.max_bytes;
            let thread_key = key.clone();
            // A dedicated short-lived worker per image keeps the UI thread
            // free without needing an async runtime.
            let spawned = thread::Builder::new()
                .name("appstore-image".into())
                .spawn(move || {
                    let result =
                        fetch_and_decode(&thread_key.url, thread_key.max_px, timeout, max_bytes);
                    let _ = tx.send(Message {
                        key: thread_key,
                        result,
                    });
                    // Wake the UI even if it is idle waiting for input.
                    ctx.request_repaint();
                });
            if spawned.is_err() {
                self.entries.map.insert(key.clone(), ImageState::Failed);
            }
        }
        self.entries
            .map
            .get(&key)
            .cloned()
            .unwrap_or(ImageState::Failed)
    }

    /// Collect completed downloads and upload them as textures. Call once per
    /// frame before rendering.
    pub fn poll(&mut self, ctx: &Context) {
        let mut any = false;
        while let Ok(message) = self.rx.try_recv() {
            any = true;
            match message.result {
                Ok(decoded) => {
                    let image = ColorImage::from_rgba_unmultiplied(
                        [decoded.width as usize, decoded.height as usize],
                        &decoded.rgba,
                    );
                    let texture = ctx.load_texture(
                        format!("appstore:{}:{}", message.key.max_px, message.key.url),
                        image,
                        TextureOptions::LINEAR,
                    );
                    self.entries
                        .map
                        .insert(message.key, ImageState::Ready(texture));
                }
                Err(_) => {
                    self.entries.map.insert(message.key, ImageState::Failed);
                }
            }
        }
        if any {
            ctx.request_repaint();
        }
    }

    /// Number of requests that have not completed yet.
    pub fn pending_count(&self) -> usize {
        self.entries
            .map
            .values()
            .filter(|state| matches!(state, ImageState::Pending))
            .count()
    }
}

fn fetch_and_decode(
    url: &str,
    max_px: u32,
    timeout_secs: u64,
    max_bytes: u64,
) -> Result<Decoded, String> {
    let bytes = http::get_image(url, timeout_secs, max_bytes).map_err(|err| err.to_string())?;
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|err| format!("unreadable image: {err}"))?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(10_000);
    limits.max_image_height = Some(10_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader
        .decode()
        .map_err(|err| format!("unsupported image: {err}"))?;
    // Shrink in the worker so the UI thread only uploads small textures.
    let decoded = if decoded.width().max(decoded.height()) > max_px {
        decoded.thumbnail(max_px, max_px)
    } else {
        decoded
    };
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return Err("image had no pixels".into());
    }
    Ok(Decoded {
        width,
        height,
        rgba: rgba.into_raw(),
    })
}
