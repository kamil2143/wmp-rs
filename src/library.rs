use crate::ui::audio_view::is_audio_file;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};

pub fn supported(path: &Path) -> bool {
    let ext=path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(),"mp3"|"flac"|"wav"|"ogg"|"m4a"|"aac"|"opus"|"wma"|
        "mp4"|"mkv"|"avi"|"mov"|"webm"|"wmv"|"m4v"|"ts"|"flv")
}

pub fn default_folders() -> Vec<PathBuf> {
    #[cfg(windows)] {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{SHGetKnownFolderPath,FOLDERID_Music,FOLDERID_Videos,KF_FLAG_DEFAULT};
        let mut folders=Vec::new();
        for id in [&FOLDERID_Music,&FOLDERID_Videos] {
            unsafe {
                if let Ok(ptr)=SHGetKnownFolderPath(id,KF_FLAG_DEFAULT,HANDLE::default()) {
                    if let Ok(path)=ptr.to_string() {folders.push(PathBuf::from(path));}
                    CoTaskMemFree(Some(ptr.0.cast()));
                }
            }
        }
        if folders.len()==2 {return folders;}
    }
    std::env::var_os("USERPROFILE").map(|p| {
        let home=PathBuf::from(p);
        vec![home.join("Music"),home.join("Videos")]
    }).unwrap_or_default()
}

fn scan(folders: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut stack=folders;
    let mut files=Vec::new();
    while let Some(dir)=stack.pop() {
        let Ok(entries)=std::fs::read_dir(dir) else {continue};
        for entry in entries.flatten() {
            let Ok(kind)=entry.file_type() else {continue};
            if kind.is_symlink() {continue;}
            if kind.is_dir() {stack.push(entry.path());}
            else if kind.is_file() && supported(&entry.path()) {files.push(entry.path());}
        }
    }
    files.sort_by(|a,b|a.file_name().cmp(&b.file_name()).then(a.cmp(b)));
    files.dedup();
    files
}

fn thumbnail(path: &Path, size: u32) -> Option<ColorImage> {
    let audio=is_audio_file(path);
    let mut cmd=crate::media_tools::command("ffmpeg");
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args(["-v","error","-nostdin"]);
    if !audio {cmd.args(["-ss","1"]);}
    let filter=format!("scale={size}:{size}:force_original_aspect_ratio=increase,crop={size}:{size}");
    cmd.arg("-i").arg(path).args(["-map","0:v:0","-frames:v","1","-vf",
        &filter,
        "-pix_fmt","rgba","-f","rawvideo","-"]);
    if let Some(raw)=cmd.output().ok().filter(|o|o.status.success())
        .and_then(|o|image::RgbaImage::from_raw(size,size,o.stdout)) {
        return Some(ColorImage::from_rgba_unmultiplied([size as usize,size as usize],raw.as_raw()));
    }
    if audio {
        for name in ["cover.jpg","folder.jpg","front.png"] {
            if let Some(img)=path.parent().and_then(|p|image::open(p.join(name)).ok()) {
                let img=img.resize_to_fill(size,size,image::imageops::FilterType::Triangle).to_rgba8();
                return Some(ColorImage::from_rgba_unmultiplied([size as usize,size as usize],img.as_raw()));
            }
        }
    }
    None
}

#[derive(Default,Clone)]
pub struct MediaDetails {
    pub title: String,
    pub artist: String,
    pub duration: f64,
}

fn media_details(path: &Path) -> Option<MediaDetails> {
    let mut cmd=crate::media_tools::command("ffprobe");
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out=cmd.args(["-v","error","-show_entries","format=duration:format_tags=title,artist","-of","json"]).arg(path).output().ok()?;
    let json:serde_json::Value=serde_json::from_slice(&out.stdout).ok()?;
    let tag=|key:&str|json["format"]["tags"].as_object().and_then(|m|m.iter()
        .find(|(k,_)|k.eq_ignore_ascii_case(key))).and_then(|(_,v)|v.as_str()).unwrap_or("").to_owned();
    Some(MediaDetails {title:tag("title"),artist:tag("artist"),
        duration:json["format"]["duration"].as_str().and_then(|s|s.parse().ok()).unwrap_or(0.0)})
}

#[derive(Clone,Copy,PartialEq,Eq,Default)]
pub enum LibraryTab {
    #[default] Home,
    Music,
    Video,
    Queue,
    Folder,
    Settings,
}

pub struct Library {
    pub tab: LibraryTab,
    pub search: String,
    pub folders: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
    pub browsed_folder: Option<PathBuf>,
    scan_rx: Option<mpsc::Receiver<Vec<PathBuf>>>,
    scan_started: bool,
    thumb_tx: Option<mpsc::Sender<(PathBuf,u32,Context)>>,
    result_rx: Option<mpsc::Receiver<(PathBuf,u32,Option<ColorImage>,Option<MediaDetails>)>>,
    textures: HashMap<(PathBuf,u32),Option<TextureHandle>>,
    details: HashMap<PathBuf,MediaDetails>,
    pending: HashSet<(PathBuf,u32)>,
}

impl Library {
    pub fn new(folders: Vec<PathBuf>) -> Self {
        Self {tab:LibraryTab::Home,search:String::new(),folders,files:Vec::new(),browsed_folder:None,
            scan_rx:None,scan_started:false,thumb_tx:None,result_rx:None,textures:HashMap::new(),details:HashMap::new(),pending:HashSet::new()}
    }

    fn start_thumbnail_workers(&mut self) {
        if self.thumb_tx.is_some() { return; }
        let (thumb_tx,work_rx)=mpsc::channel::<(PathBuf,u32,Context)>();
        let (result_tx,result_rx)=mpsc::channel();
        let work_rx=Arc::new(Mutex::new(work_rx));
        for _ in 0..2 {
            let rx=work_rx.clone(); let tx=result_tx.clone();
            std::thread::spawn(move || loop {
                let job=match rx.lock() {Ok(lock)=>lock.recv(),Err(_)=>return};
                let Ok((path,size,ctx))=job else {return};
                let image=thumbnail(&path,size);
                let title=media_details(&path);
                if tx.send((path,size,image,title)).is_err() {return;}
                ctx.request_repaint();
            });
        }
        self.thumb_tx=Some(thumb_tx);
        self.result_rx=Some(result_rx);
    }

    pub fn ensure_scanned(&mut self) {
        if !self.scan_started { self.rescan(); }
    }

    pub fn rescan(&mut self) {
        self.scan_started=true;
        let (tx,rx)=mpsc::channel();
        self.scan_rx=Some(rx);
        let mut folders=self.folders.clone();
        if let Some(folder)=&self.browsed_folder {
            if !folders.iter().any(|f|folder.starts_with(f)) {folders.push(folder.clone());}
        }
        std::thread::spawn(move || {let _=tx.send(scan(folders));});
    }

    pub fn poll(&mut self, ctx: &Context) {
        if let Some(files)=self.scan_rx.as_ref().and_then(|rx|rx.try_recv().ok()) {
            self.files=files; self.scan_rx=None;
        } else if self.scan_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        while let Some(Ok((path,size,image,title)))=self.result_rx.as_ref().map(|rx|rx.try_recv()) {
            if !self.pending.remove(&(path.clone(),size)) {continue;}
            if let Some(title)=title {self.details.insert(path.clone(),title);}
            self.textures.insert((path,size),image.map(|im|ctx.load_texture("library thumbnail",im,TextureOptions::LINEAR)));
        }
    }

    pub fn thumbnail(&mut self, path: &Path, ctx: &Context) -> Option<&TextureHandle> {
        self.thumbnail_at(path,160,ctx)
    }

    pub fn thumbnail_at(&mut self, path: &Path, size: u32, ctx: &Context) -> Option<&TextureHandle> {
        self.start_thumbnail_workers();
        let key=(path.to_owned(),size);
        if !self.textures.contains_key(&key) && self.pending.insert(key.clone()) {
            if self.thumb_tx.as_ref().map(|tx|tx.send((path.to_owned(),size,ctx.clone())).is_err()).unwrap_or(true) {self.pending.remove(&key);}
        }
        self.textures.get(&key).and_then(Option::as_ref)
    }

    pub fn retain_thumbnails(&mut self, visible: &HashSet<PathBuf>, size: u32) {
        self.textures.retain(|(p,s),_| *s==size && visible.contains(p));
        self.pending.retain(|(p,s)| *s==size && visible.contains(p));
    }

    pub fn clear_thumbnails(&mut self) {
        self.textures.clear();
        self.pending.clear();
    }

    pub fn title(&self, path: &Path) -> Option<&str> {
        self.details.get(path).map(|d|d.title.as_str()).filter(|s|!s.is_empty())
    }

    pub fn details(&self, path: &Path) -> Option<&MediaDetails> {self.details.get(path)}
}
