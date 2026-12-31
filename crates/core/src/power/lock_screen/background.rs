// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What stands behind the lock screen's indicator besides the look's own picture: the screen as
//! it is, blurred and darkened, or the pictures of a folder.
//!
//! For the screen, grim takes a picture of each display, all at once. It is shrunk here: grim's
//! own `-s` takes ten times as long as the picture itself, on a wide display most of a second. A
//! box blur in three passes, which comes close to a Gaussian one, and a PNG without compression
//! keep the rest quick. swaylock reads its pictures before it locks, and
//! `swaylock -f` returns once the screen is locked, so the pictures are removed right then:
//! [`Shots`] owns them. They are in a folder of `$XDG_RUNTIME_DIR` only the user can read.
//!
//! Nothing here keeps the screen from locking: a display whose picture isn't there in time
//! shows what the look has for it.

use std::io::{Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::Image;
use crate::wallpaper::pictures_in;

/// The program that takes the pictures of the displays.
pub const GRIM: &str = "grim";
/// How long the pictures may take, of the displays or from a folder, before the screen locks
/// without them.
const LIMIT: Duration = Duration::from_millis(1000);
/// How many pixels of the display become one of its picture, along each side: a blurred picture
/// has no details to lose.
const SHRINK: usize = 4;
/// The start of the name of the folder of the pictures, before the process that made it and a
/// number: two locks of one process don't share a folder.
const FOLDER: &str = "sway-things-lock-";
/// The number of the next folder of this process.
static NEXT: AtomicU32 = AtomicU32::new(0);

/// What stands behind the indicator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Background {
    /// The look's own color and pictures.
    Look,
    /// The screen as it is when it locks.
    Screen(Effect),
    /// The pictures of a folder, one per display. They are read when it locks; without any, the
    /// look has its own.
    Folder {
        /// The folder.
        folder: PathBuf,
        /// Whether each lock deals them anew.
        shuffle: bool,
    },
}

/// What is done to the picture of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effect {
    /// The strength of the blur, in percent.
    pub blur: u32,
    /// How much darker it gets, in percent.
    pub darken: u32,
}

/// The pictures of the displays, which are removed with this value.
#[derive(Debug)]
pub struct Shots {
    folder: PathBuf,
    /// The displays with their pictures.
    pub images: Vec<Image>,
}

impl Drop for Shots {
    fn drop(&mut self) {
        remove(&self.folder);
    }
}

/// Removes `folder` with the pictures in it.
fn remove(folder: &Path) {
    #[allow(
        clippy::let_underscore_must_use,
        reason = "a folder that is gone already is what is wanted, and the next lock tries again"
    )]
    let _ = std::fs::remove_dir_all(folder);
}

/// One picture of `pictures` for each of `displays`, in order and from the start again when they
/// run out; with `seed`, dealt in an order that comes from it. One that isn't `usable` is left
/// out, and no more are asked for than there are displays.
pub fn deal(
    displays: &[String],
    pictures: &[PathBuf],
    seed: Option<u64>,
    usable: impl Fn(&Path) -> bool,
) -> Vec<Image> {
    let mut order: Vec<&PathBuf> = pictures.iter().collect();
    if let Some(mut seed) = seed {
        // Fisher-Yates, with a xorshift for the numbers: nothing here is secret.
        seed |= 1;
        for last in (1..order.len()).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let other = usize::try_from(seed % (last as u64 + 1)).unwrap_or(0);
            order.swap(last, other);
        }
    }
    order.retain({
        let mut missing = displays.len();
        move |picture| {
            let taken = missing > 0 && usable(picture);
            missing -= usize::from(taken);
            taken
        }
    });
    displays
        .iter()
        .zip(order.into_iter().cycle())
        .map(|(display, picture)| Image {
            output: Some(display.clone()),
            path: picture.clone(),
        })
        .collect()
}

/// One picture of `folder` for each of `displays` ([`deal`]); none if there are none, or if they
/// can't be read in time: swaylock reads its pictures before it locks, so one on a network drive
/// that doesn't answer would keep the screen open.
///
/// # Blocking
///
/// Reads `folder`, at most [`LIMIT`].
pub fn from_folder(displays: &[String], folder: &Path, seed: Option<u64>) -> Vec<Image> {
    let (displays, folder) = (displays.to_vec(), folder.to_path_buf());
    within(LIMIT, move || {
        let pictures = pictures_in(&folder).unwrap_or_default();
        // Read whole, so swaylock finds them in the page cache right after.
        deal(&displays, &pictures, seed, |picture| {
            std::fs::File::open(picture)
                .and_then(|mut file| std::io::copy(&mut file, &mut std::io::sink()))
                .is_ok()
        })
    })
    .unwrap_or_default()
}

/// Those of `images` whose files answer in time, whether they can be read or not: swaylock leaves
/// out one that is gone, but waits for one on a network drive that doesn't answer before it locks.
/// Takes at most [`LIMIT`] for all.
pub fn answering(images: Vec<Image>) -> Vec<Image> {
    let until = Instant::now() + LIMIT;
    let (sender, receiver) = mpsc::channel();
    let count = images.len();
    for (index, image) in images.iter().enumerate() {
        let (sender, path) = (sender.clone(), image.path.clone());
        std::thread::spawn(move || {
            // Read whole, so swaylock finds it in the page cache right after.
            if let Ok(mut file) = std::fs::File::open(path) {
                // One that can't be read has answered too.
                drop(std::io::copy(&mut file, &mut std::io::sink()));
            }
            crate::channel::tell_thread(&sender, index);
        });
    }
    let answered: Vec<usize> = (0..count)
        .map_while(|_| {
            receiver
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .ok()
        })
        .collect();
    images
        .into_iter()
        .enumerate()
        .filter(|(index, _)| answered.contains(index))
        .map(|(_, image)| image)
        .collect()
}

/// What `work` gives, or `None` if it takes longer than `limit`: then its thread is left behind.
/// Waits for it that long, so not for the main loop.
fn within<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || crate::channel::tell_thread(&sender, work()));
    receiver.recv_timeout(limit).ok()
}

/// The pictures of `displays` as they are now, with `effect`; `None` without grim, without
/// `$XDG_RUNTIME_DIR` or if none was there in time.
///
/// # Blocking
///
/// Waits for grim, at most [`LIMIT`].
pub fn take(displays: &[String], effect: Effect) -> Option<Shots> {
    let grim = crate::delegate::find_program(GRIM, std::env::var_os("PATH").as_deref())?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)?;
    take_with(&grim, &runtime, displays, effect, LIMIT)
}

/// [`take`] with the program `grim`, a folder in `runtime`, and at most `limit`.
///
/// # Blocking
///
/// Waits for grim.
pub(super) fn take_with(
    grim: &Path,
    runtime: &Path,
    displays: &[String],
    effect: Effect,
    limit: Duration,
) -> Option<Shots> {
    let until = Instant::now() + limit;
    sweep(runtime);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = runtime.join(format!("{FOLDER}{}-{number}", std::process::id()));
    remove(&folder);
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&folder)
        .ok()?;
    // From here on the folder goes whatever happens.
    let mut shots = Shots {
        folder,
        images: Vec::new(),
    };
    let (sender, receiver) = mpsc::channel();
    let mut running = Vec::new();
    for (index, display) in displays.iter().enumerate() {
        let child = Command::new(grim)
            .args(["-t", "ppm", "-o", display, "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { continue };
        let Some(mut stdout) = child.stdout.take() else {
            crate::child::end(&mut child);
            continue;
        };
        running.push(child);
        let sender = sender.clone();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let png = stdout
                .read_to_end(&mut bytes)
                .ok()
                .and_then(|_| Picture::from_ppm(&bytes))
                .map(|picture| picture.shrunk(SHRINK).with(effect).to_png());
            crate::channel::tell_thread(&sender, (index, png));
        });
    }
    drop(sender);
    // Ends once every thread is done, or at the limit.
    while let Ok((index, png)) =
        receiver.recv_timeout(until.saturating_duration_since(Instant::now()))
    {
        let Some((png, display)) = png.zip(displays.get(index)) else {
            continue;
        };
        let path = shots.folder.join(format!("{index}.png"));
        if write(&path, &png).is_ok() {
            shots.images.push(Image {
                output: Some(display.clone()),
                path,
            });
        }
    }
    for child in &mut running {
        crate::child::end(child);
    }
    (!shots.images.is_empty()).then_some(shots)
}

/// `rgb`, a picture `width` pixels wide with three bytes per pixel, blurred by `strength`
/// percent as the screen behind the indicator is: for a preview of it, at about the size the
/// screen's picture is blurred at. `None` if `rgb` isn't such a picture.
pub fn blurred(width: usize, height: usize, rgb: Vec<u8>, strength: u32) -> Option<Vec<u8>> {
    let size = width.checked_mul(height)?.checked_mul(3)?;
    (size > 0 && rgb.len() == size).then(|| {
        Picture {
            width,
            height,
            bytes: rgb,
        }
        .with(Effect {
            blur: strength,
            darken: 0,
        })
        .bytes
    })
}

/// Writes `bytes` to the new file `path`, which only the user can read.
fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(bytes)
}

/// Removes the folders in `runtime` whose process is gone: it ended before it could.
///
/// # Blocking
///
/// Reads `runtime`.
fn sweep(runtime: &Path) {
    let Ok(entries) = std::fs::read_dir(runtime) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let left_behind = entry
            .file_name()
            .to_str()
            .and_then(|name| name.strip_prefix(FOLDER))
            .and_then(|name| name.split_once('-'))
            .and_then(|(process, _)| process.parse::<u32>().ok())
            .is_some_and(|process| !Path::new("/proc").join(process.to_string()).exists());
        if left_behind {
            remove(&entry.path());
        }
    }
}

/// A picture: three bytes per pixel, red, green and blue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Picture {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) bytes: Vec<u8>,
}

impl Picture {
    /// The picture of the binary PPM `bytes`, as grim writes it; `None` for anything else, also
    /// for one that was cut off.
    pub(super) fn from_ppm(bytes: &[u8]) -> Option<Self> {
        let mut rest = bytes.strip_prefix(b"P6")?;
        let mut numbers = [0_usize; 3];
        for number in &mut numbers {
            let start = rest.iter().position(|byte| !byte.is_ascii_whitespace())?;
            rest = rest.get(start..)?;
            let end = rest.iter().position(u8::is_ascii_whitespace)?;
            let (digits, after) = rest.split_at_checked(end)?;
            *number = std::str::from_utf8(digits).ok()?.parse().ok()?;
            rest = after;
        }
        let [width, height, most] = numbers;
        // One blank after the header, then the pixels.
        let pixels = rest.get(1..)?;
        let size = width.checked_mul(height)?.checked_mul(3)?;
        (most == 255 && size > 0 && pixels.len() == size).then(|| Self {
            width,
            height,
            bytes: pixels.to_vec(),
        })
    }

    /// The picture with one pixel for each square of `factor` pixels a side, their mean; at the
    /// right and lower edge of what is left of a square.
    pub(super) fn shrunk(&self, factor: usize) -> Self {
        let factor = factor.max(1);
        let width = self.width.div_ceil(factor);
        let height = self.height.div_ceil(factor);
        let mut bytes = Vec::with_capacity(width * height * 3);
        let row = self.width * 3;
        let mut sums = vec![[0_u32; 4]; width];
        for rows in self.bytes.chunks(row * factor) {
            sums.fill([0; 4]);
            for pixels in rows.chunks_exact(row) {
                for (sum, square) in sums.iter_mut().zip(pixels.chunks(factor * 3)) {
                    for pixel in square.as_chunks::<3>().0 {
                        for (sum, value) in sum.iter_mut().zip(pixel) {
                            *sum += u32::from(*value);
                        }
                        sum[3] += 1;
                    }
                }
            }
            for [red, green, blue, count] in &sums {
                bytes.extend(
                    [red, green, blue]
                        .map(|sum| u8::try_from(sum / count.max(&1)).unwrap_or(u8::MAX)),
                );
            }
        }
        Self {
            width,
            height,
            bytes,
        }
    }

    /// The picture with `effect`.
    pub(super) fn with(mut self, effect: Effect) -> Self {
        let radius = self.radius(effect.blur);
        if radius > 0 {
            let mut other = vec![0; self.bytes.len()];
            let row = self.width * 3;
            for _ in 0..3 {
                // Along the rows, then along the columns.
                for start in (0..self.bytes.len()).step_by(row) {
                    for channel in 0..3 {
                        smooth(
                            &self.bytes,
                            &mut other,
                            Line {
                                start: start + channel,
                                step: 3,
                                length: self.width,
                            },
                            radius,
                        );
                    }
                }
                for start in 0..row {
                    smooth(
                        &other,
                        &mut self.bytes,
                        Line {
                            start,
                            step: row,
                            length: self.height,
                        },
                        radius,
                    );
                }
            }
        }
        let light = 100 - effect.darken.min(100);
        for byte in &mut self.bytes {
            *byte = u8::try_from(u32::from(*byte) * light / 100).unwrap_or(u8::MAX);
        }
        self
    }

    /// The radius of each pass for a blur of `strength` percent: by the longer side, so the blur
    /// looks the same on every display, a turned one too. 50 percent of a picture 480 pixels
    /// wide, a display of 1920, is a Gaussian blur with a deviation of 12; three passes of a box
    /// as wide as twice that come to the same.
    fn radius(&self, strength: u32) -> usize {
        let strength = usize::try_from(strength.min(100)).unwrap_or(100);
        self.width.max(self.height) * strength / 2000
    }

    /// The picture as a PNG, not compressed: it is read once, from memory, right away.
    pub(super) fn to_png(&self) -> Vec<u8> {
        let mut rows = Vec::with_capacity(self.bytes.len() + self.height);
        for row in self.bytes.chunks_exact(self.width * 3) {
            // No filter.
            rows.push(0);
            rows.extend_from_slice(row);
        }
        // A zlib stream of stored blocks.
        let mut data = vec![0x78, 0x01];
        let mut blocks = rows.chunks(usize::from(u16::MAX)).peekable();
        while let Some(block) = blocks.next() {
            let length = u16::try_from(block.len()).unwrap_or(u16::MAX);
            data.push(u8::from(blocks.peek().is_none()));
            data.extend_from_slice(&length.to_le_bytes());
            data.extend_from_slice(&(!length).to_le_bytes());
            data.extend_from_slice(block);
        }
        data.extend_from_slice(&adler32(&rows).to_be_bytes());
        let mut header = Vec::with_capacity(13);
        for size in [self.width, self.height] {
            header.extend_from_slice(&u32::try_from(size).unwrap_or(0).to_be_bytes());
        }
        // Eight bits per channel, RGB, and the only compression, filter and no interlacing.
        header.extend_from_slice(&[8, 2, 0, 0, 0]);
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (kind, content) in [
            (b"IHDR", header.as_slice()),
            (b"IDAT", data.as_slice()),
            (b"IEND", &[]),
        ] {
            let length = u32::try_from(content.len()).unwrap_or(0);
            png.extend_from_slice(&length.to_be_bytes());
            let start = png.len();
            png.extend_from_slice(kind);
            png.extend_from_slice(content);
            let sum = crc32(png.get(start..).unwrap_or_default());
            png.extend_from_slice(&sum.to_be_bytes());
        }
        png
    }
}

/// One channel of a row or a column: where it starts, how far its pixels are apart, and how many
/// there are.
#[derive(Debug, Clone, Copy)]
struct Line {
    start: usize,
    step: usize,
    length: usize,
}

/// Writes the mean of the `radius` pixels on each side of each pixel of `line` in `from` to `to`;
/// the pixels at the edge count for those beyond it.
fn smooth(from: &[u8], to: &mut [u8], line: Line, radius: usize) {
    let at = |index: usize| {
        let index = line.start + index.min(line.length - 1) * line.step;
        from.get(index).copied().map_or(0, usize::from)
    };
    let size = radius * 2 + 1;
    let mut sum = at(0) * (radius + 1) + (1..=radius).map(at).sum::<usize>();
    for index in 0..line.length {
        if let Some(byte) = to.get_mut(line.start + index * line.step) {
            *byte = u8::try_from(sum / size).unwrap_or(u8::MAX);
        }
        sum = sum + at(index + radius + 1) - at(index.saturating_sub(radius));
    }
}

/// The checksum of a PNG's parts.
fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0_u32; 256];
    for (value, entry) in (0_u32..).zip(&mut table) {
        *entry = (0..8).fold(value, |sum, _| {
            if sum & 1 == 1 {
                0xedb8_8320 ^ (sum >> 1)
            } else {
                sum >> 1
            }
        });
    }
    !bytes.iter().fold(u32::MAX, |sum, byte| {
        let index = usize::from(sum.to_le_bytes()[0] ^ byte);
        table.get(index).copied().unwrap_or(0) ^ (sum >> 8)
    })
}

/// The checksum of a zlib stream.
fn adler32(bytes: &[u8]) -> u32 {
    let (mut low, mut high) = (1_u32, 0_u32);
    // As many bytes as fit before the sums overflow.
    for chunk in bytes.chunks(5552) {
        for byte in chunk {
            low += u32::from(*byte);
            high += low;
        }
        low %= 65521;
        high %= 65521;
    }
    (high << 16) | low
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    /// No blur and no darkening.
    const PLAIN: Effect = Effect { blur: 0, darken: 0 };

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    #[test]
    fn a_ppm_is_read_only_when_it_is_whole() {
        let picture = Picture::from_ppm(b"P6\n2 1\n255\nabcdef").unwrap();
        assert_eq!((picture.width, picture.height), (2, 1));
        assert_eq!(picture.bytes, b"abcdef");
        for broken in [
            b"P6\n2 1\n255\nabcde".as_slice(),
            b"P6\n2 1\n255",
            b"P6\n0 1\n255\n",
            b"P6\n2 1\n65535\nabcdefabcdef",
            b"P5\n2 1\n255\nab",
            b"",
        ] {
            assert_eq!(Picture::from_ppm(broken), None, "{broken:?}");
        }
    }

    #[test]
    fn a_shrunk_picture_has_the_mean_of_each_square() {
        // Three by three, so the right and lower squares are cut off; only red changes.
        let reds = [0, 10, 100, 20, 30, 200, 50, 70, 90];
        let picture = Picture {
            width: 3,
            height: 3,
            bytes: reds.iter().flat_map(|&red| [red, 7, 9]).collect(),
        };
        let shrunk = picture.shrunk(2);
        assert_eq!((shrunk.width, shrunk.height), (2, 2));
        let expected: Vec<u8> = [15, 150, 60, 90]
            .into_iter()
            .flat_map(|red| [red, 7, 9])
            .collect();
        assert_eq!(shrunk.bytes, expected);
        assert_eq!(picture.shrunk(1), picture);
        // A whole display in one square.
        assert_eq!(picture.shrunk(8).bytes.len(), 3);
    }

    #[test]
    fn the_blur_spreads_a_dot_evenly_and_keeps_a_plain_picture() {
        let effect = Effect {
            blur: 50,
            darken: 0,
        };
        let size = 80;
        let plain = Picture {
            width: size,
            height: size,
            bytes: vec![200; size * size * 3],
        };
        assert_eq!(plain.clone().with(effect), plain);
        let mut dot = Picture {
            bytes: vec![0; size * size * 3],
            ..plain.clone()
        };
        let pixel = |x: usize, y: usize| (y * size + x) * 3;
        // A red square in the middle.
        for y in 35..45 {
            for x in 35..45 {
                dot.bytes[pixel(x, y)] = 255;
            }
        }
        let blurred = dot.with(effect).bytes;
        assert!(blurred[pixel(40, 40)] < 255);
        assert!(blurred[pixel(33, 40)] > 0);
        assert_eq!(blurred[pixel(33, 40)], blurred[pixel(40, 33)]);
        assert_eq!(blurred[pixel(5, 5)], 0);
        // Only the red channel has anything.
        assert!(
            blurred
                .as_chunks::<3>()
                .0
                .iter()
                .all(|rgb| rgb[1..] == [0, 0])
        );
        // Darker by a quarter.
        let dark = plain.with(Effect {
            blur: 0,
            darken: 25,
        });
        assert!(dark.bytes.iter().all(|byte| *byte == 150));
    }

    #[test]
    fn a_preview_is_blurred_as_the_screen_is() {
        let mut rgb = vec![0; 40 * 20 * 3];
        rgb[(10 * 40 + 20) * 3] = 255;
        let blurred = blurred(40, 20, rgb.clone(), 100).unwrap();
        assert_ne!(blurred, rgb);
        let picture = Picture {
            width: 40,
            height: 20,
            bytes: rgb.clone(),
        };
        let effect = Effect {
            blur: 100,
            darken: 0,
        };
        assert_eq!(blurred, picture.with(effect).bytes);
        assert_eq!(super::blurred(40, 20, rgb[1..].to_vec(), 100), None);
        assert_eq!(super::blurred(0, 20, Vec::new(), 100), None);
    }

    #[test]
    fn a_turned_display_is_blurred_as_much_as_one_that_isn_t() {
        let picture = |width, height| Picture {
            width,
            height,
            bytes: vec![0; width * height * 3],
        };
        let (wide, tall) = (picture(480, 270), picture(270, 480));
        assert_eq!(wide.radius(100), 24);
        assert_eq!(tall.radius(100), wide.radius(100));
        assert_eq!(tall.radius(50), wide.radius(50));
    }

    #[test]
    fn the_png_has_its_parts_and_checksums() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
        let picture = Picture {
            width: 2,
            height: 1,
            bytes: b"abcdef".to_vec(),
        };
        let png = picture.to_png();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x02\0\0\0\x01\x08\x02"));
        // One stored block: the filter's byte and the pixels.
        let data = b"IDAT\x78\x01\x01\x07\x00\xf8\xff\0abcdef";
        assert!(png.windows(data.len()).any(|part| part == data));
        assert!(png.ends_with(b"IEND\xae\x42\x60\x82"));
    }

    #[test]
    fn the_pictures_are_dealt_one_per_display() {
        let pictures: Vec<PathBuf> = ["/a", "/b", "/c"].map(PathBuf::from).to_vec();
        let displays = names(&["DP-1", "DP-2", "DP-3"]);
        let paths = |images: Vec<Image>| -> Vec<PathBuf> {
            images.into_iter().map(|image| image.path).collect()
        };
        assert_eq!(paths(deal(&displays, &pictures, None, |_| true)), pictures);
        // Again from the start when they run out, and nothing from nothing.
        let one = paths(deal(&displays, &pictures[..1], Some(7), |_| true));
        assert_eq!(one, ["/a", "/a", "/a"].map(PathBuf::from));
        assert_eq!(deal(&displays, &[], Some(7), |_| true), []);
        // Shuffled: every picture once, in more than one order.
        let mut orders = std::collections::BTreeSet::new();
        for seed in (1..=50).map(|seed: u64| seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)) {
            let dealt = paths(deal(&displays, &pictures, Some(seed), |_| true));
            let mut sorted = dealt.clone();
            sorted.sort();
            assert_eq!(sorted, pictures);
            orders.insert(dealt);
        }
        assert_eq!(orders.len(), 6);
    }

    #[test]
    fn a_seed_deals_the_same_order_every_time() {
        let pictures: Vec<PathBuf> = ["/a", "/b", "/c", "/d", "/e"].map(PathBuf::from).to_vec();
        let displays = names(&["DP-1", "DP-2", "DP-3", "DP-4", "DP-5"]);
        let paths = |seed: u64| -> Vec<PathBuf> {
            deal(&displays, &pictures, Some(seed), |_| true)
                .into_iter()
                .map(|image| image.path)
                .collect()
        };
        for seed in [1, 2, 42, u64::MAX] {
            assert_eq!(paths(seed), paths(seed), "{seed}");
        }
    }

    #[test]
    fn a_picture_that_isn_t_usable_is_left_out_and_no_more_are_asked_for() {
        let pictures: Vec<PathBuf> = ["/a", "/b", "/c", "/d"].map(PathBuf::from).to_vec();
        let displays = names(&["DP-1", "DP-2"]);
        let asked = std::cell::Cell::new(0);
        let usable = |path: &Path| {
            asked.set(asked.get() + 1);
            path != Path::new("/b")
        };
        let dealt: Vec<PathBuf> = deal(&displays, &pictures, None, usable)
            .into_iter()
            .map(|image| image.path)
            .collect();
        assert_eq!(dealt, ["/a", "/c"].map(PathBuf::from));
        assert_eq!(asked.get(), 3);
    }

    #[test]
    fn a_plain_line_stays_as_it_is() {
        let from = [100_u8; 6];
        let mut to = [0_u8; 6];
        let line = Line {
            start: 0,
            step: 1,
            length: 6,
        };
        smooth(&from, &mut to, line, 2);
        assert_eq!(to, from);
        // A step at the edge: the edge's pixel counts for those beyond it.
        let from = [0, 0, 0, 0, 250, 250];
        smooth(&from, &mut to, line, 1);
        assert_eq!(to, [0, 0, 0, 83, 166, 250]);
    }

    #[test]
    fn a_folder_that_takes_too_long_gives_nothing() {
        let late = || std::thread::sleep(Duration::from_secs(30));
        let started = Instant::now();
        assert_eq!(within(Duration::from_millis(50), late), None);
        assert!(started.elapsed() < Duration::from_secs(10));
        // One that answers gives its pictures, but none that can't be read.
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink("/nonexistent", dir.path().join("a.png")).unwrap();
        std::fs::write(dir.path().join("b.png"), "picture").unwrap();
        let images = from_folder(&names(&["DP-1", "DP-2"]), dir.path(), None);
        let shown: Vec<_> = images.into_iter().map(|image| image.path).collect();
        assert_eq!(shown, [dir.path().join("b.png"), dir.path().join("b.png")]);
        let missing = dir.path().join("missing");
        assert_eq!(from_folder(&names(&["DP-1"]), &missing, None), []);
    }

    /// A stand-in for grim: a picture for `DP-1`, half a picture for `DP-2`, and nothing in time
    /// for any other display.
    fn grim(dir: &Path) -> PathBuf {
        let path = dir.join("grim");
        std::fs::write(
            &path,
            "#!/bin/sh\ncase \"$4\" in\n  DP-1) printf 'P6\\n2 1\\n255\\nabcdef' ;;\n  \
             DP-2) printf 'P6\\n2 1\\n255\\nabc' ;;\n  *) exec sleep 30 ;;\nesac\n",
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn a_display_that_takes_too_long_goes_without_and_nothing_stays_behind() {
        let dir = tempfile::tempdir().unwrap();
        let grim = grim(dir.path());
        let runtime = dir.path().join("run");
        std::fs::create_dir(&runtime).unwrap();
        // Left behind by a process that is gone, and something of someone else's.
        std::fs::create_dir(runtime.join(format!("{FOLDER}4294967295-0"))).unwrap();
        std::fs::create_dir(runtime.join("sway-things-lock-mine")).unwrap();
        let started = Instant::now();
        let limit = Duration::from_secs(2);
        let shots = take_with(
            &grim,
            &runtime,
            &names(&["DP-1", "DP-2", "HDMI-A-1"]),
            PLAIN,
            limit,
        )
        .unwrap();
        assert!(started.elapsed() < limit + Duration::from_secs(5));
        let [image] = shots.images.as_slice() else {
            panic!("{:?}", shots.images);
        };
        assert_eq!(image.output.as_deref(), Some("DP-1"));
        assert!(std::fs::read(&image.path).unwrap().starts_with(b"\x89PNG"));
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&image.path), 0o600);
        assert_eq!(mode(image.path.parent().unwrap()), 0o700);
        drop(shots);
        // No picture at all: none, and no folder either.
        let none = take_with(
            &grim,
            &runtime,
            &names(&["DP-2"]),
            PLAIN,
            Duration::from_secs(5),
        );
        assert!(none.is_none());
        let left: Vec<_> = std::fs::read_dir(&runtime)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["sway-things-lock-mine"]);
    }
}
