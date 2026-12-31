//! Profile pictures people upload: decoded, cropped square, resized and
//! re-encoded as PNG, so what Burst serves is always an image it made, without
//! the original's metadata (a photo's location, its camera).

use std::io::Cursor;

use image::imageops::FilterType;
use image::{ImageFormat, ImageReader, Limits};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::ApiError;

/// The largest upload, in bytes; the gateway's request limit. The web client
/// resizes a picture before sending it.
pub const MAX_UPLOAD_BYTES: usize = 1024 * 1024;
/// The side of the square Burst stores and serves.
pub const SIDE: u32 = 256;
/// The largest source image, in pixels on a side: a small file can declare a
/// huge image, which decoding would allocate.
const MAX_SOURCE_SIDE: u32 = 8192;

/// The formats a picture may come in.
const ACCEPTED: [ImageFormat; 4] = [
    ImageFormat::Png,
    ImageFormat::Jpeg,
    ImageFormat::Gif,
    ImageFormat::WebP,
];

/// A picture ready to store: the PNG, and the version that names it.
pub struct Picture {
    pub png: Vec<u8>,
    pub version: String,
}

/// `data` as a `SIDE`-pixel square PNG: the centre of the image, cropped to a
/// square, then resized. Anything that is not a PNG, JPEG, GIF or WebP image
/// is refused.
pub fn normalize(data: &[u8]) -> Result<Picture, ApiError> {
    if data.len() > MAX_UPLOAD_BYTES {
        return Err(ApiError::PayloadTooLarge(format!(
            "a picture has at most {MAX_UPLOAD_BYTES} bytes"
        )));
    }
    let not_an_image =
        || ApiError::BadRequest("the picture is not a PNG, JPEG, GIF or WebP image".into());
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|_| not_an_image())?;
    if !reader.format().is_some_and(|f| ACCEPTED.contains(&f)) {
        return Err(not_an_image());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    reader.limits(limits);
    let image = reader.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => ApiError::BadRequest(format!(
            "a picture has at most {MAX_SOURCE_SIDE} pixels on a side"
        )),
        _ => not_an_image(),
    })?;

    let side = image.width().min(image.height());
    let square = image.crop_imm(
        (image.width() - side) / 2,
        (image.height() - side) / 2,
        side,
        side,
    );
    let resized = square.resize_exact(SIDE, SIDE, FilterType::Lanczos3);
    let mut png = Vec::new();
    resized
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|e| ApiError::Internal(format!("cannot encode the picture: {e}")))?;
    let version = hex::encode(&Sha256::digest(&png)[..8]);
    Ok(Picture { png, version })
}

/// Where Burst keeps `user`'s picture of `version`.
pub fn storage_key(user: Uuid, version: &str) -> String {
    format!("avatars/{user}/{version}.png")
}

/// The address Burst serves `user`'s picture of `version` at: a new picture
/// is a new address, so browsers never show a replaced one.
pub fn url(user: Uuid, version: &str) -> String {
    format!(
        "/api/users/{}/avatar?v={version}",
        burst_core::id::format_user_id(user)
    )
}

/// The storage key of the picture `user` uploaded, when `avatar_url` is the
/// address of one. An identity provider's picture is an address elsewhere.
pub fn uploaded_key(user: Uuid, avatar_url: Option<&str>) -> Option<String> {
    let version = avatar_url?.strip_prefix(&url(user, ""))?;
    (version.len() == 16 && version.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| storage_key(user, version))
}

/// Whether `avatar_url` is a picture uploaded to Burst, which an identity
/// provider's picture does not replace.
pub fn is_uploaded(avatar_url: Option<&str>) -> bool {
    avatar_url.is_some_and(|u| u.starts_with("/api/users/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, Rgba, RgbaImage};

    fn encoded(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut out), format)
            .expect("encode");
        out
    }

    /// A wide image: red on the left third, green in the middle, blue on the right.
    fn bands(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgba8(RgbaImage::from_fn(width, height, |x, _| {
            match x * 3 / width {
                0 => Rgba([255, 0, 0, 255]),
                1 => Rgba([0, 255, 0, 255]),
                _ => Rgba([0, 0, 255, 255]),
            }
        }))
    }

    #[test]
    fn a_picture_becomes_a_square_png_of_its_centre() {
        let picture = normalize(&encoded(&bands(900, 300), ImageFormat::Png)).expect("picture");
        let out = image::load_from_memory_with_format(&picture.png, ImageFormat::Png).expect("png");
        assert_eq!((out.width(), out.height()), (SIDE, SIDE));
        // The centre third of a 3:1 image is the green band, edge to edge.
        let rgba = out.to_rgba8();
        assert_eq!(rgba.get_pixel(2, SIDE / 2), &Rgba([0, 255, 0, 255]));
        assert_eq!(rgba.get_pixel(SIDE - 3, SIDE / 2), &Rgba([0, 255, 0, 255]));
        assert_eq!(picture.version.len(), 16);
    }

    #[test]
    fn jpeg_gif_and_webp_are_accepted() {
        let image = bands(120, 90);
        for format in [ImageFormat::Jpeg, ImageFormat::Gif, ImageFormat::WebP] {
            let source = match format {
                ImageFormat::Jpeg => DynamicImage::ImageRgb8(image.to_rgb8()),
                _ => image.clone(),
            };
            let picture =
                normalize(&encoded(&source, format)).unwrap_or_else(|e| panic!("{format:?}: {e}"));
            assert!(picture.png.starts_with(b"\x89PNG"), "{format:?}");
        }
    }

    #[test]
    fn metadata_does_not_survive() {
        // A JPEG with an EXIF segment, as a phone writes one.
        let mut jpeg = encoded(
            &DynamicImage::ImageRgb8(bands(64, 64).to_rgb8()),
            ImageFormat::Jpeg,
        );
        let exif = b"\xFF\xE1\x00\x16Exif\x00\x00GPS 48.8566N 2.3522E";
        jpeg.splice(2..2, exif.iter().copied());
        let picture = normalize(&jpeg).expect("picture");
        assert!(!picture.png.windows(4).any(|w| w == b"Exif"));
        assert!(!picture.png.windows(3).any(|w| w == b"GPS"));
    }

    #[test]
    fn what_is_not_an_image_is_refused() {
        for data in [
            &b"<svg xmlns='http://www.w3.org/2000/svg'/>"[..],
            b"hello",
            b"\x89PNG\r\n\x1a\nbroken",
        ] {
            assert!(
                matches!(normalize(data), Err(ApiError::BadRequest(_))),
                "{:?}",
                String::from_utf8_lossy(data)
            );
        }
        // A BMP header: an image format, not one a picture may come in.
        let bmp = [b"BM".as_slice(), &[0u8; 64]].concat();
        assert!(matches!(normalize(&bmp), Err(ApiError::BadRequest(_))));
    }

    #[test]
    fn a_file_too_large_or_an_image_too_big_is_refused() {
        assert!(matches!(
            normalize(&vec![0u8; MAX_UPLOAD_BYTES + 1]),
            Err(ApiError::PayloadTooLarge(_))
        ));
        // A small PNG declaring an image wider than the limit.
        let wide = encoded(
            &DynamicImage::new_luma8(MAX_SOURCE_SIDE + 1, 1),
            ImageFormat::Png,
        );
        assert!(wide.len() < MAX_UPLOAD_BYTES);
        assert!(matches!(normalize(&wide), Err(ApiError::BadRequest(m)) if m.contains("pixels")));
    }

    #[test]
    fn only_a_burst_address_names_an_uploaded_picture() {
        let user = Uuid::now_v7();
        let address = url(user, "0123456789abcdef");
        assert_eq!(
            uploaded_key(user, Some(&address)),
            Some(storage_key(user, "0123456789abcdef"))
        );
        assert!(is_uploaded(Some(&address)));
        for other in [
            "https://idp.example/pictures/alice.png",
            &url(Uuid::now_v7(), "0123456789abcdef"),
            &url(user, "../../etc/passwd"),
            &url(user, "0123"),
        ] {
            assert_eq!(uploaded_key(user, Some(other)), None, "{other}");
        }
        assert!(!is_uploaded(Some("https://idp.example/pictures/alice.png")));
        assert!(!is_uploaded(None));
    }
}
