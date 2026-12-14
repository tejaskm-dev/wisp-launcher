//! Wisp's icon follows the look (Settings, Appearance, Interface), and in Native its button style:
//! while Wisp runs, the Dock on macOS, the window and taskbar on Windows and Linux, and the tray
//! all show that icon. Classic is the icon Wisp is installed with, so picking it puts that one back.
//! The pictures are small WebP files built in (about 20 KB each); one is only decoded when it's put up,
//! off the main thread, and only once a look switch has finished animating.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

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
    image_of(app, current(app))
}

fn image_of(app: &AppHandle, picture: Option<&[u8]>) -> Option<Image<'static>> {
    match picture {
        Some(webp) => decode(webp),
        None => app.default_window_icon().map(|icon| icon.clone().to_owned()),
    }
}

fn decode(webp: &[u8]) -> Option<Image<'static>> {
    let pixels = image::load_from_memory_with_format(webp, image::ImageFormat::WebP).ok()?.into_rgba8();
    let (width, height) = pixels.dimensions();
    Some(Image::new_owned(pixels.into_raw(), width, height))
}

/// When the icon changes after a look switch: once the reveal (src/lib/lookSwitch.css, 1.1 s after the
/// new look's pictures are ready) and WebKit's frame for ending it are both over.
const AFTER_SWITCH: Duration = Duration::from_millis(1500);

/// Counts icon changes, so a switch made while an earlier one waits replaces it.
static TURN: AtomicU64 = AtomicU64::new(0);

/// Puts the look's icon up as Wisp starts.
pub fn show(app: &AppHandle) {
    put_up_after(app, Duration::ZERO);
}

/// Puts the new look's icon up once the switch has finished animating.
pub fn follow(app: &AppHandle) {
    put_up_after(app, AFTER_SWITCH);
}

/// Decoding and converting the pictures takes a few tens of milliseconds, and on macOS the main
/// thread also hands the window its frames, so doing it there stuttered the switch. Everything is
/// made ready on a thread of its own, and the main thread only hands finished pictures over.
fn put_up_after(app: &AppHandle, wait: Duration) {
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        if TURN.load(Ordering::SeqCst) != turn {
            return;
        }
        let ready = Ready::new(&app);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if TURN.load(Ordering::SeqCst) == turn {
                ready.put_up(&handle);
            }
        });
    });
}

/// The pictures one icon change hands over, made ahead of time.
struct Ready {
    /// The tray's, and the windows' own off macOS.
    icon: Option<Image<'static>>,
    /// The Dock's, as a PNG, or none to put the installed icon back.
    #[cfg(target_os = "macos")]
    dock: Option<Vec<u8>>,
    /// The taskbar's and Alt+Tab's on Windows: the window's big icon, square, in RGBA.
    #[cfg(windows)]
    taskbar: Option<(Vec<u8>, u32)>,
}

impl Ready {
    fn new(app: &AppHandle) -> Self {
        let picture = current(app);
        let icon = image_of(app, picture);
        Ready {
            #[cfg(target_os = "macos")]
            dock: picture.and_then(as_png),
            #[cfg(windows)]
            taskbar: icon.as_ref().map(taskbar_pixels),
            icon,
        }
    }

    /// On the main thread: AppKit, the window icons and the tray only take changes there.
    fn put_up(self, app: &AppHandle) {
        #[cfg(target_os = "macos")]
        dock(self.dock.as_deref());
        #[cfg(not(target_os = "macos"))]
        if let Some(icon) = &self.icon {
            for window in app.webview_windows().values() {
                let _ = window.set_icon(icon.clone());
            }
        }
        #[cfg(windows)]
        if let Some((pixels, side)) = &self.taskbar {
            taskbar(app, pixels, *side);
        }
        if let Some(tray) = app.tray_by_id(crate::away::TRAY) {
            let _ = tray.set_icon(self.icon);
        }
    }
}

/// The same picture as a PNG, for the Dock.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn as_png(webp: &[u8]) -> Option<Vec<u8>> {
    let pixels = image::load_from_memory_with_format(webp, image::ImageFormat::WebP).ok()?;
    let mut png = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

/// The Dock's icon: the picture given (a PNG), or the installed icon again for none.
#[cfg(target_os = "macos")]
fn dock(png: Option<&[u8]>) {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let picture = png.and_then(|png| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(png)));
    // SAFETY: on the main thread (checked above) with an image AppKit made, or none to restore
    // the bundle's icon, which is all the call asks for.
    unsafe { NSApplication::sharedApplication(main_thread).setApplicationIconImage(picture.as_deref()) };
}

/// The biggest size Windows shows a window's icon at (Alt+Tab, large taskbar buttons).
const TASKBAR_SIDE: u32 = 256;

/// The icon at the taskbar's size, in RGBA.
#[cfg_attr(not(windows), allow(dead_code))]
fn taskbar_pixels(icon: &Image<'_>) -> (Vec<u8>, u32) {
    let (width, height) = (icon.width(), icon.height());
    let pixels = image::RgbaImage::from_raw(width, height, icon.rgba().to_vec()).expect("an icon's pixels fill it");
    if width == TASKBAR_SIDE && height == TASKBAR_SIDE {
        return (pixels.into_raw(), TASKBAR_SIDE);
    }
    let side = TASKBAR_SIDE.min(width.max(height));
    let resized = image::imageops::resize(&pixels, side, side, image::imageops::FilterType::Lanczos3);
    (resized.into_raw(), side)
}

/// Windows keeps two icons per window: the small one in its title bar, which Tauri's `set_icon`
/// changes, and the big one the taskbar and Alt+Tab show, which nothing in Tauri changes. This sets
/// the big one the same way Tauri sets the small one. A taskbar button pinned from a shortcut keeps
/// the shortcut's icon, as Windows draws pinned buttons from the shortcut.
#[cfg(windows)]
fn taskbar(app: &AppHandle, rgba: &[u8], side: u32) {
    use std::sync::Mutex;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIcon, DestroyIcon, SendMessageW, HICON, ICON_BIG, WM_SETICON};

    // The big icon Wisp made last, destroyed once the windows hold the next one.
    static LAST: Mutex<Option<usize>> = Mutex::new(None);

    // CreateIcon takes BGRA, plus a mask that alpha makes redundant (Tauri's toolkit passes the
    // inverted alpha, one byte a pixel, and so does this).
    let mut bgra = rgba.to_vec();
    let mut mask = Vec::with_capacity(bgra.len() / 4);
    for pixel in bgra.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        mask.push(pixel[3].wrapping_sub(u8::MAX));
    }
    // SAFETY: both buffers hold side x side pixels and outlive the call, which copies them.
    let icon: HICON = unsafe { CreateIcon(std::ptr::null_mut(), side as i32, side as i32, 1, 32, mask.as_ptr(), bgra.as_ptr()) };
    if icon.is_null() {
        return;
    }
    for window in app.webview_windows().values() {
        if let Ok(hwnd) = window.hwnd() {
            // SAFETY: a live window of this app, on the main thread, given an icon that stays alive
            // until the next one replaces it.
            unsafe { SendMessageW(hwnd.0 as _, WM_SETICON, ICON_BIG as usize, icon as isize) };
        }
    }
    let previous = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).replace(icon as usize);
    if let Some(previous) = previous {
        // SAFETY: an icon this function made, which no window holds any more.
        unsafe { DestroyIcon(previous as HICON) };
    }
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
            // Windows' big icon is made at its biggest size, a whole picture.
            let (pixels, side) = taskbar_pixels(&icon);
            assert_eq!(side, TASKBAR_SIDE);
            assert_eq!(pixels.len(), (side * side * 4) as usize);
        }
    }
}
