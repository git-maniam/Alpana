//! The only module in the workspace allowed to use `unsafe` (ADR-0001).
//!
//! Finder opens documents via the `application:openFiles:` delegate message. winit's delegate
//! does not implement it, so we add the method to winit's delegate class at runtime.
#![allow(unsafe_code)]

use std::ffi::{c_char, CStr};
use std::path::PathBuf;
use std::sync::Mutex;

static PENDING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static REPAINT: std::sync::OnceLock<egui::Context> = std::sync::OnceLock::new();

/// Wake the UI when files arrive from Finder (the app otherwise repaints only on input).
pub fn set_repaint_context(ctx: egui::Context) {
    let _ = REPAINT.set(ctx);
}

/// Paths Finder asked us to open since the last call.
pub fn take_pending_files() -> Vec<PathBuf> {
    std::mem::take(&mut *PENDING.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn push_pending(p: PathBuf) {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(p);
    if let Some(ctx) = REPAINT.get() {
        ctx.request_repaint();
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use objc2::ffi;
    use objc2::runtime::{AnyClass, AnyObject, Sel};
    use objc2::sel;

    extern "C" fn open_files(_this: &AnyObject, _cmd: Sel, _app: &AnyObject, files: &AnyObject) {
        // SAFETY: `files` is an NSArray<NSString> supplied by AppKit; we only call documented
        // NSArray/NSString selectors with matching signatures on the main thread.
        unsafe {
            let count: usize = objc2::msg_send![files, count];
            for i in 0..count {
                let s: *mut AnyObject = objc2::msg_send![files, objectAtIndex: i];
                if s.is_null() {
                    continue;
                }
                let c: *const c_char = objc2::msg_send![&*s, UTF8String];
                if !c.is_null() {
                    push_pending(PathBuf::from(
                        CStr::from_ptr(c).to_string_lossy().into_owned(),
                    ));
                }
            }
        }
    }

    /// Arrange for `install_open_files` to run when AppKit is about to finish launching.
    ///
    /// AppKit sends `application:openFiles:` *before* `applicationDidFinishLaunching:`, so the
    /// method has to exist before eframe's app-creation callback runs. winit's delegate class is
    /// registered by then, which makes `NSApplicationWillFinishLaunchingNotification` the hook.
    pub fn install_open_files_early() {
        use block2::RcBlock;
        use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};
        use std::ptr::NonNull;
        let center = NSNotificationCenter::defaultCenter();
        let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
        let block = RcBlock::new(|_n: NonNull<NSNotification>| {
            let ok = install_open_files();
            tracing::info!(ok, "openFiles handler installed");
        });
        // SAFETY: the block is `'static`, takes the notification pointer AppKit passes, and the
        // returned observer token is intentionally leaked so it lives for the whole process.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block)
        };
        std::mem::forget(token);
    }

    /// Install `application:openFiles:` on winit's delegate. Returns false if the class is absent.
    pub fn install_open_files() -> bool {
        let Some(cls) = AnyClass::get(c"WinitApplicationDelegate") else {
            return false;
        };
        type Imp = extern "C" fn(&AnyObject, Sel, &AnyObject, &AnyObject);
        let imp: Imp = open_files;
        // SAFETY: the class is a live, registered class; the type encoding "v@:@@" matches
        // `Imp` (void return; self, _cmd, sender, filenames).
        unsafe {
            let ok = ffi::class_addMethod(
                cls as *const AnyClass as *mut _,
                sel!(application:openFiles:),
                std::mem::transmute::<Imp, unsafe extern "C-unwind" fn()>(imp),
                c"v@:@@".as_ptr(),
            );
            ok.as_bool()
        }
    }
}

#[cfg(target_os = "macos")]
pub use imp::install_open_files_early;
#[cfg(not(target_os = "macos"))]
pub fn install_open_files_early() {}
