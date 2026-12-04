//! Runtime `PORTS.svg` rasterization for the window icon and cached brand textures.

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

const PORTS_SVG: &[u8] = include_bytes!("../PORTS.svg");

/// Convert premultiplied RGBA8 pixels (from `tiny_skia::Pixmap`) into straight RGBA8.
pub fn unpremultiply_rgba(premul: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(premul.len());
    let (chunks, _) = premul.as_chunks::<4>();
    for px in chunks {
        let a = px[3] as u16;
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(px);
        } else {
            let r = ((px[0] as u16 * 255 + a / 2) / a).min(255) as u8;
            let g = ((px[1] as u16 * 255 + a / 2) / a).min(255) as u8;
            let b = ((px[2] as u16 * 255 + a / 2) / a).min(255) as u8;
            out.extend_from_slice(&[r, g, b, px[3]]);
        }
    }
    out
}

/// Rasterize an SVG into a square `size x size` premultiplied RGBA8 buffer.
pub fn rasterize_svg_premultiplied(svg_bytes: &[u8], size: u32) -> Option<(u32, u32, Vec<u8>)> {
    if size == 0 {
        return None;
    }
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(svg_bytes, &opt).ok()?;
    let tree_size = tree.size();
    let tree_w = tree_size.width().max(1.0);
    let tree_h = tree_size.height().max(1.0);

    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let scale = (size as f32 / tree_w).min(size as f32 / tree_h);
    let dx = (size as f32 - tree_w * scale) * 0.5;
    let dy = (size as f32 - tree_h * scale) * 0.5;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy);

    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some((size, size, pixmap.take()))
}

/// Build the 64x64 `egui::IconData` for the native Windows window & taskbar icon.
pub fn window_icon() -> Option<egui::IconData> {
    let (width, height, premul) = rasterize_svg_premultiplied(PORTS_SVG, 64)?;
    let rgba = unpremultiply_rgba(&premul);
    Some(egui::IconData {
        rgba,
        width,
        height,
    })
}

/// Lazily initialized GPU textures for `PORTS.svg` inside the UI.
#[derive(Default)]
pub struct BrandTextures {
    sidebar: Option<TextureHandle>,
    hero: Option<TextureHandle>,
}

impl BrandTextures {
    /// Crisp 48x48 raster (displayed at ~22x22 logical px) for the sidebar header.
    pub fn sidebar_logo(&mut self, ctx: &egui::Context) -> Option<&TextureHandle> {
        if self.sidebar.is_none()
            && let Some((w, h, premul)) = rasterize_svg_premultiplied(PORTS_SVG, 48)
        {
            let img = ColorImage::from_rgba_premultiplied([w as usize, h as usize], &premul);
            self.sidebar = Some(ctx.load_texture(
                "ports_brand_sidebar",
                img,
                TextureOptions::LINEAR,
            ));
        }
        self.sidebar.as_ref()
    }

    /// Crisp 160x160 raster (displayed at ~72x72 logical px) for the empty-state hero.
    pub fn hero_logo(&mut self, ctx: &egui::Context) -> Option<&TextureHandle> {
        if self.hero.is_none()
            && let Some((w, h, premul)) = rasterize_svg_premultiplied(PORTS_SVG, 160)
        {
            let img = ColorImage::from_rgba_premultiplied([w as usize, h as usize], &premul);
            self.hero = Some(ctx.load_texture(
                "ports_brand_hero",
                img,
                TextureOptions::LINEAR,
            ));
        }
        self.hero.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpremultiply_rgba_handles_transparent_and_semi_opaque() {
        let premul = [0, 0, 0, 0, 128, 64, 0, 128, 255, 100, 50, 255];
        let straight = unpremultiply_rgba(&premul);
        assert_eq!(&straight[0..4], &[0, 0, 0, 0]);
        assert_eq!(straight[7], 128);
        assert_eq!(straight[4], 255);
        assert!(straight[5] >= 127 && straight[5] <= 128);
        assert_eq!(&straight[8..12], &[255, 100, 50, 255]);
    }

    #[test]
    fn ports_svg_rasterizes_at_icon_and_hero_sizes() {
        for size in [32u32, 64, 160] {
            let (w, h, bytes) =
                rasterize_svg_premultiplied(PORTS_SVG, size).expect("PORTS.svg should rasterize");
            assert_eq!((w, h), (size, size));
            assert_eq!(bytes.len(), (size * size * 4) as usize);
            // Center pixel must be non-transparent; corner (0,0) has transparent margin.
            let center_idx = (((size / 2) * size + (size / 2)) * 4) as usize;
            assert!(bytes[center_idx + 3] > 0);
            assert_eq!(bytes[3], 0);
        }
    }

    #[test]
    fn window_icon_returns_64x64_rgba() {
        let icon = window_icon().expect("window icon should build from PORTS.svg");
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
    }
}
