//! Картинки для окна: скачивает, понимает webp/gif/svg и отдаёт готовый PNG нужного размера.

use super::In;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct Pics {
    rt: tokio::runtime::Runtime,
    http: reqwest::Client,
    gate: Arc<tokio::sync::Semaphore>,
    dir: PathBuf,
    tx: Sender<In>,
    pub bytes: Arc<Mutex<HashMap<String, &'static [u8]>>>,
}

fn hash(parts: &[&[u8]]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
        h.update([0]);
    }
    h.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect()
}

/// Файл без недописанного хвоста, даже если его пишут двое.
fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("{:?}.tmp", std::thread::current().id()));
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, path)
}

impl Pics {
    pub fn new(tx: Sender<In>) -> std::io::Result<Self> {
        let dir = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("trolllauncher-ui");
        std::fs::create_dir_all(&dir)?;
        // картинки, которые не открывали месяц, больше не нужны
        for e in std::fs::read_dir(&dir)?.flatten() {
            let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d > Duration::from_secs(30 * 24 * 3600));
            if old {
                let _ = std::fs::remove_file(e.path());
            }
        }
        Ok(Self {
            rt: tokio::runtime::Builder::new_multi_thread().worker_threads(2).max_blocking_threads(4).enable_all().build()?,
            http: reqwest::Client::builder().user_agent("TrollLauncher").timeout(Duration::from_secs(30)).build().unwrap_or_default(),
            gate: Arc::new(tokio::sync::Semaphore::new(8)),
            dir,
            tx,
            bytes: Default::default(),
        })
    }

    /// PNG прямо из памяти (скины): имя зависит от содержимого, поэтому старое не покажется.
    pub fn keep(&self, png: &[u8]) -> Option<String> {
        let p = self.dir.join(format!("{}.png", hash(&[png])));
        if !p.exists() {
            write(&p, png).ok()?;
        }
        Some(p.display().to_string())
    }

    pub fn load(&self, name: String, src: String, w: u32, h: u32, fit: bool) {
        let stamp = match src.starts_with("http") {
            true => vec![],
            false => std::fs::metadata(src.trim_start_matches("file://")).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis().to_le_bytes().to_vec()).unwrap_or_default(),
        };
        let out = self.dir.join(format!("{}.png", hash(&[src.as_bytes(), &stamp, format!("{w}x{h}{fit}").as_bytes()])));
        let (tx, http, gate, bytes) = (self.tx.clone(), self.http.clone(), self.gate.clone(), self.bytes.clone());
        self.rt.spawn(async move {
            let _turn = gate.acquire_owned().await;
            if !out.exists() {
                let data = if let Some(b) = bytes.lock().unwrap().get(&src) {
                    Some(b.to_vec())
                } else {
                    None
                };
                let data = match data {
                    Some(b) => b,
                    None if src.starts_with("http") => match http.get(&src).send().await.and_then(|r| r.error_for_status()) {
                        Ok(r) => r.bytes().await.map(|b| b.to_vec()).unwrap_or_default(),
                        Err(_) => vec![],
                    },
                    None => tokio::fs::read(src.trim_start_matches("file://")).await.unwrap_or_default(),
                };
                let to = out.clone();
                let _ = tokio::task::spawn_blocking(move || convert(&data, w.max(1), h.max(1), fit).and_then(|png| write(&to, &png).ok())).await;
            }
            let f = if out.exists() { out.display().to_string() } else { String::new() };
            let _ = tx.send(In::Send(json!({"e": "pic", "n": name, "f": f})));
        });
    }
}

pub fn convert(data: &[u8], w: u32, h: u32, fit: bool) -> Option<Vec<u8>> {
    let head = &data[..data.len().min(600)];
    let img = if head.windows(4).any(|x| x == b"<svg") {
        let c = egui_extras::image::load_svg_bytes_with_size(data, eframe::egui::SizeHint::Size { width: w, height: h, maintain_aspect_ratio: true }, &Default::default()).ok()?;
        let px: Vec<u8> = c.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
        image::RgbaImage::from_raw(c.size[0] as u32, c.size[1] as u32, px)?.into()
    } else {
        let mut r = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
        let mut lim = image::Limits::default();
        lim.max_image_width = Some(12_000);
        lim.max_image_height = Some(12_000);
        lim.max_alloc = Some(512 << 20);
        r.limits(lim);
        r.decode().ok()?
    };
    let (iw, ih) = (img.width().max(1), img.height().max(1));
    let small = iw <= 32 && w >= iw * 2;
    let filter = if small { image::imageops::FilterType::Nearest } else { image::imageops::FilterType::CatmullRom };
    let out = if fit {
        if iw <= w && ih <= h { img } else { img.resize(w, h, filter) }
    } else {
        img.resize_to_fill(w, h, filter)
    };
    let mut buf = std::io::Cursor::new(vec![]);
    out.to_rgba8().write_to(&mut buf, image::ImageFormat::Png).ok()?;
    Some(buf.into_inner())
}

#[cfg(test)]
mod tests {
    #[test]
    fn svg_and_png_become_png_of_wanted_size() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="#ff0000"/></svg>"##;
        let png = super::convert(svg, 40, 40, false).unwrap();
        let i = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((i.width(), i.height()), (40, 40));
        assert_eq!(i.get_pixel(20, 20).0, [255, 0, 0, 255]);
        let fit = image::load_from_memory(&super::convert(&png, 20, 100, true).unwrap()).unwrap();
        assert_eq!((fit.width(), fit.height()), (20, 20));
        assert!(super::convert(b"<html>", 8, 8, true).is_none());
    }
}
