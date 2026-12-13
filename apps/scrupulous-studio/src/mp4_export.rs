//! Export screenplay page images using the Playback H.264 encoder and MP4 muxer.

use std::{
    fs::File,
    io::{Seek, SeekFrom, Write},
    path::Path,
};

use image::{ImageReader, RgbaImage};
use scrupulous_studio_h264enc::{
    Encoder, EncoderConfig, Packet, PacketFormat, Preset, RateControl, YuvFrame,
};
use scrupulous_studio_mp4::{H264Track, Mp4File, VideoCodec, write_h264_mp4};

const MAX_PAGE_COUNT: usize = 100_000;
const MAX_PAGE_PIXELS: u64 = 32_000_000;
const MAX_PAGE_DIMENSION: u32 = 16_384;

pub fn write_mp4_with_progress(
    pages: &[Vec<u8>],
    seconds_per_page: u32,
    output: &Path,
    mut progress: impl FnMut(usize, usize),
) -> Result<(), String> {
    if !(1..=120).contains(&seconds_per_page) {
        return Err("Choose a page duration between 1 and 120 seconds.".into());
    }
    if pages.is_empty() {
        return Err("There are no screenplay pages to export as video.".into());
    }
    if pages.len() > MAX_PAGE_COUNT {
        return Err(format!(
            "The video contains too many pages to export (maximum {MAX_PAGE_COUNT})."
        ));
    }

    let first_page = pages
        .first()
        .ok_or_else(|| "There are no screenplay pages to export as video.".to_owned())?;
    let (source_width, source_height) = page_dimensions(first_page, 1)?;
    validate_dimensions(source_width, source_height)?;
    let width = source_width
        .checked_add(source_width % 2)
        .ok_or_else(|| "The screenplay page is too wide to encode.".to_owned())?;
    let height = source_height
        .checked_add(source_height % 2)
        .ok_or_else(|| "The screenplay page is too tall to encode.".to_owned())?;
    let duration = u64::try_from(pages.len())
        .ok()
        .and_then(|count| count.checked_mul(u64::from(seconds_per_page)))
        .and_then(|seconds| u32::try_from(seconds).ok())
        .ok_or_else(|| {
            "The total video duration is too long to store in an MP4 file.".to_owned()
        })?;
    let page_count = u32::try_from(pages.len())
        .map_err(|_| "The video contains too many pages to export.".to_owned())?;

    let mut config = EncoderConfig::new(width, height, 1, seconds_per_page);
    config.format = PacketFormat::LengthPrefixed;
    config.preset = Preset::Speed;
    config.rate = RateControl::Crf(19.0);
    config.bframes = 0;
    config.keyint = page_count.min(250).max(1);
    config.scenecut = false;
    let mut encoder = Encoder::new(config)
        .map_err(|error| format!("Could not initialize the built-in H.264 encoder: {error}"))?;
    let avcc = encoder.avcc();

    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut media_temporary = tempfile::Builder::new()
        .prefix(".scrupulous-mp4-")
        .tempfile_in(parent)
        .map_err(|error| format!("Could not create a temporary MP4 file: {error}"))?;
    let file = media_temporary.as_file_mut();

    let mut sample_sizes = Vec::with_capacity(pages.len());
    let mut sync_samples = Vec::with_capacity(pages.len());
    progress(0, pages.len());

    for (index, bytes) in pages.iter().enumerate() {
        let page_number = index + 1;
        let (page_width, page_height) = page_dimensions(bytes, page_number)?;
        if (page_width, page_height) != (source_width, source_height) {
            return Err("The rendered screenplay pages have different image sizes and cannot be combined into one MP4 video.".into());
        }
        let image = image::load_from_memory(bytes)
            .map_err(|error| {
                format!("Could not decode screenplay page image {page_number}: {error}")
            })?
            .to_rgba8();
        let (y, u, v) = rgba_to_yuv420(&image, width, height)?;
        let frame = YuvFrame {
            y: &y,
            u: &u,
            v: &v,
            y_stride: width as usize,
            uv_stride: (width / 2) as usize,
        };
        let pts = i64::try_from(index)
            .map_err(|_| "The video contains too many pages to encode.".to_owned())?;
        let packets = encoder
            .encode(&frame, pts)
            .map_err(|error| format!("Could not encode screenplay page {page_number}: {error}"))?;
        write_packets(file, packets, &mut sample_sizes, &mut sync_samples)?;
        progress(page_number, pages.len());
    }
    write_packets(file, encoder.flush(), &mut sample_sizes, &mut sync_samples)?;

    if sample_sizes.len() != pages.len() {
        return Err(format!(
            "The H.264 encoder returned {} frames for {} screenplay pages.",
            sample_sizes.len(),
            pages.len()
        ));
    }
    if sync_samples.first() != Some(&1) {
        return Err(
            "The H.264 encoder did not produce a keyframe for the first screenplay page.".into(),
        );
    }

    file.flush()
        .map_err(|error| format!("Could not finish temporary video data: {error}"))?;
    file.seek(SeekFrom::Start(0))
        .map_err(|error| format!("Could not rewind temporary video data: {error}"))?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".scrupulous-mp4-final-")
        .tempfile_in(parent)
        .map_err(|error| format!("Could not create the final MP4 file: {error}"))?;
    let expected_width =
        u16::try_from(width).map_err(|_| "The video width is too large for MP4.".to_owned())?;
    let expected_height =
        u16::try_from(height).map_err(|_| "The video height is too large for MP4.".to_owned())?;
    write_h264_mp4(
        file,
        temporary.as_file_mut(),
        &H264Track {
            width: expected_width,
            height: expected_height,
            seconds_per_sample: seconds_per_page,
            sample_sizes: &sample_sizes,
            sync_samples: &sync_samples,
            avcc: &avcc,
        },
    )?;

    let parsed = Mp4File::parse(temporary.as_file_mut())
        .map_err(|error| format!("Could not validate the generated MP4 file: {error}"))?;
    let track = parsed
        .video_tracks
        .first()
        .ok_or_else(|| "The generated MP4 file has no video track.".to_owned())?;
    if parsed.video_tracks.len() != 1
        || track.codec != VideoCodec::H264
        || track.width != expected_width
        || track.height != expected_height
        || track.timescale != 1
        || track.duration != u64::from(duration)
        || track.samples.len() != pages.len()
        || track.avcc != avcc
        || track
            .samples
            .iter()
            .any(|sample| sample.duration != seconds_per_page)
        || !track.samples.first().is_some_and(|sample| sample.is_sync)
    {
        return Err("The generated MP4 file does not match the encoded video.".into());
    }

    temporary
        .persist(output)
        .map_err(|error| format!("Could not save the MP4 video: {}", error.error))?;
    progress(pages.len(), pages.len());
    Ok(())
}

fn page_dimensions(bytes: &[u8], page_number: usize) -> Result<(u32, u32), String> {
    ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| format!("Could not read screenplay page image {page_number}: {error}"))?
        .into_dimensions()
        .map_err(|error| format!("Could not read screenplay page image {page_number}: {error}"))
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), String> {
    let pixel_count = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or_else(|| "The screenplay page image dimensions are too large.".to_owned())?;
    if width == 0
        || height == 0
        || width > MAX_PAGE_DIMENSION
        || height > MAX_PAGE_DIMENSION
        || pixel_count > MAX_PAGE_PIXELS
    {
        return Err(format!(
            "The screenplay page image is too large to encode (maximum {MAX_PAGE_DIMENSION} pixels per side and {MAX_PAGE_PIXELS} pixels total)."
        ));
    }
    Ok(())
}

fn rgba_to_yuv420(
    image: &RgbaImage,
    width: u32,
    height: u32,
) -> Result<(Vec<u8>, Vec<u8>, Vec<u8>), String> {
    let source_width = usize::try_from(image.width())
        .map_err(|_| "The screenplay page width is unsupported.".to_owned())?;
    let source_height = usize::try_from(image.height())
        .map_err(|_| "The screenplay page height is unsupported.".to_owned())?;
    let out_width =
        usize::try_from(width).map_err(|_| "The video width is unsupported.".to_owned())?;
    let out_height =
        usize::try_from(height).map_err(|_| "The video height is unsupported.".to_owned())?;
    let luma_len = out_width
        .checked_mul(out_height)
        .ok_or_else(|| "The video image is too large to encode.".to_owned())?;
    let chroma_len = (out_width / 2)
        .checked_mul(out_height / 2)
        .ok_or_else(|| "The video image is too large to encode.".to_owned())?;
    let mut y = zeroed(luma_len)?;
    let mut u = zeroed(chroma_len)?;
    let mut v = zeroed(chroma_len)?;
    let rgba = image.as_raw();
    let expected_rgba = source_width
        .checked_mul(source_height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "The screenplay page image is too large to encode.".to_owned())?;
    if rgba.len() != expected_rgba || source_width == 0 || source_height == 0 {
        return Err("The screenplay page image has an invalid pixel buffer.".into());
    }

    for row in 0..out_height {
        let source_y = row.min(source_height - 1);
        for column in 0..out_width {
            let source_x = column.min(source_width - 1);
            let [red, green, blue] = rgb_over_white(rgba, source_width, source_x, source_y)?;
            y[row * out_width + column] = y709_limited(red, green, blue);
        }
    }
    for row in 0..(out_height / 2) {
        for column in 0..(out_width / 2) {
            let mut red = 0u16;
            let mut green = 0u16;
            let mut blue = 0u16;
            for dy in 0..2 {
                for dx in 0..2 {
                    let source_x = (column * 2 + dx).min(source_width - 1);
                    let source_y = (row * 2 + dy).min(source_height - 1);
                    let pixel = rgb_over_white(rgba, source_width, source_x, source_y)?;
                    red += u16::from(pixel[0]);
                    green += u16::from(pixel[1]);
                    blue += u16::from(pixel[2]);
                }
            }
            let red = (red / 4) as u8;
            let green = (green / 4) as u8;
            let blue = (blue / 4) as u8;
            let offset = row * (out_width / 2) + column;
            u[offset] = cb709_limited(red, green, blue);
            v[offset] = cr709_limited(red, green, blue);
        }
    }
    Ok((y, u, v))
}

fn zeroed(len: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(len)
        .map_err(|error| format!("Could not allocate video frame memory: {error}"))?;
    bytes.resize(len, 0);
    Ok(bytes)
}

fn rgb_over_white(rgba: &[u8], width: usize, x: usize, y: usize) -> Result<[u8; 3], String> {
    let offset = y
        .checked_mul(width)
        .and_then(|row| row.checked_add(x))
        .and_then(|pixel| pixel.checked_mul(4))
        .ok_or_else(|| "The screenplay page pixel offset is invalid.".to_owned())?;
    let pixel = rgba
        .get(offset..offset.saturating_add(4))
        .ok_or_else(|| "The screenplay page pixel buffer is truncated.".to_owned())?;
    let alpha = u32::from(pixel[3]);
    let composite =
        |value: u8| ((u32::from(value) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
    Ok([
        composite(pixel[0]),
        composite(pixel[1]),
        composite(pixel[2]),
    ])
}

fn y709_limited(red: u8, green: u8, blue: u8) -> u8 {
    to_byte(16.0 + 0.183 * f32::from(red) + 0.614 * f32::from(green) + 0.062 * f32::from(blue))
}

fn cb709_limited(red: u8, green: u8, blue: u8) -> u8 {
    to_byte(128.0 - 0.101 * f32::from(red) - 0.339 * f32::from(green) + 0.439 * f32::from(blue))
}

fn cr709_limited(red: u8, green: u8, blue: u8) -> u8 {
    to_byte(128.0 + 0.439 * f32::from(red) - 0.399 * f32::from(green) - 0.040 * f32::from(blue))
}

fn to_byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

fn write_packets(
    file: &mut File,
    packets: Vec<Packet>,
    sample_sizes: &mut Vec<u32>,
    sync_samples: &mut Vec<u32>,
) -> Result<(), String> {
    for packet in packets {
        if packet.data.is_empty() {
            return Err("The H.264 encoder returned an empty video frame.".into());
        }
        let sample_number = u32::try_from(sample_sizes.len() + 1)
            .map_err(|_| "The video contains too many encoded frames.".to_owned())?;
        let sample_size = u32::try_from(packet.data.len())
            .map_err(|_| "An encoded video frame is too large for MP4.".to_owned())?;
        file.write_all(&packet.data)
            .map_err(|error| format!("Could not write encoded video data: {error}"))?;
        sample_sizes.push(sample_size);
        if packet.keyframe {
            sync_samples.push(sample_number);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_screenplay_pages_with_the_expected_video_timing()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = tempfile::tempdir()?;
        let output = directory.path().join("Pages.mp4");
        let mut pages = Vec::new();
        for gray in [64, 192] {
            let page = RgbaImage::from_pixel(33, 33, image::Rgba([gray, gray, gray, 255]));
            let mut png = std::io::Cursor::new(Vec::new());
            page.write_to(&mut png, image::ImageFormat::Png)?;
            pages.push(png.into_inner());
        }

        write_mp4_with_progress(&pages, 3, &output, |_, _| {})?;
        let movie = Mp4File::parse(&mut File::open(output)?)?;
        assert_eq!(movie.video_tracks.len(), 1);
        let track = &movie.video_tracks[0];
        assert_eq!(track.codec, VideoCodec::H264);
        assert_eq!((track.width, track.height), (34, 34));
        assert_eq!(track.duration, 6);
        assert_eq!(track.samples.len(), 2);
        assert_eq!(track.samples[1].presentation_time, 3);
        assert!(track.samples[0].is_sync);
        Ok(())
    }
}
