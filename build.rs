use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icon.ico");
        resource.set_icon(&icon.to_string_lossy().replace('\\', "/"));
        // GNU windres forwards its include path through the C preprocessor.
        // A relative path avoids splitting workspace names containing spaces.
        let manifest_dir = env::var_os("CARGO_MANIFEST_DIR");
        env::set_var("CARGO_MANIFEST_DIR", ".");
        if let Err(e) = resource.compile() {
            panic!("Nie można osadzić ikony Win32: {e}");
        }
        if let Some(dir) = manifest_dir { env::set_var("CARGO_MANIFEST_DIR", dir); }
    }
    println!("cargo:rerun-if-changed=libs/mpv-2.dll");

    // Automatically copy libs/mpv-2.dll next to the compiled executable
    // (target/debug/mpv-2.dll or target/release/mpv-2.dll) if present.
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    println!("cargo:rerun-if-changed=libs/ffmpeg");
    if let Some(profile) = env::var_os("OUT_DIR").map(PathBuf::from)
        .and_then(|p| p.ancestors().nth(3).map(|p| p.to_owned())) {
        for name in ["ffmpeg.exe", "ffprobe.exe", "LICENSE", "README.txt"] {
            let source = manifest_dir.join("libs/ffmpeg").join(name);
            let dest = profile.join(if name == "LICENSE" { "FFMPEG-LICENSE.txt" } else if name == "README.txt" { "FFMPEG-README.txt" } else { name });
            if let Ok(meta) = fs::metadata(&source) {
                if fs::metadata(&dest).map(|m| m.len()).ok() != Some(meta.len()) {
                    if let Err(e) = fs::copy(&source, &dest) { println!("cargo:warning=FFmpeg copy failed: {e}"); }
                }
            }
        }
    }
    let dll_src = manifest_dir.join("libs").join("mpv-2.dll");

    if !dll_src.exists() {
        println!(
            "cargo:warning=libs/mpv-2.dll not found. Place mpv-2.dll in libs/ (or next to the .exe) to enable video playback."
        );
        return;
    }

    if let Ok(out_dir) = env::var("OUT_DIR") {
        // OUT_DIR is typically target/<profile>/build/<pkg>/out -> go up 3 levels to target/<profile>
        let out_path = PathBuf::from(out_dir);
        if let Some(target_profile_dir) = out_path.ancestors().nth(3) {
            let dll_dst = target_profile_dir.join("mpv-2.dll");
            let needs_copy = match (fs::metadata(&dll_src), fs::metadata(&dll_dst)) {
                (Ok(src_m), Ok(dst_m)) => src_m.len() != dst_m.len(),
                (Ok(_), Err(_)) => true,
                _ => false,
            };
            if needs_copy {
                if let Err(e) = fs::copy(&dll_src, &dll_dst) {
                    println!("cargo:warning=Failed to copy mpv-2.dll: {e}");
                }
            }
        }
    }
}
