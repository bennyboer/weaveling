use std::io::Cursor;

use image::codecs::gif::{GifDecoder, GifEncoder};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::{AnimationDecoder, Delay, Frame, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

use super::*;

fn like_a_photo(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        let (x, y) = (f64::from(x), f64::from(y));
        let wave = ((x / 37.0).sin() * (y / 53.0).cos() * 60.0) as i32;
        Rgb([
            (90 + (x * 120.0 / f64::from(width)) as i32 + wave).clamp(0, 255) as u8,
            (60 + (y * 150.0 / f64::from(height)) as i32 - wave / 2).clamp(0, 255) as u8,
            (140 + wave).clamp(0, 255) as u8,
        ])
    })
}

fn to_bytes(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, format)
        .expect("an image of the tests is written");

    bytes.into_inner()
}

fn jpeg(image: &RgbImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    image
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 90))
        .expect("a JPEG is written");

    bytes
}

/// Returns the JPEG with a tag saying it was taken turned by a quarter, as a phone's camera does.
/// Such an image has to be shown turned back.
fn turned_by_its_camera(jpeg: &[u8]) -> Vec<u8> {
    let exif = [
        b"Exif\0\0".as_slice(),
        b"MM\0*\0\0\0\x08",
        &[0, 1],
        &[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0],
        &[0, 0, 0, 0],
    ]
    .concat();
    let length = u16::try_from(exif.len() + 2).expect("a short segment");

    [
        &jpeg[..2],
        &[0xFF, 0xE1],
        &length.to_be_bytes(),
        &exif,
        &jpeg[2..],
    ]
    .concat()
}

fn a_segment(marker: u8, data: &[u8]) -> Vec<u8> {
    let length = u16::try_from(data.len() + 2).expect("a short segment");

    [&[0xFF, marker], length.to_be_bytes().as_slice(), data].concat()
}

/// Returns the JPEG as a phone writes it: its camera tells it is to be turned by a quarter,
/// where it was taken, in EXIF, and the same again in XMP.
fn taken_turned_somewhere(jpeg: &[u8]) -> Vec<u8> {
    let exif = [
        b"Exif\0\0".as_slice(),
        b"MM\0*\0\0\0\x08",
        &[0, 2],
        &[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0],
        &[0x88, 0x25, 0, 4, 0, 0, 0, 1, 0, 0, 0, 38],
        &[0, 0, 0, 0],
        &[0, 2],
        &[0, 1, 0, 2, 0, 0, 0, 2, b'N', 0, 0, 0],
        &[0, 2, 0, 5, 0, 0, 0, 3, 0, 0, 0, 68],
        &[0, 0, 0, 0],
        &[0, 0, 0, 52, 0, 0, 0, 1],
        &[0, 0, 0, 31, 0, 0, 0, 1],
        &[0, 0, 0, 12, 0, 0, 0, 1],
    ]
    .concat();
    let xmp = [
        b"http://ns.adobe.com/xap/1.0/\0".as_slice(),
        b"<x:xmpmeta xmlns:x='adobe:ns:meta/'><exif:GPSLatitude>52,31.2N</exif:GPSLatitude></x:xmpmeta>",
    ]
    .concat();

    [
        &jpeg[..2],
        &a_segment(0xE1, &exif),
        &a_segment(0xE1, &xmp),
        &jpeg[2..],
    ]
    .concat()
}

/// Returns the markers of a JPEG's segments before its pixels.
fn segments_of(jpeg: &[u8]) -> Vec<u8> {
    let mut markers = Vec::new();
    let mut at = 2;
    while jpeg[at] == 0xFF && jpeg[at + 1] != 0xDA {
        markers.push(jpeg[at + 1]);
        at += 2 + usize::from(u16::from_be_bytes([jpeg[at + 2], jpeg[at + 3]]));
    }

    markers
}

fn crc(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }

    !crc
}

fn chunk(kind: &[u8], data: &[u8]) -> Vec<u8> {
    let length = u32::try_from(data.len()).expect("a short chunk");
    let checked = [kind, data].concat();

    [
        &length.to_be_bytes(),
        checked.as_slice(),
        &crc(&checked).to_be_bytes(),
    ]
    .concat()
}

/// Returns a PNG whose header claims the given size.
/// Only a token amount of data follows the header.
fn a_png_claiming(width: u32, height: u32) -> Vec<u8> {
    let header = [
        &width.to_be_bytes()[..],
        &height.to_be_bytes(),
        &[8, 2, 0, 0, 0],
    ]
    .concat();

    [
        b"\x89PNG\r\n\x1a\n".to_vec(),
        chunk(b"IHDR", &header),
        chunk(b"IDAT", &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]),
        chunk(b"IEND", &[]),
    ]
    .concat()
}

fn read_back(variant: &[u8]) -> DynamicImage {
    image::load_from_memory_with_format(variant, ImageFormat::WebP)
        .expect("each variant is a WebP that reads back")
}

fn fidelity(made: &RgbImage, of: &RgbImage) -> f64 {
    let squared: f64 = made
        .pixels()
        .zip(of.pixels())
        .flat_map(|(a, b)| (0..3).map(move |c| (f64::from(a[c]) - f64::from(b[c])).powi(2)))
        .sum();
    let mean = squared / (f64::from(made.width() * made.height()) * 3.0);

    10.0 * (255.0 * 255.0 / mean).log10()
}

#[test]
fn a_photo_is_made_into_each_width_narrower_than_it_and_its_own_as_webp_close_to_it() {
    // given: a photo of two thousand pixels by fifteen hundred
    let photo = like_a_photo(2_000, 1_500);
    let uploaded = jpeg(&photo);

    // when: it is prepared
    let prepared = WebpImages.prepared(&uploaded).expect("a photo is taken");

    // then: it is told a JPEG as wide and high as it is, as large as its original is kept
    assert_eq!(prepared.image.format, Format::Jpeg);
    assert_eq!(
        (prepared.image.width, prepared.image.height),
        (2_000, 1_500)
    );
    assert_eq!(prepared.image.original_size, prepared.original.len() as u64);
    // and: made into each width narrower than it and its own, narrowest first
    assert_eq!(prepared.image.variants, [96, 192, 384, 768, 1_536, 2_000]);
    assert_eq!(
        prepared
            .variants
            .iter()
            .map(|(width, _)| *width)
            .collect::<Vec<_>>(),
        prepared.image.variants
    );
    // and: each a WebP of that width, as high as the photo is for it, close to the photo
    for (width, variant) in &prepared.variants {
        let back = read_back(variant);
        let height = (1_500 * width + 1_000) / 2_000;
        assert_eq!((back.width(), back.height()), (*width, height));
        let expected = DynamicImage::ImageRgb8(photo.clone())
            .resize_exact(*width, height, FilterType::Lanczos3)
            .to_rgb8();
        let close = fidelity(&back.to_rgb8(), &expected);
        assert!(
            close > 30.0,
            "the {width} wide variant is {close:.1} dB from the photo; an encoder writing noise is caught here"
        );
    }
    // and: what is kept is the original and every variant
    assert_eq!(
        prepared.total_size(),
        prepared.original.len() as u64
            + prepared
                .variants
                .iter()
                .map(|(_, bytes)| bytes.len() as u64)
                .sum::<u64>()
    );
}

#[test]
fn a_photo_its_camera_took_turned_is_set_upright() {
    // given: a photo taken lying on its side, four hundred by two hundred, its camera telling it is to be turned
    let uploaded = turned_by_its_camera(&jpeg(&like_a_photo(400, 200)));

    // when: it is prepared
    let prepared = WebpImages
        .prepared(&uploaded)
        .expect("a turned photo is taken");

    // then: it stands upright, two hundred by four hundred, and so do its variants
    assert_eq!((prepared.image.width, prepared.image.height), (200, 400));
    let (width, variant) = prepared.variants.last().expect("its own width is made");
    assert_eq!(*width, 200);
    assert_eq!(
        (read_back(variant).width(), read_back(variant).height()),
        (200, 400)
    );
}

#[test]
fn the_original_is_kept_upright_without_what_its_camera_wrote() {
    // given: a photo taken lying on its side, four hundred by two hundred,
    // its camera telling in EXIF and XMP that it is to be turned and where it was taken
    let photo = like_a_photo(400, 200);
    let uploaded = taken_turned_somewhere(&jpeg(&photo));

    // when: it is prepared
    let prepared = WebpImages
        .prepared(&uploaded)
        .expect("a photo with its camera's notes is taken");

    // then: the original is a JPEG with no EXIF and no XMP left in it
    assert_eq!(
        image::guess_format(&prepared.original).ok(),
        Some(ImageFormat::Jpeg)
    );
    assert!(
        !segments_of(&prepared.original).contains(&0xE1),
        "EXIF and XMP are both written in an APP1 segment, and either can tell where the photo was taken"
    );
    assert!(segments_of(&uploaded).contains(&0xE1));
    // and: it stands upright, two hundred by four hundred, close to the photo turned
    let back = image::load_from_memory_with_format(&prepared.original, ImageFormat::Jpeg)
        .expect("the original reads back");
    assert_eq!((back.width(), back.height()), (200, 400));
    let upright = DynamicImage::ImageRgb8(photo).rotate90().to_rgb8();
    let close = fidelity(&back.to_rgb8(), &upright);
    assert!(
        close > 30.0,
        "the original is {close:.1} dB from the photo turned; its pixels are to be kept"
    );
    // and: it is told as large as it is kept
    assert_eq!(prepared.image.original_size, prepared.original.len() as u64);
}

#[test]
fn transparency_is_kept_where_there_is_any() {
    // given: a PNG, its left half see-through and its right half not
    let cut_out = RgbaImage::from_fn(300, 200, |x, _| {
        if x < 150 {
            Rgba([255, 0, 0, 0])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let uploaded = to_bytes(&DynamicImage::ImageRgba8(cut_out), ImageFormat::Png);

    // when: it is prepared
    let prepared = WebpImages.prepared(&uploaded).expect("a PNG is taken");

    // then: its variant is see-through on the left and not on the right
    let back = read_back(&prepared.variants.last().expect("its own width is made").1).to_rgba8();
    assert_eq!(back.get_pixel(20, 100)[3], 0);
    assert_eq!(back.get_pixel(280, 100)[3], 255);
    assert_eq!(prepared.image.format, Format::Png);
}

#[test]
fn a_gif_and_a_webp_are_taken_too() {
    // given: the same picture as a GIF and as a WebP
    let picture = DynamicImage::ImageRgb8(like_a_photo(500, 300));
    let gif = to_bytes(&picture.to_rgba8().into(), ImageFormat::Gif);
    let mut webp = Vec::new();
    picture
        .to_rgba8()
        .write_with_encoder(WebPEncoder::new_lossless(&mut webp))
        .expect("a WebP is written");

    // expect: each is prepared, told by its own format
    for (uploaded, format) in [(gif, Format::Gif), (webp, Format::Webp)] {
        let prepared = WebpImages.prepared(&uploaded).expect("it is taken");
        assert_eq!(prepared.image.format, format);
        assert_eq!(prepared.image.variants, [96, 192, 384, 500]);
    }
}

fn frames_of_a_gif(gif: &[u8]) -> Vec<RgbaImage> {
    GifDecoder::new(Cursor::new(gif))
        .expect("a GIF is read")
        .into_frames()
        .map(|frame| frame.expect("each frame is read").into_buffer())
        .collect()
}

#[test]
fn an_animated_gif_keeps_every_frame_in_its_original_and_in_each_variant() {
    // given: a GIF of three frames, red, green and blue, each shown a tenth of a second
    let mut gif = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut gif);
        encoder
            .encode_frames(
                [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]].map(|colour| {
                    Frame::from_parts(
                        RgbaImage::from_pixel(500, 300, Rgba(colour)),
                        0,
                        0,
                        Delay::from_numer_denom_ms(100, 1),
                    )
                }),
            )
            .expect("an animated GIF is written");
    }

    // when: it is prepared
    let prepared = WebpImages.prepared(&gif).expect("an animated GIF is taken");

    // then: it is known as an animated GIF, made into the usual widths
    assert_eq!(prepared.image.format, Format::Gif);
    assert!(prepared.image.animated);
    assert_eq!(prepared.image.variants, [96, 192, 384, 500]);
    // and: the original still holds the three frames
    let original = frames_of_a_gif(&prepared.original);
    assert_eq!(original.len(), 3);
    assert_eq!(original[1].get_pixel(250, 150).0, [0, 255, 0, 255]);
    // and: each variant is a GIF of three frames at its own width
    for (width, variant) in &prepared.variants {
        let frames = frames_of_a_gif(variant);
        assert_eq!(frames.len(), 3, "the {width} wide variant");
        assert!(frames.iter().all(|frame| frame.width() == *width));
        assert_eq!(frames[2].get_pixel(width / 2, 10).0, [0, 0, 255, 255]);
    }
}

#[test]
fn a_gif_of_a_single_frame_is_no_animation_and_gets_webp_variants() {
    // given: a GIF of one frame
    let gif = to_bytes(
        &DynamicImage::ImageRgba8(RgbaImage::from_pixel(500, 300, Rgba([9, 99, 199, 255]))),
        ImageFormat::Gif,
    );

    // when: it is prepared
    let prepared = WebpImages.prepared(&gif).expect("a GIF is taken");

    // then: it is no animation, and its variants read back as WebP
    assert!(!prepared.image.animated);
    read_back(&prepared.variants[0].1);
}

/// Returns a GIF whose screen is `side` pixels square, holding `frames` frames of a single pixel.
/// Each frame takes the whole screen once it is read.
fn frames_of_a_single_pixel_on_a_screen(side: u16, frames: usize) -> Vec<u8> {
    let screen = [
        b"GIF89a".as_slice(),
        &side.to_le_bytes(),
        &side.to_le_bytes(),
        &[0x80, 0, 0],
        &[0, 0, 0, 255, 255, 255],
    ]
    .concat();
    let frame = [0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 0x01, 0];

    [screen, frame.repeat(frames), vec![0x3B]].concat()
}

#[test]
fn an_animated_gif_of_more_pixels_than_taken_counting_every_frame_is_refused_as_too_large() {
    // given: frames of four thousand pixels square, of which three fit and four do not
    let fitting = frames_of_a_single_pixel_on_a_screen(4_000, 3);
    let too_many = frames_of_a_single_pixel_on_a_screen(4_000, 4);

    // expect: three frames are read, four are too large
    let frames = crate::animated::frames_of(&fitting).expect("three frames fit");
    assert_eq!(frames.map(|frames| frames.len()), Some(3));
    assert_eq!(WebpImages.prepared(&too_many), Err(ImageRefused::TooLarge));
}

#[test]
fn what_is_no_image_the_instance_takes_is_refused_as_such() {
    // expect: nothing, text, an SVG and a BMP are no image it takes
    for uploaded in [
        Vec::new(),
        b"a letter, not a picture".to_vec(),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>".to_vec(),
        b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0".to_vec(),
    ] {
        assert_eq!(
            WebpImages.prepared(&uploaded),
            Err(ImageRefused::NotAnImage),
            "{:?}",
            String::from_utf8_lossy(&uploaded)
        );
    }
}

#[test]
fn an_image_cut_short_is_refused_as_unreadable() {
    // given: a PNG cut off half way
    let whole = to_bytes(
        &DynamicImage::ImageRgb8(like_a_photo(300, 300)),
        ImageFormat::Png,
    );

    // expect: it cannot be read
    assert_eq!(
        WebpImages.prepared(&whole[..whole.len() / 2]),
        Err(ImageRefused::Unreadable)
    );
}

#[test]
fn an_image_larger_than_the_instance_takes_is_refused_before_it_is_read() {
    // expect: one wider than sixteen thousand pixels is refused, though it holds nothing
    assert_eq!(
        WebpImages.prepared(&a_png_claiming(20_000, 10)),
        Err(ImageRefused::TooLarge)
    );
    // and: so is one of more than fifty million pixels, each side within bounds
    assert_eq!(
        WebpImages.prepared(&a_png_claiming(8_000, 8_000)),
        Err(ImageRefused::TooLarge),
        "so that a small file claiming to be a huge picture takes no memory"
    );
}
