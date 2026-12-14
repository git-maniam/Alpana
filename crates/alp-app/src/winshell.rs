//! Windows integration: the menu bar on the window and the system's animation setting.
//!
//! One of the two modules allowed to use `unsafe` (ADR-0001, ADR-0028), with `macos`.
#![allow(unsafe_code)]

use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Puts the menu bar on the window and lets muda route accelerators through its subclass.
pub fn attach_menu(menu: &muda::Menu, cc: &eframe::CreationContext<'_>) {
    let Ok(handle) = cc.window_handle() else {
        tracing::warn!("no window handle: the menu bar is not attached");
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    // SAFETY: `win.hwnd` is the live top-level window winit just created, on this (the UI)
    // thread; muda only calls `SetMenu` and subclasses that window.
    if let Err(e) = unsafe { menu.init_for_hwnd(win.hwnd.get()) } {
        tracing::warn!("cannot attach the menu bar: {e}");
    }
}

/// True when Windows is set to show no animations (Settings > Accessibility > Visual effects).
pub fn reduce_motion_enabled() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
    };
    let mut on: i32 = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL (i32) through `pvParam`, which points at
    // a live local; `uiParam` is 0 and `fWinIni` 0 for a read.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            std::ptr::from_mut(&mut on).cast(),
            0,
        )
    };
    ok != 0 && on == 0
}
