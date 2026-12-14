//! Smart zoom (two-finger double-tap on a trackpad).
//!
//! winit turns the gesture into `smartMagnifyWithEvent:` but egui-winit drops it, so a local
//! `NSEvent` monitor sets a flag the UI loop polls. The monitor only observes: the event is
//! passed on unchanged. Inside `macos`, which is the one module allowed to use `unsafe`.

use std::sync::atomic::{AtomicBool, Ordering};

static SMART_ZOOM: AtomicBool = AtomicBool::new(false);
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// True once if a smart-zoom gesture arrived since the last call.
pub fn take_smart_zoom() -> bool {
    SMART_ZOOM.swap(false, Ordering::AcqRel)
}

/// Records a gesture and wakes the UI. Split out so the flag logic can be tested.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn note_gesture() {
    SMART_ZOOM.store(true, Ordering::Release);
    if let Some(ctx) = super::REPAINT.get() {
        ctx.request_repaint();
    }
}

/// `NSEventMaskSmartMagnify`: `1 << NSEventTypeSmartMagnify` (32).
#[cfg(target_os = "macos")]
const SMART_MAGNIFY_MASK: u64 = 1 << 32;

/// Installs the monitor once. Must run on the main thread after `NSApplication` exists
/// (the first UI frame is fine). Later calls do nothing.
#[cfg(target_os = "macos")]
pub fn install_smart_zoom() {
    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};

    if INSTALLED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Some(cls) = AnyClass::get(c"NSEvent") else {
        return;
    };
    // A local monitor must return the event (or nil to swallow it); we pass it on unchanged.
    let block = RcBlock::new(|event: *mut AnyObject| -> *mut AnyObject {
        note_gesture();
        event
    });
    // SAFETY: `addLocalMonitorForEventsMatchingMask:handler:` is a documented NSEvent class
    // method (macOS 10.6+) taking a mask and a block `NSEvent *(^)(NSEvent *)`. The block is
    // `'static` and copied by AppKit; the returned monitor token is leaked on purpose so the
    // monitor lives for the whole process. Called on the main thread.
    let monitor: *mut AnyObject = unsafe {
        msg_send![cls, addLocalMonitorForEventsMatchingMask: SMART_MAGNIFY_MASK, handler: &*block]
    };
    std::mem::forget(block);
    if monitor.is_null() {
        tracing::warn!("could not install the smart-zoom monitor");
        INSTALLED.store(false, Ordering::Release);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn install_smart_zoom() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gesture_is_reported_once() {
        assert!(!take_smart_zoom());
        note_gesture();
        assert!(take_smart_zoom());
        assert!(!take_smart_zoom());
    }
}
