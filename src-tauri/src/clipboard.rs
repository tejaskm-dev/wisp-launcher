//! Pictures on the clipboard. Wisp puts them there itself: a web view may refuse a picture that
//! took a moment to make, and some can't copy one at all.

use std::sync::{Arc, Mutex};

use tauri::State;
use tauri::ipc::{InvokeBody, Request};

use crate::library::blocking;

/// Kept open: on Linux, what was copied is gone once whoever copied it lets go.
#[derive(Default)]
pub struct Clipboard(Arc<Mutex<Option<arboard::Clipboard>>>);

/// Puts a picture (the bytes of a PNG, JPEG or WebP) on the clipboard.
#[tauri::command]
pub async fn copy_picture(request: Request<'_>, clipboard: State<'_, Clipboard>) -> Result<(), String> {
    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        // Where the web view can't send bytes as they are, they come as numbers.
        InvokeBody::Json(numbers) => serde_json::from_value(numbers.clone()).map_err(|_| "There's no picture to copy.")?,
    };
    let clipboard = clipboard.0.clone();
    blocking(move || {
        let picture = pixels(&bytes)?;
        let mut open = clipboard.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let busy = |error: arboard::Error| format!("The clipboard can't be used right now ({error}).");
        if open.is_none() {
            *open = Some(arboard::Clipboard::new().map_err(busy)?);
        }
        let copied = open.as_mut().map_or(Ok(()), |clipboard| clipboard.set_image(picture)).map_err(busy);
        if copied.is_err() {
            // Opened afresh next time.
            *open = None;
        }
        copied
    })
    .await
}

fn pixels(bytes: &[u8]) -> Result<arboard::ImageData<'static>, String> {
    let picture = image::load_from_memory(bytes).map_err(|_| "That picture can't be read.")?.into_rgba8();
    Ok(arboard::ImageData { width: picture.width() as usize, height: picture.height() as usize, bytes: picture.into_raw().into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_becomes_its_pixels() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_fn(3, 2, |x, _| image::Rgba([x as u8, 9, 9, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let picture = pixels(png.get_ref()).unwrap();
        assert_eq!((picture.width, picture.height, picture.bytes.len()), (3, 2, 24));
        assert_eq!(picture.bytes[4], 1);
        assert!(pixels(b"not a picture").is_err());
    }
}
