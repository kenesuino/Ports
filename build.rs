//! Build script that converts `PORTS.svg` into a multi-size Windows `.ico` and embeds
//! it into `ports-rust.exe` along with basic file metadata.

fn main() {
    println!("cargo:rerun-if-changed=PORTS.svg");
    println!("cargo:rerun-if-changed=build.rs");

    #[cfg(windows)]
    embed_windows_icon();
}

#[cfg(windows)]
fn embed_windows_icon() {
    use std::path::PathBuf;

    let manifest_dir = match std::env::var_os("CARGO_MANIFEST_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => return,
    };
    let out_dir = match std::env::var_os("OUT_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => return,
    };

    let svg_path = manifest_dir.join("PORTS.svg");
    let svg_bytes = match std::fs::read(&svg_path) {
        Ok(b) => b,
        Err(e) => panic!("failed to read {}: {e}", svg_path.display()),
    };

    let opt = resvg::usvg::Options::default();
    let tree = match resvg::usvg::Tree::from_data(&svg_bytes, &opt) {
        Ok(t) => t,
        Err(e) => panic!("failed to parse PORTS.svg: {e}"),
    };

    let tree_size = tree.size();
    let tree_w = tree_size.width().max(1.0);
    let tree_h = tree_size.height().max(1.0);

    let mut icon_dir = ico::IconDir::new(ico::ResourceType::Icon);
    for size in [16u32, 32, 48, 64, 256] {
        let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(size, size) else {
            panic!("failed to allocate {size}x{size} pixmap");
        };
        let scale = (size as f32 / tree_w).min(size as f32 / tree_h);
        let dx = (size as f32 - tree_w * scale) * 0.5;
        let dy = (size as f32 - tree_h * scale) * 0.5;
        let transform =
            resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy);

        resvg::render(&tree, transform, &mut pixmap.as_mut());
        let straight_rgba = unpremultiply_rgba(pixmap.data());
        let image = ico::IconImage::from_rgba_data(size, size, straight_rgba);
        let entry = match ico::IconDirEntry::encode(&image) {
            Ok(e) => e,
            Err(e) => panic!("failed to encode {size}x{size} icon entry: {e}"),
        };
        icon_dir.add_entry(entry);
    }

    let ico_path = out_dir.join("ports.ico");
    let file = match std::fs::File::create(&ico_path) {
        Ok(f) => f,
        Err(e) => panic!("failed to create {}: {e}", ico_path.display()),
    };
    if let Err(e) = icon_dir.write(file) {
        panic!("failed to write {}: {e}", ico_path.display());
    }

    let ico_path_str = ico_path.to_string_lossy().into_owned();
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&ico_path_str);
    res.set("ProductName", "Ports");
    res.set(
        "FileDescription",
        "Ports Desktop Terminal & Localhost Manager",
    );
    if let Err(e) = res.compile() {
        println!("cargo:warning=Could not embed Windows exe icon: {e}");
    }
}

#[cfg(windows)]
fn unpremultiply_rgba(premul: &[u8]) -> Vec<u8> {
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
