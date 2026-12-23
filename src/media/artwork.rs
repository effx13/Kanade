//! Decodes album art to the size the widget draws it at.

use std::{sync::Arc, time::Duration};

use anyhow::{Context as _, Result};
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use windows::{
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapInterpolationMode, BitmapPixelFormat,
        BitmapTransform, ColorManagementMode, ExifOrientationMode,
    },
    Storage::Streams::IRandomAccessStreamReference,
};

use crate::platform::winrt::wait;

const TIMEOUT: Duration = Duration::from_secs(2);
/// Length of the shorter side, enough for a taskbar at 200% scaling.
const TARGET_SIDE: u32 = 96;

pub fn decode(thumbnail: &IRandomAccessStreamReference) -> Result<Arc<RenderImage>> {
    let stream = wait(&thumbnail.OpenReadAsync()?, TIMEOUT)?;
    let decoder = wait(&BitmapDecoder::CreateAsync(&stream)?, TIMEOUT)?;
    let (width, height) = scaled_size(decoder.PixelWidth()?, decoder.PixelHeight()?);
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(width)?;
    transform.SetScaledHeight(height)?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let pixels = wait(
        &decoder.GetPixelDataTransformedAsync(
            // GPUI takes BGRA bytes in the container that is named after RGBA.
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::ColorManageToSRgb,
        )?,
        TIMEOUT,
    )?
    .DetachPixelData()?;
    let buffer = RgbaImage::from_raw(width, height, pixels.to_vec())
        .context("the decoder returned a short buffer")?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

fn scaled_size(width: u32, height: u32) -> (u32, u32) {
    let shorter = width.min(height).max(1);
    if shorter <= TARGET_SIDE {
        return (width, height);
    }
    let scale = |side: u32| (side * TARGET_SIDE).div_ceil(shorter);
    (scale(width), scale(height))
}

#[cfg(test)]
mod tests {
    use super::scaled_size;

    #[test]
    fn large_art_shrinks_to_the_target_and_keeps_its_shape() {
        assert_eq!(scaled_size(600, 600), (96, 96));
        assert_eq!(scaled_size(1280, 720), (171, 96));
        assert_eq!(scaled_size(64, 64), (64, 64));
    }
}
