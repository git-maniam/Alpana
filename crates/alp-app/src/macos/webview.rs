//! The off-screen `WKWebView` that draws Mermaid for the Preview tab (ADR-0022, decision 1).
//!
//! The view is never added to a window. The page is an empty HTML string under a locked-down CSP
//! with page JavaScript off; Mermaid is injected as a user script into a named content world and
//! driven through `callAsyncJavaScript`, so the diagram text is an argument, never spliced into
//! source. The only way out is the completion handler's return value (no message handlers).
//!
//! Everything here must run on the main thread; [`PreviewView::new`] takes the marker for that.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::MainThreadMarker;
use objc2_foundation::{NSDictionary, NSError, NSString};
use objc2_web_kit::{
    WKContentRuleList, WKContentRuleListStore, WKContentWorld, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration, WKWebpagePreferences,
    WKWebsiteDataStore,
};
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

/// Name of the content world that holds Mermaid.
/// Origin of the host page. `.invalid` never resolves (RFC 2606).
const BASE_URL: &str = "https://preview.alpana.invalid/";

const WORLD: &str = "alpana-preview";

/// Host page: empty, no network of any kind.
const HOST_HTML: &str = "<!doctype html><html><head><meta charset=\"utf-8\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:\">\
</head><body></body></html>";

/// A `WKContentRuleList` (NFR-013), a second wall behind the CSP: block every load, then let
/// through `data:` and the host page's own URL. Later rules win, so the two exceptions come last.
/// The host page itself is the only thing at `BASE_URL`; every other path there stays blocked.
const BLOCK_RULES: &str = r#"[
{"trigger":{"url-filter":".*"},"action":{"type":"block"}},
{"trigger":{"url-filter":"^data:"},"action":{"type":"ignore-previous-rules"}},
{"trigger":{"url-filter":"^https://preview\\.alpana\\.invalid/$"},"action":{"type":"ignore-previous-rules"}}
]"#;

/// The async function body run for every render. `text` and `gen` come in as arguments. It waits
/// (up to 10 s) for the injected scripts, renders with strict security and plain SVG labels, and
/// returns a JSON string `{"svg":…}` or `{"error":…}`.
const RENDER_JS: &str = r#"
for (let i = 0; i < 200 && !globalThis.mermaid; i++) { await new Promise(r => setTimeout(r, 50)); }
if (!globalThis.mermaid) { return JSON.stringify({error: "Mermaid did not load"}); }
try {
  if (!globalThis.__alpInit) {
    const z = globalThis["mermaid-zenuml"];
    if (z) { await globalThis.mermaid.registerExternalDiagrams([z]); }
    globalThis.__alpInit = true;
  }
  globalThis.mermaid.initialize({startOnLoad: false, securityLevel: "strict", htmlLabels: false,
    flowchart: {htmlLabels: false}, class: {htmlLabels: false}, theme: theme || "default"});
  const out = await globalThis.mermaid.render("alp" + gen, text);
  return JSON.stringify({svg: out.svg});
} catch (e) {
  return JSON.stringify({error: String((e && e.message) || e)});
}
"#;

/// One result of a render request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderResult {
    Svg(String),
    Error(String),
}

/// The web view and its content world. Dropping it releases the web view (and so kills a runaway
/// layout); make a new one to recover.
pub struct PreviewView {
    view: Retained<WKWebView>,
    world: Retained<WKContentWorld>,
    /// Set once the rule list is attached and the host page has been asked to load. The page
    /// is not loaded before then, so no request can start without the rule list.
    armed: Rc<Cell<bool>>,
}

impl PreviewView {
    /// A hardened view with `scripts` (Mermaid, then optional extras) injected at document start.
    pub fn new(mtm: MainThreadMarker, scripts: &[String]) -> Self {
        // SAFETY: all calls below are documented WebKit/Foundation selectors, made on the main
        // thread (proved by `mtm`) with objects created here and valid for the whole block.
        unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            let prefs = WKWebpagePreferences::new(mtm);
            // Page scripts stay off; scripts the app injects still run.
            prefs.setAllowsContentJavaScript(false);
            config.setDefaultWebpagePreferences(Some(&prefs));
            config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
            config
                .preferences()
                .setJavaScriptCanOpenWindowsAutomatically(false);

            let world = WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm);
            let controller = config.userContentController();
            for src in scripts {
                let script =
                    WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                        mtm.alloc(),
                        &NSString::from_str(src),
                        WKUserScriptInjectionTime::AtDocumentStart,
                        true,
                        &world,
                    );
                controller.addUserScript(&script);
            }
            let view = WKWebView::initWithFrame_configuration(
                mtm.alloc(),
                objc2_foundation::NSRect::new(
                    objc2_foundation::NSPoint::new(0.0, 0.0),
                    objc2_foundation::NSSize::new(1024.0, 768.0),
                ),
                &config,
            );
            // The host page loads only after the content rule list is compiled and attached; if
            // that fails, it never loads (fail closed) and every render times out.
            let armed = Rc::new(Cell::new(false));
            let (v, flag) = (view.clone(), armed.clone());
            let handler = RcBlock::new(move |list: *mut WKContentRuleList, error: *mut NSError| {
                if list.is_null() || !error.is_null() {
                    tracing::error!("the preview's content rule list did not compile");
                    return;
                }
                // SAFETY: WebKit passes a valid list when `list` is non-null; the handler runs
                // on the main thread, where the view lives.
                v.configuration()
                    .userContentController()
                    .addContentRuleList(&*list);
                // A named (never resolvable) origin, not an opaque one: ZenUML touches web
                // storage, which throws a SecurityError on an opaque origin. The CSP and the
                // rule list still block all loads.
                let base = objc2_foundation::NSURL::URLWithString(&NSString::from_str(BASE_URL));
                let _ = v.loadHTMLString_baseURL(&NSString::from_str(HOST_HTML), base.as_deref());
                flag.set(true);
            });
            if let Some(store) = WKContentRuleListStore::defaultStore(mtm) {
                store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                    Some(&NSString::from_str("alpana-preview-block")),
                    Some(&NSString::from_str(BLOCK_RULES)),
                    Some(&handler),
                );
            }
            Self { view, world, armed }
        }
    }

    /// Whether the host page has finished loading. A render requested earlier would be lost when
    /// the load replaces the frame ("completion handler no longer reachable").
    pub fn ready(&self) -> bool {
        // SAFETY: `isLoading` is a plain getter, called on the main thread.
        unsafe { self.armed.get() && !self.view.isLoading() }
    }

    /// Render `text` with Mermaid theme `theme` (empty for the default). `done` runs once, later,
    /// on the main thread, with the generation it was asked for. The caller drops stale results.
    pub fn render(
        &self,
        generation: u64,
        text: &str,
        theme: &str,
        done: impl FnOnce(u64, RenderResult) + 'static,
    ) {
        let done = Rc::new(RefCell::new(Some(done)));
        let handler = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
            let Some(done) = done.borrow_mut().take() else {
                return;
            };
            let out = if !error.is_null() {
                // SAFETY: WebKit passes a valid NSError when `error` is non-null.
                let msg = unsafe {
                    let e = &*error;
                    let key = NSString::from_str("WKJavaScriptExceptionMessage");
                    // `downcast_ref` checks the class, so a non-string value gives no detail.
                    let detail = e
                        .userInfo()
                        .objectForKey(&key)
                        .and_then(|o| o.downcast_ref::<NSString>().map(ToString::to_string))
                        .unwrap_or_default();
                    format!("{} {detail}", e.localizedDescription())
                };
                RenderResult::Error(msg)
            } else if result.is_null() {
                RenderResult::Error("no result".to_owned())
            } else {
                // SAFETY: WebKit passes a valid object when `result` is non-null; the class is
                // checked before it is read as a string.
                let obj = unsafe { &*result };
                match obj.downcast_ref::<NSString>() {
                    Some(s) => parse_result(&s.to_string()),
                    None => RenderResult::Error("the script did not return a string".to_owned()),
                }
            };
            done(generation, out);
        });
        // SAFETY: `callAsync…` is called on the main thread (the view is main-thread-only and so
        // is `self`); the arguments dictionary holds NSStrings and an NSNumber only; the handler
        // block is copied by WebKit and owns everything it captures.
        unsafe {
            let keys = [
                &*NSString::from_str("text"),
                &*NSString::from_str("theme"),
                &*NSString::from_str("gen"),
            ];
            let text: Retained<AnyObject> = Retained::cast_unchecked(NSString::from_str(text));
            let theme: Retained<AnyObject> = Retained::cast_unchecked(NSString::from_str(theme));
            let gen: Retained<AnyObject> =
                Retained::cast_unchecked(objc2_foundation::NSNumber::new_u64(generation));
            let args: Retained<NSDictionary<NSString, AnyObject>> =
                NSDictionary::from_retained_objects(&keys, &[text, theme, gen]);
            self.view
                .callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                    &NSString::from_str(RENDER_JS),
                    Some(&args),
                    None,
                    &self.world,
                    Some(&handler),
                );
        }
    }
}

fn parse_result(json: &str) -> RenderResult {
    let v: serde_json::Value = match serde_json::from_str(json) {
        Ok(v) => v,
        Err(e) => return RenderResult::Error(e.to_string()),
    };
    match (
        v.get("svg").and_then(|s| s.as_str()),
        v.get("error").and_then(|s| s.as_str()),
    ) {
        (Some(svg), _) => RenderResult::Svg(svg.to_owned()),
        (None, Some(err)) => RenderResult::Error(err.to_owned()),
        _ => RenderResult::Error("unexpected result".to_owned()),
    }
}

/// Dev switch `ALPANA_PREVIEW_SVG` (ADR-0022, Verification): render `text` once and return the
/// SVG, pumping the main run loop until the result arrives or `timeout_s` passes. No window is
/// ever created.
pub fn render_blocking(scripts: &[String], text: &str, timeout_s: f64) -> RenderResult {
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSRunLoop};
    let Some(mtm) = MainThreadMarker::new() else {
        return RenderResult::Error("not on the main thread".to_owned());
    };
    let view = PreviewView::new(mtm, scripts);
    let slot: Rc<RefCell<Option<RenderResult>>> = Rc::new(RefCell::new(None));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs_f64(timeout_s);
    let mut sent = false;
    while slot.borrow().is_none() && std::time::Instant::now() < deadline {
        if !sent && view.ready() {
            sent = true;
            let sink = slot.clone();
            view.render(1, text, "", move |_, r| *sink.borrow_mut() = Some(r));
        }
        // SAFETY: pumping the current thread's run loop for 50 ms, on the main thread.
        unsafe {
            let rl = NSRunLoop::currentRunLoop();
            let until = NSDate::dateWithTimeIntervalSinceNow(0.05);
            let _ = rl.runMode_beforeDate(NSDefaultRunLoopMode, &until);
        }
    }
    let result = slot.borrow_mut().take();
    result.unwrap_or(RenderResult::Error("timed out".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_list_blocks_everything_but_data_and_the_host_page() {
        let rules: serde_json::Value = serde_json::from_str(BLOCK_RULES).expect("valid JSON");
        let rules = rules.as_array().expect("an array");
        let action = |i: usize| rules[i]["action"]["type"].as_str().unwrap_or_default();
        let filter = |i: usize| {
            rules[i]["trigger"]["url-filter"]
                .as_str()
                .unwrap_or_default()
        };
        assert_eq!(rules.len(), 3);
        // First the catch-all block, then only exceptions (later rules win).
        assert_eq!((filter(0), action(0)), (".*", "block"));
        assert!(rules[1..]
            .iter()
            .all(|r| r["action"]["type"] == "ignore-previous-rules"));
        assert_eq!(filter(1), "^data:");
        // The exception for the host page is anchored at both ends: no other path gets through.
        assert_eq!(filter(2), r"^https://preview\.alpana\.invalid/$");
    }

    #[test]
    fn parses_svg_error_and_garbage() {
        assert_eq!(
            parse_result(r#"{"svg":"<svg/>"}"#),
            RenderResult::Svg("<svg/>".into())
        );
        assert_eq!(
            parse_result(r#"{"error":"bad"}"#),
            RenderResult::Error("bad".into())
        );
        assert!(matches!(parse_result("nope"), RenderResult::Error(_)));
        assert!(matches!(parse_result("{}"), RenderResult::Error(_)));
    }
}
