//! The only module in the workspace allowed to use `unsafe` (ADR-0001).
//!
//! Finder opens documents via the `application:openFiles:` delegate message. We add that and a
//! termination handler to winit's delegate class when those methods are not already present.
#![allow(unsafe_code)]

#[cfg(target_os = "macos")]
use std::ffi::{c_char, CStr};
use std::path::PathBuf;
use std::sync::Mutex;

mod gestures;
pub use gestures::{install_smart_zoom, take_smart_zoom};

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

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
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

    /// Cancel AppKit's immediate termination and route the request through the normal window
    /// close handler, which asks about every dirty document. AppKit uses NSInteger values 0 and 1
    /// for NSTerminateCancel and NSTerminateNow, respectively.
    extern "C" fn should_terminate(_this: &AnyObject, _cmd: Sel, _app: &AnyObject) -> isize {
        queue_termination(REPAINT.get())
    }

    fn queue_termination(ctx: Option<&egui::Context>) -> isize {
        if let Some(ctx) = ctx {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
            0
        } else {
            // The UI has not been created, so there can be no unsaved documents.
            1
        }
    }

    /// Arrange for `install_open_files` to run when AppKit is about to finish launching.
    ///
    /// AppKit sends `application:openFiles:` *before* `applicationDidFinishLaunching:`, so the
    /// method has to exist before eframe's app-creation callback runs. winit's delegate class is
    /// registered by then, which makes `NSApplicationWillFinishLaunchingNotification` the hook.
    pub fn install_open_files_early() {
        use block2::RcBlock;
        use objc2_foundation::{NSNotification, NSNotificationCenter, NSProcessInfo, NSString};
        use std::ptr::NonNull;
        // An unbundled run (`cargo run`, `target/release/alpana`) would show the binary name in
        // the menu bar and Activity Monitor; the product name is "Alpana".
        NSProcessInfo::processInfo().setProcessName(&NSString::from_str("Alpana"));
        let center = NSNotificationCenter::defaultCenter();
        let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
        let block = RcBlock::new(|_n: NonNull<NSNotification>| {
            let ok = install_open_files();
            tracing::info!(ok, "openFiles handler installed");
            let ok = install_terminate_handler();
            if !ok {
                tracing::warn!("could not install macOS termination handler");
            }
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

    /// Add the termination callback without replacing any method supplied by winit.
    fn install_terminate_handler() -> bool {
        let Some(cls) = AnyClass::get(c"WinitApplicationDelegate") else {
            return false;
        };
        type Imp = extern "C" fn(&AnyObject, Sel, &AnyObject) -> isize;
        let imp: Imp = should_terminate;
        // SAFETY: `applicationShouldTerminate:` returns NSInteger and accepts the application;
        // `q@:@` matches the 64-bit macOS ABI and the registered delegate class is live.
        unsafe {
            ffi::class_addMethod(
                cls as *const AnyClass as *mut _,
                sel!(applicationShouldTerminate:),
                std::mem::transmute::<Imp, unsafe extern "C-unwind" fn()>(imp),
                c"q@:@".as_ptr(),
            )
            .as_bool()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn termination_is_canceled_and_queues_a_close_request() {
            assert_eq!(queue_termination(None), 1);
            let ctx = egui::Context::default();
            let mut reply = 1;
            let mut output = ctx.run_ui(egui::RawInput::default(), |_| {
                reply = queue_termination(Some(&ctx));
            });
            assert_eq!(reply, 0);
            assert!(output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Close));
            output.textures_delta.clear();
        }
    }
}

#[cfg(target_os = "macos")]
mod appearance {
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{msg_send, sel};
    use objc2_foundation::{NSPoint, NSRect};

    /// NSWindowButton values for close, miniaturize and zoom.
    const BUTTONS: [isize; 3] = [0, 1, 2];

    /// True when System Settings > Accessibility > Display > Reduce motion is on.
    pub fn reduce_motion_enabled() -> bool {
        let Some(cls) = AnyClass::get(c"NSWorkspace") else {
            return false;
        };
        // SAFETY: `sharedWorkspace` is a documented class method returning an NSWorkspace (or
        // nil); `accessibilityDisplayShouldReduceMotion` (macOS 10.12+) is a BOOL getter, and we
        // check `respondsToSelector:` first. Both run on the main thread.
        unsafe {
            let ws: *mut AnyObject = msg_send![cls, sharedWorkspace];
            if ws.is_null() {
                return false;
            }
            let ok: Bool =
                msg_send![&*ws, respondsToSelector: sel!(accessibilityDisplayShouldReduceMotion)];
            if !ok.as_bool() {
                return false;
            }
            let on: Bool = msg_send![&*ws, accessibilityDisplayShouldReduceMotion];
            on.as_bool()
        }
    }

    /// Moves the traffic lights of the app window so their centre sits `band_h / 2` points below
    /// the top edge, i.e. level with the middle of the threshold band. AppKit puts them for a
    /// 28 pt title bar and resets them on resize, so the app calls this every frame; it only
    /// writes when a button is off its target. Returns the largest correction applied, in points.
    pub fn centre_traffic_lights(band_h: f64) -> f64 {
        let Some(app_cls) = AnyClass::get(c"NSApplication") else {
            return 0.0;
        };
        let winit_window = AnyClass::get(c"WinitWindow");
        let mut moved = 0.0_f64;
        // SAFETY: only documented AppKit/Foundation selectors are sent, each with the argument
        // and return types AppKit declares (NSInteger for the button kind, NSRect/NSPoint by
        // value). Every pointer is nil-checked before use and nothing is retained past the
        // call. This runs on the main thread (inside eframe's update).
        unsafe {
            let app: *mut AnyObject = msg_send![app_cls, sharedApplication];
            if app.is_null() {
                return 0.0;
            }
            let windows: *mut AnyObject = msg_send![&*app, windows];
            if windows.is_null() {
                return 0.0;
            }
            let count: usize = msg_send![&*windows, count];
            for i in 0..count {
                let win: *mut AnyObject = msg_send![&*windows, objectAtIndex: i];
                if win.is_null() {
                    continue;
                }
                if let Some(cls) = winit_window {
                    let is: Bool = msg_send![&*win, isKindOfClass: cls];
                    if !is.as_bool() {
                        continue;
                    }
                }
                let content: *mut AnyObject = msg_send![&*win, contentView];
                if content.is_null() {
                    continue;
                }
                let content_frame: NSRect = msg_send![&*content, frame];
                let target = content_frame.size.height - band_h / 2.0;
                for kind in BUTTONS {
                    let button: *mut AnyObject = msg_send![&*win, standardWindowButton: kind];
                    if button.is_null() {
                        continue;
                    }
                    let bounds: NSRect = msg_send![&*button, bounds];
                    let in_window: NSRect = msg_send![&*button, convertRect: bounds, toView: std::ptr::null::<AnyObject>()];
                    let centre = in_window.origin.y + in_window.size.height / 2.0;
                    let delta = target - centre;
                    if delta.abs() < 0.5 {
                        continue;
                    }
                    let frame: NSRect = msg_send![&*button, frame];
                    let origin = NSPoint::new(frame.origin.x, frame.origin.y + delta);
                    let _: () = msg_send![&*button, setFrameOrigin: origin];
                    moved = moved.max(delta.abs());
                }
            }
        }
        moved
    }
}

#[cfg(target_os = "macos")]
pub use appearance::{centre_traffic_lights, reduce_motion_enabled};
#[cfg(not(target_os = "macos"))]
pub fn reduce_motion_enabled() -> bool {
    #[cfg(windows)]
    {
        crate::winshell::reduce_motion_enabled()
    }
    #[cfg(not(windows))]
    false
}
#[cfg(not(target_os = "macos"))]
pub fn centre_traffic_lights(_band_h: f64) -> f64 {
    0.0
}

#[cfg(target_os = "macos")]
pub use imp::install_open_files_early;
#[cfg(not(target_os = "macos"))]
pub fn install_open_files_early() {}
