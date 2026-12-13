//! A picture, an animation or a video behind the main window.
//!
//! A worker thread ([`media`]) decodes the file and leaves its newest frame
//! for the window, which uploads it and draws it with every effect in one
//! shader pass ([`gpu`]), so a blurred video costs about what a plain one
//! does. Nothing is decoded while the window is hidden.

mod gpu;
mod media;

pub use media::MISSING_FFMPEG;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// File types offered in the picker. Anything else FFmpeg reads works too.
pub const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif", "apng"];
pub const VIDEOS: &[&str] = &[
    "mp4", "webm", "mkv", "mov", "avi", "m4v", "wmv", "ogv", "avif",
];

/// How the picture fills the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// Fill the window and crop what does not fit.
    #[default]
    Cover,
    /// Show all of it, over a blurred copy of itself.
    Contain,
    /// Fill the window without keeping the proportions.
    Stretch,
    /// Repeat it at its own size.
    Tile,
}

/// Something moving in front of the picture and behind the interface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overlay {
    #[default]
    None,
    Snow,
    Rain,
    Petals,
    Scanlines,
}

/// One background with its effects. Percentages are 100 for "as it is".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    /// The file, absolute, or relative to the `backgrounds` folder or to the
    /// `sfondi` folder beside the program. `None` draws no background.
    pub file: Option<String>,
    pub fit: Fit,
    /// Magnification in percent, 100 to 300.
    pub zoom: f32,
    /// Which part stays visible when cropped, 0 to 100 from the left and top.
    pub focus_x: f32,
    pub focus_y: f32,
    pub flip: bool,
    /// Blur radius in points.
    pub blur: f32,
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    /// Degrees round the colour wheel.
    pub hue: f32,
    /// How far the picture turns into shades of the theme's accent.
    pub tint: f32,
    pub vignette: f32,
    pub grain: f32,
    /// Size of the blocks in points; 0 draws none.
    pub pixelate: f32,
    pub overlay: Overlay,
    /// A slow drift over the picture.
    pub drift: bool,
    /// How much the picture swells with the bass.
    pub pulse: f32,
    /// How opaque the page is over the background.
    pub page: f32,
    /// How opaque the sidebars and the player bar are.
    pub panels: f32,
    /// Playback speed of animations and videos, in percent.
    pub speed: f32,
    /// Frames a second a video is played at.
    pub video_fps: u32,
    /// The tallest a video is decoded, in pixels.
    pub video_height: u32,
    pub pause_unfocused: bool,
}

impl Default for Background {
    fn default() -> Self {
        Self {
            file: None,
            fit: Fit::Cover,
            zoom: 100.0,
            focus_x: 50.0,
            focus_y: 50.0,
            flip: false,
            blur: 0.0,
            brightness: 100.0,
            contrast: 100.0,
            saturation: 100.0,
            hue: 0.0,
            tint: 0.0,
            vignette: 0.0,
            grain: 0.0,
            pixelate: 0.0,
            overlay: Overlay::None,
            drift: false,
            pulse: 0.0,
            page: 60.0,
            panels: 70.0,
            speed: 100.0,
            video_fps: 30,
            video_height: 1080,
            pause_unfocused: false,
        }
    }
}

impl Background {
    /// Its effects set back to their defaults, the file kept.
    pub fn reset_effects(&mut self) {
        *self = Self {
            file: self.file.take(),
            ..Self::default()
        };
    }
}

/// What colours the player bar's visualizer takes without album art.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisColour {
    /// The accent turned a sixth of the way round the wheel, as before.
    #[default]
    Sweep,
    /// The accent alone.
    Accent,
    /// A colour of the listener's own.
    Custom,
}

/// The folder that holds the backgrounds and themes the program came with:
/// beside it, or on Linux under `share` beside its `bin`.
const BUNDLED: &str = "sfondi";

fn bundled_dir() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let folder = program.parent()?;
    let beside = folder.join(BUNDLED);
    if beside.is_dir() {
        return Some(beside);
    }
    let shared = folder
        .parent()?
        .join("share")
        .join(crate::identity::ID)
        .join(BUNDLED);
    Some(if shared.is_dir() { shared } else { beside })
}

/// Where the background `file` names is.
fn locate(file: &str, config: &Path) -> PathBuf {
    let path = PathBuf::from(file);
    if path.is_absolute() {
        return path;
    }
    let own = config.join("backgrounds").join(&path);
    let elsewhere = [personal_dir(), bundled_dir()].into_iter().flatten();
    std::iter::once(own.clone())
        .chain(elsewhere.map(|folder| folder.join(&path)))
        .find(|place| place.exists())
        .unwrap_or(own)
}

/// Where the Linux install script leaves pictures for this user alone, since
/// packages put nothing in a home folder.
fn personal_dir() -> Option<PathBuf> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|data| data.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
    Some(data.join(crate::identity::ID).join(BUNDLED))
}

/// The backgrounds the program came with, by theme filename, offered the
/// first time it starts. Themes beside them are added to the themes folder,
/// never over one that is there.
///
/// `None` once that has been done for `config`. A file there remembers it,
/// not the settings: those are copied from an official copy, and back.
pub fn first_run(config: &Path) -> Option<std::collections::BTreeMap<String, Background>> {
    let done = config.join("backgrounds").join(".offered");
    if done.exists() {
        return None;
    }
    let dir = bundled_dir().filter(|dir| dir.is_dir())?;
    let offered = std::fs::create_dir_all(config.join("backgrounds"))
        .and_then(|()| std::fs::write(&done, b""));
    if let Err(error) = offered {
        log::warn!("unable to create {}: {error}", done.display());
    }
    if let Ok(themes) = std::fs::read_dir(dir.join("temi")) {
        let to = config.join("themes");
        let _ = std::fs::create_dir_all(&to);
        for theme in themes.flatten() {
            let target = to.join(theme.file_name());
            if !target.exists()
                && let Err(error) = std::fs::copy(theme.path(), &target)
            {
                log::warn!("unable to add {}: {error}", target.display());
            }
        }
    }
    let came = std::fs::read(dir.join("sfondi.json"))
        .ok()
        .and_then(|bytes| match serde_json::from_slice(&bytes) {
            Ok(map) => Some(present(map, config)),
            Err(error) => {
                log::warn!("unable to read the backgrounds that came along: {error}");
                None
            }
        })
        .unwrap_or_default();
    Some(came)
}

/// Those whose file is there: a build from source comes without the pictures.
fn present(
    mut backgrounds: std::collections::BTreeMap<String, Background>,
    config: &Path,
) -> std::collections::BTreeMap<String, Background> {
    backgrounds.retain(|_, background| {
        background
            .file
            .as_deref()
            .is_some_and(|file| locate(file, config).is_file())
    });
    backgrounds
}

/// The running background. One per app.
#[derive(Default)]
pub struct State {
    player: Option<media::Player>,
    gpu: Arc<Mutex<gpu::Gpu>>,
    analyser: crate::vis::WideAnalyser,
    bass: f32,
    picked: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
}

impl State {
    /// Why the file could not be shown, if it could not.
    pub fn error(&self) -> Option<String> {
        self.player.as_ref()?.error()
    }

    /// Whether the picture moves by itself.
    pub fn animated(&self) -> bool {
        self.player.as_ref().is_some_and(media::Player::animated)
    }

    /// Asks for a file. The dialog is built on the UI thread, as AppKit
    /// wants, and awaited on one of its own.
    pub fn pick(&mut self, ctx: &egui::Context, title: &str) {
        if self.picked.is_some() {
            return;
        }
        let all: Vec<&str> = PICTURES.iter().chain(VIDEOS).copied().collect();
        let dialog = rfd::AsyncFileDialog::new()
            .set_title(title)
            .add_filter("Immagini, GIF e video", &all)
            .add_filter("Tutti i file", &["*"])
            .pick_file();
        let (sender, receiver) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        self.picked = Some(receiver);
        std::thread::spawn(move || {
            let chosen = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .ok()
                .and_then(|runtime| runtime.block_on(dialog))
                .map(|file| file.path().to_owned());
            let _ = sender.send(chosen);
            ctx.request_repaint();
        });
    }

    /// The file chosen since the last call.
    pub fn take_picked(&mut self) -> Option<PathBuf> {
        match self.picked.as_ref()?.try_recv() {
            Ok(chosen) => {
                self.picked = None;
                chosen
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.picked = None;
                None
            }
        }
    }
}

/// Draws the background across `rect`, under everything drawn later.
pub fn paint(app: &mut crate::app::App, ui: &egui::Ui, rect: egui::Rect) {
    let ctx = ui.ctx().clone();
    if let Some(path) = app.background.take_picked() {
        let file = path.to_string_lossy().into_owned();
        app.settings.background_mut(app.palette.dark).file = Some(file);
        app.mark_settings_dirty();
    }
    let background = app.settings.background(app.palette.dark).clone();
    let Some(file) = &background.file else {
        app.background.player = None;
        return;
    };
    let source = media::Source {
        path: locate(file, &app.dirs.config),
        fps: background.video_fps.clamp(5, 144),
        height: background.video_height.clamp(240, 2160),
    };
    if app
        .background
        .player
        .as_ref()
        .is_none_or(|player| *player.source() != source)
    {
        app.background.player = Some(media::Player::start(source, &ctx));
    }
    // `None` while the window is hidden: then nothing is drawn or decoded.
    let rate = app.visualiser_fps();
    let focused = ctx.input(|input| input.viewport().focused.unwrap_or(true));
    let resting = rate.is_none() || (background.pause_unfocused && !focused);

    let sounding = {
        let now = app.now_playing();
        app.visualizer_sounding(now.as_ref())
    };
    let pulsing = background.pulse > 0.0 && !resting;
    let bass = if pulsing {
        let samples = if sounding {
            app.winamp
                .tap
                .window(crate::vis::WIDE_SAMPLES, app.visualizer_lag())
        } else {
            Vec::new()
        };
        let levels = app
            .background
            .analyser
            .step(&samples, std::time::Instant::now());
        let low = (levels.len() / 8).max(1);
        let level = levels.iter().take(low).sum::<f32>() / low as f32;
        // Up fast and down slowly, so it swells instead of shaking.
        let ease = if level > app.background.bass {
            0.35
        } else {
            0.12
        };
        app.background.bass += (level - app.background.bass) * ease;
        app.background.bass
    } else {
        app.background.bass = 0.0;
        0.0
    };

    let reduced = crate::motion::reduced(&ctx);
    let moving = (background.drift && !reduced)
        || matches!(
            background.overlay,
            Overlay::Snow | Overlay::Rain | Overlay::Petals
        )
        || background.grain > 0.0
        || (pulsing && (sounding || bass > 0.005));
    if moving && !resting {
        crate::theme::visualiser_frame(&ctx, rate);
    }

    let Some(player) = &app.background.player else {
        return;
    };
    player.drive(resting, background.speed / 100.0);
    let Some((frame, age)) = player.frame() else {
        return;
    };
    let fade = if reduced {
        1.0
    } else {
        (age.as_secs_f32() / 0.35).min(1.0)
    };
    if fade < 1.0 {
        ctx.request_repaint();
    }
    let colour = |colour: egui::Color32| {
        let [r, g, b, _] = colour.to_normalized_gamma_f32();
        [r, g, b]
    };
    let look = gpu::Look {
        background,
        accent: colour(app.palette.accent),
        base: colour(app.palette.window),
        time: if resting || reduced {
            0.0
        } else {
            (ctx.input(|input| input.time) % 3600.0) as f32
        },
        drift: !reduced,
        bass,
        fade,
    };
    let gpu = app.background.gpu.clone();
    ui.painter().add(egui::PaintCallback {
        rect,
        callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
            gpu.lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .paint(painter.gl(), &frame, &look, &info);
        })),
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_settings_have_no_background_and_unknown_fields_are_ignored() {
        let empty: Background = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, Background::default());
        let some: Background =
            serde_json::from_str(r#"{"file":"a.gif","blur":12.0,"later":true}"#).unwrap();
        assert_eq!(some.file.as_deref(), Some("a.gif"));
        assert_eq!(some.blur, 12.0);
    }

    #[test]
    fn resetting_the_effects_keeps_the_file() {
        let mut background = Background {
            file: Some("a.mp4".into()),
            blur: 30.0,
            overlay: Overlay::Rain,
            ..Background::default()
        };
        background.reset_effects();
        assert_eq!(background.file.as_deref(), Some("a.mp4"));
        assert_eq!(background.blur, 0.0);
        assert_eq!(background.overlay, Overlay::None);
    }

    #[test]
    fn a_relative_file_is_looked_for_in_the_backgrounds_folder() {
        let config = std::env::temp_dir().join(format!("sf-bg-{}", std::process::id()));
        let folder = config.join("backgrounds");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("here.png"), b"x").unwrap();
        assert_eq!(locate("here.png", &config), folder.join("here.png"));
        let named = |file: &str| Background {
            file: Some(file.into()),
            ..Background::default()
        };
        let kept = present(
            [
                ("a".to_owned(), named("here.png")),
                ("b".to_owned(), named("gone.png")),
            ]
            .into(),
            &config,
        );
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["a"]);
        std::fs::remove_dir_all(&config).unwrap();
    }
}
