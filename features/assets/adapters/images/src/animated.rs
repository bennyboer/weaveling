use std::io::Cursor;

use assets_core::{Format, ImageInfo, ImageRefused, Prepared};
use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::imageops::FilterType;
use image::{AnimationDecoder, Frame, ImageDecoder};

/// How hard the GIF encoder looks for each frame's colours, from 1, the hardest, to 30.
/// A frame of a GIF has at most 256 colours, so a quick look finds them nearly all.
const COLOUR_SEARCH: i32 = 10;

/// Returns the frames of a GIF that is animated, or nothing when it holds a single frame.
/// Each frame is read as the whole screen of the GIF, as it is shown.
/// It is refused as too large once its frames together hold more pixels than an image may.
pub(crate) fn frames_of(uploaded: &[u8]) -> Result<Option<Vec<Frame>>, ImageRefused> {
    let mut decoder = GifDecoder::new(Cursor::new(uploaded)).map_err(crate::refused)?;
    decoder
        .set_limits(crate::limits())
        .map_err(crate::refused)?;
    let (width, height) = decoder.dimensions();
    let pixels_of_each = u64::from(width) * u64::from(height);

    let mut frames = Vec::new();
    let mut pixels = 0;
    for frame in decoder.into_frames() {
        pixels += pixels_of_each;
        if pixels > crate::MOST_PIXELS {
            return Err(ImageRefused::TooLarge);
        }
        frames.push(frame.map_err(crate::refused)?);
    }

    Ok((frames.len() > 1).then_some(frames))
}

/// Prepares an animated GIF from its frames.
/// The original and every variant are GIFs of all frames, each shown as long as it was.
pub(crate) fn prepared(frames: Vec<Frame>) -> Result<Prepared, ImageRefused> {
    let (width, height) = frames[0].buffer().dimensions();
    let original = to_bytes(frames.iter().cloned())?;
    let widths = assets_core::widths_for(width);

    let mut variants = Vec::with_capacity(widths.len());
    let mut narrowed = frames;
    for each in widths.iter().rev().copied() {
        if each < width {
            narrowed = narrowed
                .into_iter()
                .map(|frame| narrowed_to(frame, each, crate::height_at(each, width, height)))
                .collect();
        }
        variants.push((each, to_bytes(narrowed.iter().cloned())?));
    }
    variants.reverse();

    Ok(Prepared {
        image: ImageInfo {
            format: Format::Gif,
            width,
            height,
            original_size: original.len() as u64,
            variants: widths,
            animated: true,
        },
        original,
        variants,
    })
}

fn narrowed_to(frame: Frame, width: u32, height: u32) -> Frame {
    let delay = frame.delay();
    let narrowed = image::imageops::resize(frame.buffer(), width, height, FilterType::Lanczos3);

    Frame::from_parts(narrowed, 0, 0, delay)
}

fn to_bytes(frames: impl IntoIterator<Item = Frame>) -> Result<Vec<u8>, ImageRefused> {
    let mut written = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut written, COLOUR_SEARCH);
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|_| ImageRefused::Unreadable)?;
        encoder
            .encode_frames(frames)
            .map_err(|_| ImageRefused::Unreadable)?;
    }

    Ok(written)
}
