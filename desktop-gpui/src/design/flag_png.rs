//! Decode the original embedded flags with the existing PNG dependency.
use std::{io::Cursor, sync::Arc, time::Duration};

use gpui::{App, Asset, ImageCacheError, ImageFrame, RenderImage, SharedString};

pub(super) struct FlagPng;

impl Asset for FlagPng {
    type Source = SharedString;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(
        path: Self::Source,
        _: &mut App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            let source = super::flag_asset(&path).ok_or_else(|| {
                ImageCacheError::Asset(format!("Missing embedded flag {path}").into())
            })?;
            let frame = decode_flag(source).map_err(ImageCacheError::from)?;
            Ok(Arc::new(RenderImage::from_frames([frame])))
        }
    }
}

fn decode_flag(source: &[u8]) -> gpui::Result<ImageFrame> {
    let mut decoder = png::Decoder::new(Cursor::new(source));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;
    let invalid =
        || std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid embedded flag PNG");
    let mut pixels = vec![0; reader.output_buffer_size().ok_or_else(invalid)?];
    let frame = reader.next_frame(&mut pixels)?;
    pixels.truncate(frame.buffer_size());
    let pixels = match frame.color_type {
        png::ColorType::Rgba => {
            for pixel in pixels.chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
            pixels
        }
        png::ColorType::Rgb => pixels
            .chunks_exact(3)
            .flat_map(|pixel| [pixel[2], pixel[1], pixel[0], 255])
            .collect(),
        _ => return Err(invalid().into()),
    };
    ImageFrame::from_bgra(frame.width, frame.height, pixels, Duration::ZERO)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reference_palette_flag_keeps_alpha_and_rgb_channels() {
        let flag = super::decode_flag(super::super::flag_asset("flags/DE.png").unwrap()).unwrap();
        let pixels = flag.image.pixels();
        assert_eq!(pixels.len(), 72 * 72);
        assert!(pixels.iter().any(|p| p[3] == 0));
        assert!(
            pixels
                .iter()
                .any(|p| p[0] < 90 && p[1] < 90 && p[2] > 180 && p[3] == 255)
        );
    }
}
