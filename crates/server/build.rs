use std::{env, fs, io, path::PathBuf};

use flate2::{write::GzEncoder, Compression};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let web = PathBuf::from("../../resources/web");
    let output = PathBuf::from(env::var("OUT_DIR")?).join("session-gzip");
    // Mirror only session assets, never runtime configuration or HTML.
    for path in [
        "guest.css",
        "ogvjs-1.8.6/ogv.js",
        "ogvjs-1.8.6/ogv-worker-video.js",
        "ogvjs-1.8.6/ogv-decoder-video-vp9-wasm.js",
        "ogvjs-1.8.6/ogv-decoder-video-vp9-wasm.wasm",
        "ogvjs-1.8.6/ogv-decoder-video-vp9-simd-wasm.js",
        "ogvjs-1.8.6/ogv-decoder-video-vp9-simd-wasm.wasm",
        "yuv-canvas-1.2.6.js",
        "js/dist/index.js",
        "js/dist/vendor.js",
    ] {
        let source = web.join(path);
        println!("cargo:rerun-if-changed={}", source.display());
        let dest = output.join(path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut encoder = GzEncoder::new(fs::File::create(dest)?, Compression::default());
        io::copy(&mut fs::File::open(source)?, &mut encoder)?;
        encoder.finish()?;
    }
    Ok(())
}
