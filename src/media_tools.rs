use std::process::Command;

/// Prefer the portable tools shipped beside the application.
pub fn command(name: &str) -> Command {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_owned())) {
        let bundled = dir.join(&exe);
        if bundled.is_file() { return Command::new(bundled); }
    }
    let local = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("libs/ffmpeg").join(&exe);
    if local.is_file() { Command::new(local) } else { Command::new(name) }
}
