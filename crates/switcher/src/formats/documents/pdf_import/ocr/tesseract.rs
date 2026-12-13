//! Optional local second opinion for faint typewritten scans. The bundled engine remains
//! available on every platform. No shell, downloads, temporary files or network are used.
use super::Word;
use image::{GrayImage, Luma};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MAX_ATLAS_PIXELS: u64 = 12_000_000;
const MAX_OUTPUT_BYTES: u64 = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(20);

struct Region {
    source: [u32; 4],
    top: u32,
    bottom: u32,
}

struct Atlas {
    image: GrayImage,
    regions: Vec<Region>,
    pad: u32,
}

/// Give Tesseract one clean column of printed rows, with enough white space to avoid
/// merging adjacent typewriter lines. Map each word back to its original row and column.
/// This also keeps punch holes, revision stars, underlines and scanner borders out of its
/// page-layout analysis. Both engines see the same ink; selection does not spell-correct
/// or rewrite either engine's recognised words.
fn atlas(image: &GrayImage, rows: &[[u32; 4]]) -> Option<Atlas> {
    if rows.is_empty() || rows.len() > 256 {
        return None;
    }
    let pad = 12;
    let mut width = 0_u32;
    let mut height = pad;
    let mut regions = Vec::new();
    for &[left, top, right, bottom] in rows {
        if right <= left || bottom <= top || right > image.width() || bottom > image.height() {
            return None;
        }
        width = width.max(right - left + pad * 2);
        let end = height.checked_add(bottom - top)?;
        regions.push(Region {
            source: [left, top, right, bottom],
            top: height,
            bottom: end,
        });
        height = end.checked_add(pad * 2)?;
    }
    if u64::from(width) * u64::from(height) > MAX_ATLAS_PIXELS {
        return None;
    }
    let mut raster = GrayImage::from_pixel(width, height, Luma([255]));
    for region in &regions {
        let [left, top, right, bottom] = region.source;
        let crop = image::imageops::crop_imm(image, left, top, right - left, bottom - top);
        image::imageops::replace(
            &mut raster,
            &crop.to_image(),
            i64::from(pad),
            i64::from(region.top),
        );
    }
    Some(Atlas {
        image: raster,
        regions,
        pad,
    })
}

fn executable() -> Option<&'static Path> {
    static EXECUTABLE: OnceLock<Option<PathBuf>> = OnceLock::new();
    EXECUTABLE
        .get_or_init(|| {
            if let Some(path) = std::env::var_os("SCRUPULOUS_STUDIO_TESSERACT")
                .or_else(|| std::env::var_os("SCRIPTCRAFT_TESSERACT"))
            {
                let path = PathBuf::from(path);
                return path.is_file().then_some(path);
            }
            let name = if cfg!(windows) {
                "tesseract.exe"
            } else {
                "tesseract"
            };
            let mut candidates = std::env::var_os("PATH")
                .map(|path| {
                    std::env::split_paths(&path)
                        .map(|dir| dir.join(name))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            // Finder-launched macOS apps do not inherit the user's shell PATH.
            #[cfg(target_os = "macos")]
            candidates.extend([
                PathBuf::from("/opt/homebrew/bin/tesseract"),
                PathBuf::from("/usr/local/bin/tesseract"),
            ]);
            candidates
                .into_iter()
                .find(|path| path.is_absolute() && path.is_file())
        })
        .as_deref()
}

/// Read and write concurrently so neither pipe can deadlock. A hung or failed optional
/// engine is killed and reaped; malformed or excessive output falls back to bundled OCR.
fn run(
    program: &Path,
    image: &GrayImage,
    timeout: Duration,
    page_segmentation_mode: u8,
) -> Option<String> {
    let mut command = Command::new(program);
    let page_segmentation_mode = page_segmentation_mode.to_string();
    command
        .args([
            "stdin",
            "stdout",
            "-l",
            "eng",
            "--psm",
            &page_segmentation_mode,
            "--dpi",
            "300",
            "tsv",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().ok()?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let oversized = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| -> std::io::Result<()> {
            let mut stdin = stdin.ok_or_else(|| std::io::Error::other("missing OCR stdin"))?;
            write!(stdin, "P5\n{} {}\n255\n", image.width(), image.height())?;
            stdin.write_all(image.as_raw())
        });
        let reader = scope.spawn(|| -> std::io::Result<String> {
            let stdout = stdout.ok_or_else(|| std::io::Error::other("missing OCR stdout"))?;
            let mut bytes = Vec::new();
            stdout.take(MAX_OUTPUT_BYTES + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > MAX_OUTPUT_BYTES {
                oversized.store(true, Ordering::Relaxed);
                return Err(std::io::Error::other("excessive OCR output"));
            }
            String::from_utf8(bytes).map_err(std::io::Error::other)
        });
        let deadline = Instant::now() + timeout;
        let success = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) if Instant::now() < deadline && !oversized.load(Ordering::Relaxed) => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
            }
        };
        let written = writer.join().ok().and_then(std::result::Result::ok);
        let output = reader.join().ok().and_then(std::result::Result::ok);
        if success && written.is_some() {
            output
        } else {
            None
        }
    })
}

fn parse_tsv(tsv: &str, atlas: &Atlas, sx: f32, sy: f32) -> Vec<Word> {
    if !tsv.lines().next().is_some_and(|line| line.trim_end() == "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext") {
        return Vec::new();
    }
    let mut words = Vec::new();
    let mut confidences = vec![(0.0_f32, 0_usize); atlas.regions.len()];
    for line in tsv.lines().skip(1).take(20_000) {
        let fields = line.splitn(12, '\t').collect::<Vec<_>>();
        if fields.len() != 12 || fields[0] != "5" {
            continue;
        }
        let values = fields[6..10]
            .iter()
            .map(|field| field.parse::<u32>())
            .collect::<Result<Vec<_>, _>>();
        let (Ok(values), Ok(confidence)) = (values, fields[10].parse::<f32>()) else {
            continue;
        };
        let (left, top, width, height) = (values[0], values[1], values[2], values[3]);
        let (Some(right), Some(bottom)) = (left.checked_add(width), top.checked_add(height)) else {
            continue;
        };
        let text = fields[11].trim();
        if width == 0
            || height == 0
            || right > atlas.image.width()
            || bottom > atlas.image.height()
            || !confidence.is_finite()
            || !(0.0..=100.0).contains(&confidence)
            || text.is_empty()
            || text.chars().count() > 512
            || text.chars().any(char::is_control)
        {
            continue;
        }
        let Some((index, region)) = atlas.regions.iter().enumerate().find(|(_, region)| {
            // Ignore boxes spanning multiple printed rows or invented text in the padding.
            top >= region.top
                && bottom <= region.bottom
                && left >= atlas.pad
                && right <= atlas.pad + region.source[2] - region.source[0]
        }) else {
            continue;
        };
        let x = |value: u32| (value - atlas.pad + region.source[0]) as f32 * sx;
        let y = |value: u32| (value - region.top + region.source[1]) as f32 * sy;
        confidences[index].0 += confidence;
        confidences[index].1 += 1;
        words.push((
            index,
            Word {
                text: text.into(),
                rect: [x(left), y(top), x(right), y(bottom)],
                baseline: region.source[3] as f32 * sy,
                confidence: Some(confidence),
            },
        ));
    }
    words
        .into_iter()
        .filter_map(|(index, word)| {
            let (confidence, count) = confidences[index];
            (count > 0 && confidence / count as f32 >= 45.0).then_some(word)
        })
        .collect()
}

fn builtin_only() -> bool {
    std::env::var("SCRUPULOUS_STUDIO_OCR_ENGINE")
        .or_else(|_| std::env::var("SCRIPTCRAFT_OCR_ENGINE"))
        .is_ok_and(|engine| engine == "builtin")
}

pub(super) fn recognize_rows(
    image: &GrayImage,
    points: (f32, f32),
    rows: &[[u32; 4]],
) -> Option<Vec<Word>> {
    static FAILED: AtomicBool = AtomicBool::new(false);
    if builtin_only() || FAILED.load(Ordering::Relaxed) {
        return None;
    }
    let program = executable()?;
    let atlas = atlas(image, rows)?;
    let Some(tsv) = run(program, &atlas.image, TIMEOUT, 6) else {
        // Missing language data or a broken installation should cost at most one failed
        // attempt per app session, not one timeout for every page of a long screenplay.
        FAILED.store(true, Ordering::Relaxed);
        return None;
    };
    let words = parse_tsv(
        &tsv,
        &atlas,
        points.0 / image.width() as f32,
        points.1 / image.height() as f32,
    );
    (!words.is_empty()).then_some(words)
}

/// Recognize the complete page so Tesseract can use screenplay layout and neighboring text.
/// Map its TSV words back onto detected rows so selection compares complete readings.
pub(super) fn recognize_page(
    image: &GrayImage,
    points: (f32, f32),
    rows: &[[u32; 4]],
) -> Option<Vec<Word>> {
    static FAILED: AtomicBool = AtomicBool::new(false);
    if builtin_only() || FAILED.load(Ordering::Relaxed) {
        return None;
    }
    let program = executable()?;
    let Some(tsv) = run(program, image, TIMEOUT, 6) else {
        FAILED.store(true, Ordering::Relaxed);
        return None;
    };
    let words = parse_sparse_page_tsv(&tsv, image, points, rows);
    (!words.is_empty()).then_some(words)
}

fn parse_sparse_page_tsv(
    tsv: &str,
    image: &GrayImage,
    points: (f32, f32),
    rows: &[[u32; 4]],
) -> Vec<Word> {
    const HEADER: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext";
    if image.width() == 0
        || image.height() == 0
        || !tsv
            .lines()
            .next()
            .is_some_and(|line| line.trim_end() == HEADER)
    {
        return Vec::new();
    }
    let sx = points.0 / image.width() as f32;
    let sy = points.1 / image.height() as f32;
    let mut words_by_row = vec![Vec::new(); rows.len()];
    let mut confidence_by_row = vec![(0.0_f32, 0_usize); rows.len()];
    for line in tsv.lines().skip(1).take(20_000) {
        let fields = line.splitn(12, '\t').collect::<Vec<_>>();
        if fields.len() != 12 || fields[0] != "5" {
            continue;
        }
        let values = fields[6..10]
            .iter()
            .map(|field| field.parse::<u32>())
            .collect::<Result<Vec<_>, _>>();
        let (Ok(values), Ok(confidence)) = (values, fields[10].parse::<f32>()) else {
            continue;
        };
        let (left, top, width, height) = (values[0], values[1], values[2], values[3]);
        let (Some(right), Some(bottom)) = (left.checked_add(width), top.checked_add(height)) else {
            continue;
        };
        let text = fields[11].trim();
        if width == 0
            || height == 0
            || right > image.width()
            || bottom > image.height()
            || !confidence.is_finite()
            || !(0.0..=100.0).contains(&confidence)
            || text.is_empty()
            || text.chars().count() > 512
            || text.chars().any(char::is_control)
        {
            continue;
        }
        let center_x = (left + right) as f32 * 0.5;
        let center_y = (top + bottom) as f32 * 0.5;
        let Some((row_index, row)) = rows.iter().enumerate().find(|(_, row)| {
            center_x >= row[0].saturating_sub(3) as f32
                && center_x <= row[2].saturating_add(3) as f32
                && center_y >= row[1].saturating_sub(3) as f32
                && center_y <= row[3].saturating_add(3) as f32
        }) else {
            continue;
        };
        confidence_by_row[row_index].0 += confidence;
        confidence_by_row[row_index].1 += 1;
        words_by_row[row_index].push(Word {
            text: text.into(),
            rect: [
                left as f32 * sx,
                top as f32 * sy,
                right as f32 * sx,
                bottom as f32 * sy,
            ],
            baseline: row[3] as f32 * sy,
            confidence: Some(confidence),
        });
    }
    words_by_row
        .into_iter()
        .zip(confidence_by_row)
        .filter_map(|(words, (confidence, count))| {
            (count > 0 && confidence / count as f32 >= 35.0).then_some(words)
        })
        .flatten()
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const HEADER: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n";

    #[test]
    fn tsv_preserves_original_rows_columns_and_punctuation() {
        let image = GrayImage::from_pixel(800, 600, Luma([255]));
        let atlas = atlas(&image, &[[100, 200, 300, 230], [500, 200, 700, 230]]).unwrap();
        let tsv = format!(
            "{HEADER}5\t1\t1\t1\t1\t1\t12\t12\t80\t25\t93.5\tDon't!\n5\t1\t1\t1\t2\t1\t12\t66\t90\t25\t91\tRIVER\n"
        );
        let words = parse_tsv(&tsv, &atlas, 0.5, 0.25);
        assert_eq!(words.len(), 2);
        assert_eq!(words[0].text, "Don't!");
        assert_eq!(words[0].rect, [50.0, 50.0, 90.0, 56.25]);
        assert_eq!(words[1].rect[0], 250.0);
        assert_eq!(words[0].baseline, words[1].baseline);
        assert_eq!(words[0].baseline, 57.5);
    }

    #[test]
    fn tsv_rejects_invalid_boxes_low_confidence_and_padding_hallucinations() {
        let image = GrayImage::from_pixel(800, 600, Luma([255]));
        let atlas = atlas(&image, &[[100, 200, 300, 230]]).unwrap();
        for (left, top, width, height, confidence, text) in [
            ("12", "12", "80", "25", "NaN", "bad"),
            ("12", "12", "80", "25", "-1", "bad"),
            ("12", "12", "80", "25", "101", "bad"),
            ("12", "12", "80", "25", "12", "unreadable"),
            ("12", "0", "80", "10", "99", "padding"),
            ("0", "12", "80", "25", "99", "outside"),
            ("12", "12", "0", "25", "99", "empty"),
            ("12", "12", "4294967295", "25", "99", "overflow"),
            ("12", "12", "80", "50", "99", "crosses rows"),
            ("-1", "12", "80", "25", "99", "negative"),
        ] {
            let tsv = format!(
                "{HEADER}5\t1\t1\t1\t1\t1\t{left}\t{top}\t{width}\t{height}\t{confidence}\t{text}\n"
            );
            assert!(parse_tsv(&tsv, &atlas, 1.0, 1.0).is_empty(), "{tsv}");
        }
        assert!(parse_tsv("not tsv", &atlas, 1.0, 1.0).is_empty());
    }

    #[test]
    fn atlas_rejects_invalid_and_excessive_regions() {
        let image = GrayImage::from_pixel(800, 600, Luma([255]));
        assert!(atlas(&image, &[]).is_none());
        assert!(atlas(&image, &[[300, 0, 100, 30]]).is_none());
        assert!(atlas(&image, &[[100, 0, 900, 30]]).is_none());
        assert!(atlas(&image, &vec![[0, 0, 800, 100]; 257]).is_none());
        assert!(atlas(&image, &vec![[0, 0, 800, 100]; 256]).is_none());
    }

    #[test]
    fn missing_optional_executable_falls_back_without_error() {
        let image = GrayImage::new(1, 1);
        assert!(
            run(
                Path::new("/nonexistent/scriptcraft-ocr-test"),
                &image,
                TIMEOUT,
                6
            )
            .is_none()
        );
    }

    #[cfg(unix)]
    #[test]
    fn stalled_optional_process_is_killed_and_reaped() {
        // `sleep` rejects Tesseract's arguments immediately; a small test script uses exec
        // so it leaves no child holding the I/O pipes open when the deadline expires.
        use std::os::unix::fs::OpenOptionsExt;
        let path = std::env::temp_dir().join(format!(
            "scrupulous-studio-ocr-timeout-{}.sh",
            std::process::id()
        ));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o700)
            .open(&path)
            .unwrap();
        file.write_all(b"#!/bin/sh\nexec /bin/sleep 10\n").unwrap();
        drop(file);
        let start = Instant::now();
        let result = run(&path, &GrayImage::new(1, 1), Duration::from_millis(30), 6);
        std::fs::remove_file(path).unwrap();
        assert!(result.is_none());
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
