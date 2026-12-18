//! HT-155: a website's icon, kept as a 64 × 64 PNG of at most 16 KB, as a data URL. Each candidate is read with the
//! page's rules (`net::bytes`, at most `ICON_LIMIT`), decoded (PNG, ICO, JPEG, GIF, WebP; an SVG drawn by resvg) and drawn
//! again, so only pixels are kept: never the file as it came, never an SVG.

use super::net;
use super::{Guard, ICON_BYTES, ICON_LIMIT, ICON_SIZE};
use base64::Engine;
use image::{ImageEncoder, RgbaImage};
use std::time::Instant;
use url::Url;

/// The first of `candidates` that reads and decodes, as "data:image/png;base64,…"; None when none does (or the deadline
/// came first).
pub(super) fn first(candidates: &[Url], guard: Guard, deadline: Instant) -> Option<String> {
    for url in candidates {
        if Instant::now() >= deadline {
            return None;
        }
        let Ok((mime, bytes)) = net::bytes(url, guard, deadline, ICON_LIMIT) else { continue };
        if let Some(png) = to_png(&bytes, mime.as_deref()) {
            return Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)));
        }
    }
    None
}

/// `bytes` (an icon whose answer said `mime`) as a `ICON_SIZE` × `ICON_SIZE` PNG of at most `ICON_BYTES`; None when it
/// isn't an image this reads.
pub fn to_png(bytes: &[u8], mime: Option<&str>) -> Option<Vec<u8>> {
    let pixels = match image::guess_format(bytes) {
        Ok(format) => raster(bytes, format)?,
        Err(_) if is_svg(bytes, mime) => svg(bytes)?,
        Err(_) => return None,
    };
    encode(&pixels)
}

/// A raster image's pixels, fitted into the square: PNG, ICO (its largest image), JPEG, GIF and WebP (their first frame).
/// One larger than 2048 px or needing more than 32 MB is refused before it is decoded.
fn raster(bytes: &[u8], format: image::ImageFormat) -> Option<RgbaImage> {
    use image::ImageFormat::*;
    if !matches!(format, Png | Ico | Jpeg | Gif | WebP) {
        return None;
    }
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?.to_rgba8();
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    Some(fit(&img))
}

/// `img` scaled so its longer side is `ICON_SIZE`, in the middle of a transparent square.
fn fit(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    if (w, h) == (ICON_SIZE, ICON_SIZE) {
        return img.clone();
    }
    let long = w.max(h) as f32;
    let nw = ((w as f32 * ICON_SIZE as f32 / long).round() as u32).clamp(1, ICON_SIZE);
    let nh = ((h as f32 * ICON_SIZE as f32 / long).round() as u32).clamp(1, ICON_SIZE);
    let scaled = image::imageops::resize(img, nw, nh, image::imageops::FilterType::Lanczos3);
    let mut square = RgbaImage::new(ICON_SIZE, ICON_SIZE);
    image::imageops::overlay(&mut square, &scaled, i64::from((ICON_SIZE - nw) / 2), i64::from((ICON_SIZE - nh) / 2));
    square
}

/// An SVG, as its answer says or its start shows.
fn is_svg(bytes: &[u8], mime: Option<&str>) -> bool {
    mime.is_some_and(|m| m.contains("svg")) || {
        let start = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
        start.contains("<svg")
    }
}

/// An SVG drawn into the square by resvg: UTF-8 XML of at most 20,000 nodes, no `<image>` (neither a file nor a data URL),
/// no text (resvg is built without it), nothing fetched; it has no scripts to run.
fn svg(bytes: &[u8]) -> Option<RgbaImage> {
    use resvg::{tiny_skia, usvg};
    let text = std::str::from_utf8(bytes).ok()?;
    let xml_opt = usvg::roxmltree::ParsingOptions { allow_dtd: true, nodes_limit: 20_000, ..Default::default() };
    let xml = usvg::roxmltree::Document::parse_with_options(text, xml_opt).ok()?;
    let opt = usvg::Options { resources_dir: None, ..Default::default() };
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver { resolve_data: Box::new(|_, _, _, _| None), resolve_string: Box::new(|_, _, _| None) },
    };
    let tree = usvg::Tree::from_xmltree(&xml, &opt, &resolvers).ok()?;
    let size = tree.size();
    let long = size.width().max(size.height());
    if long <= 0.0 || !long.is_finite() {
        return None;
    }
    let scale = ICON_SIZE as f32 / long;
    let (w, h) = (size.width() * scale, size.height() * scale);
    let side = ICON_SIZE as f32;
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate((side - w) / 2.0, (side - h) / 2.0);
    let mut pixmap = tiny_skia::Pixmap::new(ICON_SIZE, ICON_SIZE)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut out = RgbaImage::new(ICON_SIZE, ICON_SIZE);
    for (px, c) in out.pixels_mut().zip(pixmap.pixels()) {
        let c = c.demultiply();
        *px = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    // An SVG that drew nothing isn't an icon
    out.pixels().any(|p| p[3] != 0).then_some(out)
}

/// The square as a PNG of at most `ICON_BYTES`: RGB when it is opaque, else RGBA; one of noisy pixels that comes out
/// larger gets fewer shades (16 a channel) first. None if it still doesn't fit.
fn encode(img: &RgbaImage) -> Option<Vec<u8>> {
    let first = png(img)?;
    if first.len() <= ICON_BYTES {
        return Some(first);
    }
    let mut fewer = img.clone();
    for p in fewer.pixels_mut() {
        for c in p.0.iter_mut() {
            *c = (*c & 0xf0) | (*c >> 4);
        }
    }
    png(&fewer).filter(|p| p.len() <= ICON_BYTES)
}

fn png(img: &RgbaImage) -> Option<Vec<u8>> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut out = Vec::new();
    let encoder = PngEncoder::new_with_quality(&mut out, CompressionType::Best, FilterType::Adaptive);
    let (w, h) = img.dimensions();
    if img.pixels().all(|p| p[3] == 255) {
        let rgb: Vec<u8> = img.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
        encoder.write_image(&rgb, w, h, image::ExtendedColorType::Rgb8).ok()?;
    } else {
        encoder.write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8).ok()?;
    }
    Some(out)
}
