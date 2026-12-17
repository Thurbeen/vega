use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender, SyncSender, TrySendError};
use std::sync::{Mutex, PoisonError};
use std::thread;

use image::{ImageReader, Limits};

use super::Msg;

pub(super) const WIDEST: usize = 56;
const LARGEST: u32 = 4096;
const PIXELS: u64 = 4 << 20;
const MEMORY: u64 = 32 << 20;
const QUEUED: usize = 32;

pub type Pixel = [u8; 3];
pub type Rows = Vec<Vec<(Pixel, Pixel)>>;

pub(super) fn named(dir: &Path, src: &str) -> Option<PathBuf> {
    let name = src.rsplit(['/', '\\']).next().unwrap_or_default();
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains([':', '\0']);
    plain.then(|| dir.join(name))
}

type Job = (PathBuf, usize);

#[derive(Debug)]
pub(super) struct Decoder {
    msgs: Sender<Msg>,
    jobs: Mutex<Option<SyncSender<Job>>>,
}

impl Decoder {
    pub fn new(msgs: Sender<Msg>) -> Self {
        Self {
            msgs,
            jobs: Mutex::new(None),
        }
    }

    pub fn read(&self, path: PathBuf, cols: usize) {
        let mut jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        if jobs.is_none() {
            *jobs = self.start();
        }
        let sent = match jobs.as_ref() {
            Some(queue) => queue.try_send((path, cols)),
            None => Err(TrySendError::Disconnected((path, cols))),
        };
        let (path, cols) = match sent {
            Ok(()) => return,
            Err(TrySendError::Full(job)) => job,
            Err(TrySendError::Disconnected(job)) => {
                *jobs = None;
                job
            }
        };
        let rows = None;
        let _ = self.msgs.send(Msg::Picture { path, cols, rows });
    }

    fn start(&self) -> Option<SyncSender<Job>> {
        let (queue, jobs) = mpsc::sync_channel::<Job>(QUEUED);
        let msgs = self.msgs.clone();
        let work = move || {
            for (path, cols) in jobs {
                let rows = half_blocks(&path, cols);
                if msgs.send(Msg::Picture { path, cols, rows }).is_err() {
                    return;
                }
            }
        };
        let named = thread::Builder::new().name("vega-pictures".to_owned());
        named.spawn(work).ok().map(|_| queue)
    }
}

pub fn half_blocks(path: &Path, cols: usize) -> Option<Rows> {
    let cols = cols.clamp(1, WIDEST);
    let raw = crate::web::image_at(path)?;
    let sized = ImageReader::new(Cursor::new(&raw))
        .with_guessed_format()
        .ok()?;
    let (wide, tall) = sized.into_dimensions().ok()?;
    if u64::from(wide) * u64::from(tall) > PIXELS {
        return None;
    }
    let mut reader = ImageReader::new(Cursor::new(&raw))
        .with_guessed_format()
        .ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST);
    limits.max_image_height = Some(LARGEST);
    limits.max_alloc = Some(MEMORY);
    reader.limits(limits);
    let picture = reader.decode().ok()?.into_rgba8();
    let (wide, tall) = (picture.width() as usize, picture.height() as usize);
    if wide == 0 || tall == 0 {
        return None;
    }
    let rows = ((cols * tall / wide).clamp(2, 2 * cols) / 2) * 2;
    let at = |x: usize, y: usize| -> Pixel {
        let (px, py) = ((x * wide / cols) as u32, (y * tall / rows) as u32);
        let [r, g, b, a] = picture.get_pixel(px, py).0;
        [r, g, b].map(|c| (u16::from(c) * u16::from(a) / 255) as u8)
    };
    Some(
        (0..rows)
            .step_by(2)
            .map(|y| (0..cols).map(|x| (at(x, y), at(x, y + 1))).collect())
            .collect(),
    )
}
