use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

#[derive(Default)]
pub struct Artwork {
    pending: Option<Receiver<TrackData>>,
    pub cover: Option<TextureHandle>,
    pub ambient: Option<TextureHandle>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub date: String,
    pub quality: String,
}

#[derive(Default)]
struct TrackData {
    title: String,
    artist: String,
    album: String,
    date: String,
    quality: String,
    cover: Option<ColorImage>,
    ambient: Option<ColorImage>,
}

fn quiet(command: &mut std::process::Command) {
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
}

fn read_track(path: PathBuf) -> TrackData {
    let mut data=TrackData {
        title: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        ..Default::default()
    };
    let mut probe=crate::media_tools::command("ffprobe");
    quiet(&mut probe);
    probe.args(["-v","error","-show_format","-show_streams","-of","json"]).arg(&path);
    if let Ok(out)=probe.output() {
        if let Ok(json)=serde_json::from_slice::<serde_json::Value>(&out.stdout) {
            let tags=&json["format"]["tags"];
            let tag=|key:&str| tags.as_object().and_then(|m|m.iter()
                .find(|(k,_)|k.eq_ignore_ascii_case(key))).and_then(|(_,v)|v.as_str())
                .unwrap_or("").to_owned();
            let title=tag("title");
            if !title.is_empty() {data.title=title;}
            data.artist=tag("artist"); data.album=tag("album"); data.date=tag("date");
            if let Some(stream)=json["streams"].as_array().and_then(|v|v.iter()
                .find(|s|s["codec_type"].as_str()==Some("audio"))) {
                let codec=stream["codec_name"].as_str().unwrap_or("").to_uppercase();
                let depth=stream["bits_per_raw_sample"].as_str().and_then(|s|s.parse::<u32>().ok())
                    .or_else(||stream["bits_per_sample"].as_u64().map(|n|n as u32)).unwrap_or(0);
                let rate=stream["sample_rate"].as_str().and_then(|s|s.parse::<f64>().ok()).unwrap_or(0.0);
                data.quality=match (depth,rate) {
                    (d,r) if d>0 && r>0.0 => format!("{codec} • {d}-bit • {:.1} kHz",r/1000.0),
                    (_,r) if r>0.0 => format!("{codec} • {:.1} kHz",r/1000.0),
                    _ => codec,
                };
            }
        }
    }
    let mut ff=crate::media_tools::command("ffmpeg");
    quiet(&mut ff);
    ff.args(["-v","error","-i"]).arg(&path)
        .args(["-map","0:v:0","-frames:v","1","-vf","scale=384:384:force_original_aspect_ratio=increase,crop=384:384","-pix_fmt","rgba","-f","rawvideo","-"]);
    let image=ff.output().ok().filter(|o|o.status.success())
        .and_then(|o|image::RgbaImage::from_raw(384,384,o.stdout))
        .or_else(|| ["cover.jpg","folder.jpg","front.png"].iter()
            .filter_map(|name|path.parent().map(|p|p.join(name)))
            .find_map(|p| image::open(p).ok().map(|i|i.resize_to_fill(384,384,image::imageops::FilterType::Triangle).to_rgba8())));
    if let Some(img)=image {
        let blur=image::imageops::blur(&image::imageops::resize(&img,24,24,image::imageops::FilterType::Triangle),2.5);
        data.ambient=Some(ColorImage::from_rgba_unmultiplied([24,24],blur.as_raw()));
        data.cover=Some(ColorImage::from_rgba_unmultiplied([384,384],img.as_raw()));
    }
    data
}

impl Artwork {
    pub fn request(&mut self, path: &Path) {
        *self=Self::default();
        self.title=path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let path=path.to_owned();
        let (tx,rx)=mpsc::channel();
        self.pending=Some(rx);
        std::thread::spawn(move || { let _=tx.send(read_track(path)); });
    }
    pub fn poll(&mut self, ctx: &Context) {
        let result=self.pending.as_ref().and_then(|rx|rx.try_recv().ok());
        if let Some(data)=result {
            self.pending=None;
            self.title=data.title; self.artist=data.artist; self.album=data.album;
            self.date=data.date; self.quality=data.quality;
            self.cover=data.cover.map(|im|ctx.load_texture("album-cover",im,TextureOptions::LINEAR));
            self.ambient=data.ambient.map(|im|ctx.load_texture("album-ambient",im,TextureOptions::LINEAR));
        } else if self.pending.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
