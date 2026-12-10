# 0001: UI toolkit and `unsafe` policy

**Status:** accepted

egui/eframe on the **glow (OpenGL 3.2)** backend. Metal-only toolkits cannot run on macOS 10.12;
`wgpu` is allowed only behind a feature flag for 10.15+. `unsafe` is denied workspace-wide and
allowed only in `alp-app/src/macos.rs` (objc2), each block with a `// SAFETY:` comment.
M0 uses it to add `application:openFiles:` to winit's delegate (winit does not implement it).
Because AppKit sends that message before `applicationDidFinishLaunching:`, the method is installed
from an `NSApplicationWillFinishLaunchingNotification` observer registered before the event loop.
