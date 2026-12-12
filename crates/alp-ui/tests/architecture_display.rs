use alp_canvas::CanvasSource;
use alp_render::{text::ApproxMeasurer, Lod, Prim};
use alp_ui::editor::{Editor, SourceCache};
use std::collections::HashMap;

#[test]
fn architecture_canvas_follows_appearance_and_requests_adaptive_labels() {
    let editor = Editor::new("architecture-beta\n    service a(server)[Database]\n");
    let mut cache = SourceCache::new();
    let mut colors = Vec::new();
    for dark in [false, true] {
        cache.set_dark(dark);
        let source = cache.source(editor.engine(), &ApproxMeasurer);
        assert!(source.adaptive_labels());
        let ids: Vec<_> = source.elements().iter().map(|e| e.id).collect();
        let scene = source.scene(&ids, &HashMap::new(), Lod::Full);
        let color = scene
            .prims
            .iter()
            .find_map(|p| match p {
                Prim::Text { text, color, .. } if text == "Database" => Some(*color),
                _ => None,
            })
            .expect("service label");
        colors.push(color);
    }
    assert!(u16::from(colors[0].0) + u16::from(colors[0].1) + u16::from(colors[0].2) < 384);
    assert!(u16::from(colors[1].0) + u16::from(colors[1].1) + u16::from(colors[1].2) > 384);
    let flow = Editor::new("flowchart TD\n A-->B\n");
    assert!(!SourceCache::new()
        .source(flow.engine(), &ApproxMeasurer)
        .adaptive_labels());
}
