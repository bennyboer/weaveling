use std::io::Cursor;

mod animated;

use assets_core::{Format, ImageInfo, ImageRefused, Images, Prepared};
use gamut_core::{Dimensions, EncodeImage, ImageRef, Rgb8, Rgba8};
use gamut_webp::WebpEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};

const QUALITY: u8 = 75;
const ORIGINAL_QUALITY: u8 = 95;
const LONGEST_SIDE: u32 = 16_384;
/// The most pixels an image may hold, counting those of every frame of an animated GIF.
const MOST_PIXELS: u64 = 50_000_000;
const MOST_MEMORY: u64 = 1024 * 1024 * 1024;

/// Reads JPEG, PNG, GIF and WebP images with `image`.
/// An image is turned upright as its camera recorded it.
/// The variants are made as WebP with `gamut-webp`, keeping any transparency.
///
/// A GIF of more than one frame is animated, and `gamut-webp` writes no animations.
/// So its original and its variants are written as GIFs, frame by frame, and loop without end.
///
/// The original is written anew from the upright pixels, in the format it was uploaded in.
/// So whatever a camera wrote next to the pixels, EXIF and XMP, including where the photo was taken, is left out.
/// A JPEG is written at a high quality, the other formats without loss.
/// The original is never handed out.
#[derive(Debug, Default, Clone, Copy)]
pub struct WebpImages;

impl Images for WebpImages {
    fn prepared(&self, uploaded: &[u8]) -> Result<Prepared, ImageRefused> {
        let format = format_of(uploaded)?;
        if format == Format::Gif
            && let Some(frames) = crate::animated::frames_of(uploaded)?
        {
            return crate::animated::prepared(frames);
        }
        let upright = read_upright(uploaded, format)?;
        let original = written_anew(&upright, format)?;
        let (width, height) = (upright.width(), upright.height());
        let widths = assets_core::widths_for(width);

        let mut variants = Vec::with_capacity(widths.len());
        let mut narrowed = upright;
        for each in widths.iter().rev().copied() {
            if each < narrowed.width() {
                narrowed = narrowed.resize_exact(
                    each,
                    height_at(each, width, height),
                    FilterType::Lanczos3,
                );
            }
            variants.push((each, encoded(&narrowed)?));
        }
        variants.reverse();

        Ok(Prepared {
            image: ImageInfo {
                format,
                width,
                height,
                original_size: original.len() as u64,
                variants: widths,
                animated: false,
            },
            original,
            variants,
        })
    }
}

fn format_of(uploaded: &[u8]) -> Result<Format, ImageRefused> {
    match image::guess_format(uploaded) {
        Ok(ImageFormat::Jpeg) => Ok(Format::Jpeg),
        Ok(ImageFormat::Png) => Ok(Format::Png),
        Ok(ImageFormat::Gif) => Ok(Format::Gif),
        Ok(ImageFormat::WebP) => Ok(Format::Webp),
        _ => Err(ImageRefused::NotAnImage),
    }
}

fn read_upright(uploaded: &[u8], format: Format) -> Result<DynamicImage, ImageRefused> {
    let mut reader = ImageReader::with_format(Cursor::new(uploaded), image_format(format));
    reader.limits(crate::limits());

    let mut decoder = reader.into_decoder().map_err(refused)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > MOST_PIXELS {
        return Err(ImageRefused::TooLarge);
    }
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder).map_err(refused)?;
    image.apply_orientation(orientation);

    Ok(image)
}

fn written_anew(upright: &DynamicImage, format: Format) -> Result<Vec<u8>, ImageRefused> {
    let mut written = Cursor::new(Vec::new());
    let writing = match format {
        Format::Jpeg => upright.write_with_encoder(JpegEncoder::new_with_quality(
            &mut written,
            ORIGINAL_QUALITY,
        )),
        Format::Png | Format::Gif | Format::Webp => {
            upright.write_to(&mut written, image_format(format))
        }
    };
    writing.map_err(|_| ImageRefused::Unreadable)?;

    Ok(written.into_inner())
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(LONGEST_SIDE);
    limits.max_image_height = Some(LONGEST_SIDE);
    limits.max_alloc = Some(MOST_MEMORY);

    limits
}

fn image_format(format: Format) -> ImageFormat {
    match format {
        Format::Jpeg => ImageFormat::Jpeg,
        Format::Png => ImageFormat::Png,
        Format::Gif => ImageFormat::Gif,
        Format::Webp => ImageFormat::WebP,
    }
}

fn refused(failure: ImageError) -> ImageRefused {
    match failure {
        ImageError::Limits(_) => ImageRefused::TooLarge,
        _ => ImageRefused::Unreadable,
    }
}

fn height_at(width: u32, of_width: u32, of_height: u32) -> u32 {
    let scaled =
        (u64::from(of_height) * u64::from(width) + u64::from(of_width) / 2) / u64::from(of_width);

    u32::try_from(scaled.max(1)).unwrap_or(u32::MAX)
}

fn encoded(image: &DynamicImage) -> Result<Vec<u8>, ImageRefused> {
    let dimensions =
        Dimensions::new(image.width(), image.height()).map_err(|_| ImageRefused::Unreadable)?;
    let encoder = WebpEncoder::lossy(QUALITY);
    let mut written = Vec::new();
    let encoding = if image.color().has_alpha() {
        let pixels = image.to_rgba8();
        ImageRef::<Rgba8>::new(pixels.as_raw(), dimensions)
            .and_then(|pixels| encoder.encode_image(pixels, &mut written))
    } else {
        let pixels = image.to_rgb8();
        ImageRef::<Rgb8>::new(pixels.as_raw(), dimensions)
            .and_then(|pixels| encoder.encode_image(pixels, &mut written))
    };
    encoding.map_err(|_| ImageRefused::Unreadable)?;

    Ok(written)
}

#[cfg(test)]
mod tests;
