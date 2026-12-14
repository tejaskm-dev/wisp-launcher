//! Wisp's icon follows the look (Settings, Appearance, Interface), and in Native its button style:
//! while Wisp runs, the Dock on macOS, the window and taskbar on Windows and Linux, and the tray
//! all show that icon. Classic is the icon Wisp is installed with, so picking it puts that one back.
//! The pictures are small WebP files built in (about 20 KB each); one is only decoded when it's put up.

use tauri::image::Image;
use tauri::{AppHandle, Manager};
use wisp_core::settings::{Look, Material, Settings};

use crate::SettingsState;

/// The look's own picture (Native's in its button style), or none for Classic (the installed icon).
fn picture(look: Look, material: Material) -> Option<&'static [u8]> {
    Some(match look {
        Look::Classic => return None,
        Look::Modern => include_bytes!("../icons/looks/wisp.webp"),
        Look::Azure => include_bytes!("../icons/looks/azure.webp"),
        Look::Native => match material {
            Material::Moss => include_bytes!("../icons/looks/native-moss.webp"),
            Material::Oak => include_bytes!("../icons/looks/native-oak.webp"),
            Material::Birch => include_bytes!("../icons/looks/native-birch.webp"),
            Material::Sakura => include_bytes!("../icons/looks/native-sakura.webp"),
            Material::Sandstone => include_bytes!("../icons/looks/native-sandstone.webp"),
            Material::Snow => include_bytes!("../icons/looks/native-snow.webp"),
            Material::Copper => include_bytes!("../icons/looks/native-copper.webp"),
            Material::Verdigris => include_bytes!("../icons/looks/native-verdigris.webp"),
            Material::Amethyst => include_bytes!("../icons/looks/native-amethyst.webp"),
            Material::Crimson => include_bytes!("../icons/looks/native-crimson.webp"),
            Material::Deepslate => include_bytes!("../icons/looks/native-deepslate.webp"),
        },
    })
}

/// Whether going from one set of settings to the other changes the icon.
pub fn changes(previous: &Settings, next: &Settings) -> bool {
    previous.look != next.look || (next.look == Look::Native && previous.material != next.material)
}

/// The picture for the settings that are on now.
fn current(app: &AppHandle) -> Option<&'static [u8]> {
    let settings = app.state::<SettingsState>();
    let settings = settings.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    picture(settings.look, settings.material)
}

/// The icon for the look that's on, as the tray and windows take it.
pub fn image(app: &AppHandle) -> Option<Image<'static>> {
    match current(app) {
        Some(png) => decode(png),
        None => app.default_window_icon().map(|icon| icon.clone().to_owned()),
    }
}

fn decode(webp: &[u8]) -> Option<Image<'static>> {
    let pixels = image::load_from_memory_with_format(webp, image::ImageFormat::WebP).ok()?.into_rgba8();
    let (width, height) = pixels.dimensions();
    Some(Image::new_owned(pixels.into_raw(), width, height))
}

/// Puts the look that's on up everywhere Wisp's icon shows. AppKit and the tray only take changes
/// on the main thread, so it all happens there.
pub fn show(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let app = &handle;
        #[cfg(target_os = "macos")]
        dock(current(app));
        let icon = image(app);
        #[cfg(not(target_os = "macos"))]
        if let Some(icon) = &icon {
            for window in app.webview_windows().values() {
                let _ = window.set_icon(icon.clone());
            }
        }
        if let Some(tray) = app.tray_by_id(crate::away::TRAY) {
            let _ = tray.set_icon(icon);
        }
    });
}

/// The same picture as a PNG, for the Dock.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn as_png(webp: &[u8]) -> Option<Vec<u8>> {
    let pixels = image::load_from_memory_with_format(webp, image::ImageFormat::WebP).ok()?;
    let mut png = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

/// The Dock's icon: the picture given, or the installed icon again for none. AppKit only reads
/// WebP from macOS 11, so it's handed a PNG made from it.
#[cfg(target_os = "macos")]
fn dock(webp: Option<&[u8]>) {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let picture = webp.and_then(as_png).and_then(|png| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&png)));
    // SAFETY: on the main thread (checked above) with an image AppKit made, or none to restore
    // the bundle's icon, which is all the call asks for.
    unsafe { NSApplication::sharedApplication(main_thread).setApplicationIconImage(picture.as_deref()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const MATERIALS: [Material; 11] = [
        Material::Moss,
        Material::Oak,
        Material::Birch,
        Material::Sakura,
        Material::Sandstone,
        Material::Snow,
        Material::Copper,
        Material::Verdigris,
        Material::Amethyst,
        Material::Crimson,
        Material::Deepslate,
    ];

    #[test]
    fn the_icon_changes_with_the_look_and_natives_button_style_only() {
        let classic = Settings::default();
        let native = Settings { look: Look::Native, ..Settings::default() };
        assert!(changes(&classic, &native));
        assert!(!changes(&native, &native.clone()));
        assert!(changes(&native, &Settings { material: Material::Oak, ..native.clone() }));
        // Another look's icon doesn't care about Native's button style.
        assert!(!changes(&classic, &Settings { material: Material::Oak, ..classic.clone() }));
    }

    #[test]
    fn every_icon_is_a_square_picture_big_enough_for_the_dock() {
        let mut pictures: Vec<_> = MATERIALS.iter().map(|&material| picture(Look::Native, material)).collect();
        pictures.push(picture(Look::Modern, Material::Moss));
        pictures.push(picture(Look::Azure, Material::Moss));
        assert_eq!(picture(Look::Classic, Material::Moss), None);
        for png in pictures {
            let webp = png.expect("a picture for every look but Classic");
            let icon = decode(webp).expect("a WebP picture");
            // What the Dock is handed reads back as the same picture.
            let png = as_png(webp).expect("converts for the Dock");
            let back = image::load_from_memory_with_format(&png, image::ImageFormat::Png).expect("a PNG");
            assert_eq!((back.width(), back.height()), (icon.width(), icon.height()));
            assert_eq!(icon.width(), icon.height());
            assert!(icon.width() >= 256, "{} pixels is too small for the Dock", icon.width());
        }
    }
}
