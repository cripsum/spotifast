//! Decoding a background on a thread of its own.
//!
//! Pictures, GIFs, animated PNGs and WebPs go through the `image` crate.
//! Everything else goes through an `ffmpeg` found beside the program or on
//! the PATH, which loops, scales and paces the video and hands over plain
//! pixels: no codec is linked into Spotifast.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use image::AnimationDecoder;

/// The longest side a picture is kept at.
const LARGEST: u32 = 3840;
/// How long nobody may look before decoding stops.
const IDLE: Duration = Duration::from_millis(1500);
/// What browsers use for a GIF that asks for no delay.
const SHORTEST_DELAY: Duration = Duration::from_millis(20);
const DEFAULT_DELAY: Duration = Duration::from_millis(100);

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub path: PathBuf,
    pub fps: u32,
    pub height: u32,
}

struct Shared {
    frame: Mutex<Option<Arc<Frame>>>,
    /// When the first frame arrived, for the fade in.
    began: Mutex<Option<Instant>>,
    seen: Mutex<Instant>,
    error: Mutex<Option<String>>,
    child: Mutex<Option<Child>>,
    stop: AtomicBool,
    paused: AtomicBool,
    animated: AtomicBool,
    /// Thousandths of the normal speed.
    speed: AtomicU32,
    ctx: egui::Context,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Shared {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn publish(&self, frame: Frame) {
        *lock(&self.frame) = Some(Arc::new(frame));
        lock(&self.began).get_or_insert_with(Instant::now);
        self.ctx.request_repaint();
    }

    /// Waits until `due`, and for as long as the window is hidden or the
    /// background paused. Returns when the next frame is due after `delay`,
    /// or `None` to stop.
    fn pace(&self, mut due: Instant, delay: Duration) -> Option<Instant> {
        loop {
            if self.stopped() {
                return None;
            }
            let now = Instant::now();
            let idle =
                self.paused.load(Ordering::Relaxed) || now.duration_since(*lock(&self.seen)) > IDLE;
            if idle {
                std::thread::sleep(Duration::from_millis(50));
                due = Instant::now();
                continue;
            }
            if due <= now {
                break;
            }
            // Short naps, so stopping never waits for a long frame.
            std::thread::sleep((due - now).min(Duration::from_millis(50)));
        }
        let speed = self.speed.load(Ordering::Relaxed).max(50) as f32 / 1000.0;
        let next = due + delay.div_f32(speed);
        // Behind by more than a moment: go on from here, not all at once.
        let now = Instant::now();
        Some(if next + Duration::from_millis(250) < now {
            now
        } else {
            next
        })
    }
}

/// A background being decoded. Dropping it stops the thread and FFmpeg.
pub struct Player {
    source: Source,
    shared: Arc<Shared>,
}

impl Player {
    pub fn start(source: Source, ctx: &egui::Context) -> Self {
        let shared = Arc::new(Shared {
            frame: Mutex::new(None),
            began: Mutex::new(None),
            seen: Mutex::new(Instant::now()),
            error: Mutex::new(None),
            child: Mutex::new(None),
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            animated: AtomicBool::new(false),
            speed: AtomicU32::new(1000),
            ctx: ctx.clone(),
        });
        let worker = shared.clone();
        let job = source.clone();
        let spawned = std::thread::Builder::new()
            .name("background".into())
            .spawn(move || {
                if let Err(error) = play(&job, &worker)
                    && !worker.stopped()
                {
                    log::warn!("background {}: {error}", job.path.display());
                    *lock(&worker.error) = Some(error);
                    worker.ctx.request_repaint();
                }
            });
        if let Err(error) = spawned {
            *lock(&shared.error) = Some(error.to_string());
        }
        Self { source, shared }
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    pub fn error(&self) -> Option<String> {
        lock(&self.shared.error).clone()
    }

    pub fn animated(&self) -> bool {
        self.shared.animated.load(Ordering::Relaxed)
    }

    /// Says the window drew, and how the background should run.
    pub fn drive(&self, paused: bool, speed: f32) {
        *lock(&self.shared.seen) = Instant::now();
        self.shared.paused.store(paused, Ordering::Relaxed);
        self.shared.speed.store(
            (speed.clamp(0.1, 4.0) * 1000.0).round() as u32,
            Ordering::Relaxed,
        );
    }

    /// The newest frame, and how long ago the first one came.
    pub fn frame(&self) -> Option<(Arc<Frame>, Duration)> {
        let frame = lock(&self.shared.frame).clone()?;
        let age = lock(&self.shared.began).map_or(Duration::ZERO, |began| began.elapsed());
        Some((frame, age))
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        // Ends a read that waits for FFmpeg. The worker reaps it.
        if let Some(child) = lock(&self.shared.child).as_mut() {
            let _ = child.kill();
        }
    }
}

enum Kind {
    Still,
    Gif,
    WebP,
    Png,
    Video,
}

fn kind(path: &Path) -> Result<Kind, String> {
    use image::ImageFormat;
    let reader = image::ImageReader::open(path)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|error| error.to_string())?;
    Ok(match reader.format() {
        Some(ImageFormat::Gif) => Kind::Gif,
        Some(ImageFormat::WebP) => Kind::WebP,
        Some(ImageFormat::Png) => Kind::Png,
        Some(ImageFormat::Jpeg | ImageFormat::Bmp) => Kind::Still,
        _ => Kind::Video,
    })
}

fn open(path: &Path) -> Result<BufReader<std::fs::File>, String> {
    std::fs::File::open(path)
        .map(BufReader::new)
        .map_err(|error| error.to_string())
}

fn play(source: &Source, shared: &Shared) -> Result<(), String> {
    let path = source.path.as_path();
    let text = |error: image::ImageError| error.to_string();
    match kind(path)? {
        Kind::Still => still(path, shared),
        Kind::Gif => animate(shared, || {
            Ok(image::codecs::gif::GifDecoder::new(open(path)?)
                .map_err(text)?
                .into_frames())
        }),
        Kind::WebP => {
            let animated = image::codecs::webp::WebPDecoder::new(open(path)?)
                .map_err(text)?
                .has_animation();
            if !animated {
                return still(path, shared);
            }
            animate(shared, || {
                Ok(image::codecs::webp::WebPDecoder::new(open(path)?)
                    .map_err(text)?
                    .into_frames())
            })
        }
        Kind::Png => {
            let animated = image::codecs::png::PngDecoder::new(open(path)?)
                .map_err(text)?
                .is_apng()
                .map_err(text)?;
            if !animated {
                return still(path, shared);
            }
            animate(shared, || {
                Ok(image::codecs::png::PngDecoder::new(open(path)?)
                    .map_err(text)?
                    .apng()
                    .map_err(text)?
                    .into_frames())
            })
        }
        Kind::Video => video(source, shared),
    }
}

fn still(path: &Path, shared: &Shared) -> Result<(), String> {
    use image::ImageDecoder;
    let mut decoder = image::ImageReader::open(path)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(|error| error.to_string())?
        .into_decoder()
        .map_err(|error| error.to_string())?;
    let turned = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut picture =
        image::DynamicImage::from_decoder(decoder).map_err(|error| error.to_string())?;
    picture.apply_orientation(turned);
    if picture.width().max(picture.height()) > LARGEST {
        picture = picture.thumbnail(LARGEST, LARGEST);
    }
    let rgba = picture.into_rgba8();
    shared.publish(Frame {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    });
    Ok(())
}

/// Plays `frames` over and over, decoding each as it comes due.
fn animate<'a>(
    shared: &Shared,
    frames: impl Fn() -> Result<image::Frames<'a>, String>,
) -> Result<(), String> {
    let mut due = Instant::now();
    loop {
        let mut shown = 0_u32;
        for frame in frames()? {
            let frame = match frame {
                Ok(frame) => frame,
                // A damaged end still leaves the frames before it.
                Err(error) if shown > 0 => {
                    log::debug!("background animation ends early: {error}");
                    break;
                }
                Err(error) => return Err(error.to_string()),
            };
            let mut delay = Duration::from(frame.delay());
            if delay < SHORTEST_DELAY {
                delay = DEFAULT_DELAY;
            }
            let Some(next) = shared.pace(due, delay) else {
                return Ok(());
            };
            due = next;
            let picture = frame.into_buffer();
            shared.publish(Frame {
                width: picture.width(),
                height: picture.height(),
                rgba: picture.into_raw(),
            });
            shown += 1;
            if shown == 2 {
                shared.animated.store(true, Ordering::Relaxed);
            }
        }
        // One frame is a still picture.
        match shown {
            0 => return Err("the animation has no frames".into()),
            1 => return Ok(()),
            _ => {}
        }
    }
}

/// `ffmpeg` beside the program, or the one on the PATH.
fn ffmpeg() -> PathBuf {
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    std::env::current_exe()
        .ok()
        .and_then(|program| Some(program.parent()?.join(name)))
        .filter(|beside| beside.is_file())
        .unwrap_or_else(|| name.into())
}

fn ffmpeg_command(source: &Source) -> Command {
    let mut command = Command::new(ffmpeg());
    let size = format!(
        "fps={},scale=w='min(iw,{})':h='min(ih,{})':force_original_aspect_ratio=decrease:flags=bilinear",
        source.fps,
        // Wide enough for any ordinary screen of that height.
        source.height * 8 / 3,
        source.height,
    );
    command
        .args(["-hide_banner", "-loglevel", "error", "-nostdin"])
        .args(["-stream_loop", "-1", "-i"])
        .arg(&source.path)
        .args(["-map", "0:v:0", "-an", "-sn", "-dn", "-vf", &size])
        // Each frame says its own size, so nothing has to be probed first.
        .args(["-c:v", "pam", "-pix_fmt", "rgba", "-f", "image2pipe", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn video(source: &Source, shared: &Shared) -> Result<(), String> {
    let mut child = ffmpeg_command(source).spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            MISSING_FFMPEG.to_owned()
        } else {
            format!("FFmpeg: {error}")
        }
    })?;
    let stdout = child.stdout.take().ok_or("FFmpeg has no output")?;
    let stderr = child.stderr.take();
    *lock(&shared.child) = Some(child);
    // Read apart, so a talkative FFmpeg never blocks on a full pipe.
    let complaints = stderr.map(|stderr| {
        std::thread::spawn(move || {
            let mut last = String::new();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    last = line;
                }
            }
            last
        })
    });
    let mut reader = BufReader::with_capacity(1 << 20, stdout);
    let delay = Duration::from_secs(1) / source.fps;
    let mut due = Instant::now();
    let mut shown = 0_u32;
    let ended = loop {
        if shared.stopped() {
            break Ok(());
        }
        match read_pam(&mut reader) {
            Ok(Some(frame)) => {
                let Some(next) = shared.pace(due, delay) else {
                    break Ok(());
                };
                due = next;
                shared.publish(frame);
                shown += 1;
                if shown == 2 {
                    shared.animated.store(true, Ordering::Relaxed);
                }
            }
            Ok(None) => break Ok(()),
            Err(error) => break Err(error.to_string()),
        }
    };
    if let Some(mut child) = lock(&shared.child).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    drop(reader);
    let complaint = complaints
        .and_then(|thread| thread.join().ok())
        .unwrap_or_default();
    if shared.stopped() {
        return Ok(());
    }
    if shown == 0 {
        return Err(if complaint.is_empty() {
            "FFmpeg could not read the file".into()
        } else {
            complaint
        });
    }
    // The last frame stays on the screen whatever ended it.
    ended
}

pub const MISSING_FFMPEG: &str = "FFmpeg non trovato";

/// One image of a PAM stream, or `None` at its end.
fn read_pam(reader: &mut impl BufRead) -> std::io::Result<Option<Frame>> {
    let bad = |what: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, what.to_owned());
    let (mut width, mut height, mut depth) = (0_u32, 0_u32, 0_u32);
    let mut line = String::new();
    let mut first = true;
    loop {
        line.clear();
        if reader.by_ref().take(256).read_line(&mut line)? == 0 {
            return if first {
                Ok(None)
            } else {
                Err(bad("a frame header is cut short"))
            };
        }
        let text = line.trim();
        if first {
            if text != "P7" {
                return Err(bad("not a PAM frame"));
            }
            first = false;
            continue;
        }
        if text == "ENDHDR" {
            break;
        }
        if let Some((name, value)) = text.split_once(' ') {
            let number = || value.trim().parse::<u32>().unwrap_or(0);
            match name {
                "WIDTH" => width = number(),
                "HEIGHT" => height = number(),
                "DEPTH" => depth = number(),
                _ => {}
            }
        }
    }
    if depth != 4 || width == 0 || height == 0 || width > 16_384 || height > 16_384 {
        return Err(bad("an unexpected frame size"));
    }
    let mut rgba = vec![0; width as usize * height as usize * 4];
    reader.read_exact(&mut rgba)?;
    Ok(Some(Frame {
        width,
        height,
        rgba,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pam(width: u32, height: u32, fill: u8) -> Vec<u8> {
        let mut bytes = format!(
            "P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n"
        )
        .into_bytes();
        bytes.extend(std::iter::repeat_n(fill, (width * height * 4) as usize));
        bytes
    }

    #[test]
    fn frames_are_read_one_after_another_until_the_end() {
        let mut stream = pam(2, 3, 7);
        stream.extend(pam(4, 1, 9));
        let mut reader = BufReader::new(stream.as_slice());
        let first = read_pam(&mut reader).unwrap().unwrap();
        assert_eq!(
            (first.width, first.height, first.rgba.len(), first.rgba[0]),
            (2, 3, 24, 7)
        );
        let second = read_pam(&mut reader).unwrap().unwrap();
        assert_eq!((second.width, second.height, second.rgba[0]), (4, 1, 9));
        assert!(read_pam(&mut reader).unwrap().is_none());
    }

    #[test]
    fn a_broken_or_cut_stream_is_an_error() {
        assert!(read_pam(&mut BufReader::new(&b"hello\n"[..])).is_err());
        let mut cut = pam(2, 2, 1);
        cut.truncate(cut.len() - 3);
        assert!(read_pam(&mut BufReader::new(cut.as_slice())).is_err());
    }

    /// Waits for `wanted` different frames.
    fn frames(player: &Player, wanted: usize) -> Vec<Arc<Frame>> {
        let until = Instant::now() + Duration::from_secs(15);
        let mut found: Vec<Arc<Frame>> = Vec::new();
        while found.len() < wanted && Instant::now() < until {
            player.drive(false, 1.0);
            assert_eq!(player.error(), None);
            if let Some((frame, _)) = player.frame()
                && found.last().is_none_or(|last| !Arc::ptr_eq(last, &frame))
            {
                found.push(frame);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(found.len(), wanted);
        found
    }

    #[test]
    fn a_gif_plays_round_and_round() {
        let path = std::env::temp_dir().join(format!("sf-bg-{}.gif", std::process::id()));
        {
            let mut encoder =
                image::codecs::gif::GifEncoder::new(std::fs::File::create(&path).unwrap());
            for shade in [0_u8, 255] {
                encoder
                    .encode_frame(image::Frame::from_parts(
                        image::RgbaImage::from_pixel(4, 4, image::Rgba([shade, shade, shade, 255])),
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(30, 1),
                    ))
                    .unwrap();
            }
        }
        let source = Source {
            path: path.clone(),
            fps: 30,
            height: 720,
        };
        let player = Player::start(source, &egui::Context::default());
        let seen = frames(&player, 5);
        assert!(player.animated());
        assert_ne!(seen[0].rgba[0], seen[1].rgba[0]);
        assert_eq!(seen[0].rgba[0], seen[2].rgba[0]);
        drop(player);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_missing_file_is_reported() {
        let source = Source {
            path: "does-not-exist.png".into(),
            fps: 30,
            height: 720,
        };
        let player = Player::start(source, &egui::Context::default());
        let until = Instant::now() + Duration::from_secs(5);
        while player.error().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(player.error().is_some());
    }
}
