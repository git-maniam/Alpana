//! The GitGraph scene (`DiagramKind::build_scene`): lanes with a branch label, the lines that
//! join a commit to its parents, and the dots in Mermaid's own looks (a ring for a merge, a square
//! for a highlight, a cross for a reverse), with id labels and tags. Colours come only from
//! `alp_render::mermaid_theme`; the branch colours cycle through `git0`..`git7` by lane position.

use super::layout::{Frame, DOT};
use super::model::{Dir, GitGraph};
use super::replay::CommitKind;
use alp_core::layout::{Geometry, SceneContext};
use alp_core::ElementId;
use alp_render::mermaid_theme as mt;
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Point, Rect, Shape};

const LABEL_SIZE: f64 = 11.0;
const TAG_SIZE: f64 = 10.0;
const LINK_WIDTH: f64 = 4.0;

fn flag(cx: &SceneContext<'_>, key: &str) -> bool {
    cx.config
        .get(&[key])
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true)
}

fn fill_path(p: BezPath, fill: Color, stroke: Option<Stroke>) -> Prim {
    Prim::Path {
        path: p,
        fill: Some(fill),
        stroke,
    }
}

fn line_path(points: &[Point]) -> BezPath {
    let mut p = BezPath::new();
    for (i, pt) in points.iter().enumerate() {
        if i == 0 {
            p.move_to(*pt);
        } else {
            p.line_to(*pt);
        }
    }
    p
}

fn ring(color: Color, width: f64) -> Option<Stroke> {
    Some(Stroke {
        color,
        width,
        dash: None,
    })
}

fn text(center: Point, s: &str, size: f64, color: Color, bold: bool) -> Prim {
    Prim::Text {
        center,
        text: s.to_owned(),
        size,
        color,
        bold,
    }
}

/// The path of a link between two dot centres: along the lane of the parent first or across
/// first, as `across_first` says.
fn link(fr: &Frame, a: Point, b: Point, across_first: bool) -> Vec<Point> {
    let (aa, ac) = fr.coords(a);
    let (ba, bc) = fr.coords(b);
    if (ac - bc).abs() < 0.5 {
        return vec![a, b];
    }
    let corner = if across_first {
        fr.point(aa, bc)
    } else {
        fr.point(ba, ac)
    };
    vec![a, corner, b]
}

/// Build the scene of `m` at `g` (rectangles in `cx.preview` override `g`).
pub fn build_scene(m: &GitGraph, g: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let theme = mt::theme_for(cx.config.theme(), cx.config.look());
    let git = theme.git;
    let fr = Frame::new(m);
    let visible = |id: ElementId| cx.visible.is_none_or(|v| v.contains(&id));
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| g.rects.get(&id)).copied();
    let full = cx.lod == Lod::Full;
    let show_branches = flag(cx, "showBranches");
    let show_labels = flag(cx, "showCommitLabel");
    let mut scene = Scene::new();
    let rp = &m.rp;

    // Lanes: a faint band, the guide line, the branch label.
    for (lane, l) in rp.lanes.iter().enumerate() {
        let id = m.lane_eid(lane);
        let (Some(r), true) = (rect_of(id), visible(id)) else {
            continue;
        };
        let p = rp.lane_pos(lane);
        let (band, c) = (
            if p.is_multiple_of(2) { theme.lane_fill_even } else { theme.lane_fill_odd },
            p % 8,
        );
        scene.push(fill_path(
            r.to_path(0.1),
            band,
            ring(theme.lane_stroke, 1.0),
        ));
        if !show_branches {
            continue;
        }
        let (a0, a1) = (fr.head, fr.along_len() - 8.0);
        let mid = (p as f64 + 0.5) * fr.lane;
        scene.push(Prim::Path {
            path: line_path(&[fr.point(a0, mid), fr.point(a1, mid)]),
            fill: None,
            stroke: Some(Stroke {
                color: git.branch[c],
                width: 1.5,
                dash: Some((3.0, 4.0)),
            }),
        });
        let centre = fr.point(fr.head / 2.0, mid);
        let (w, h) = match fr.dir {
            Dir::Lr => (fr.head - 20.0, 26.0),
            Dir::Tb | Dir::Bt => (fr.lane - 24.0, 26.0),
        };
        let pill = Rect::from_center_size(centre, (w, h));
        scene.push(fill_path(
            kurbo::RoundedRect::from_rect(pill, 6.0).to_path(0.1),
            git.branch[c],
            None,
        ));
        if full {
            scene.push(Prim::Group {
                clip: Some(pill),
                children: vec![text(centre, &l.name, 13.0, git.branch_label[c], true)],
            });
        }
    }

    // Links from every dot to its parents.
    for (i, c) in rp.commits.iter().enumerate() {
        let id = m.commit_eid(i);
        let Some(r) = rect_of(id) else { continue };
        for (k, parent) in c.parents.iter().enumerate() {
            let pid = m.commit_eid(*parent);
            let Some(pr) = rect_of(pid) else { continue };
            if !visible(id) && !visible(pid) {
                continue;
            }
            let pc = &rp.commits[*parent];
            let across_first = k == 0 && pc.lane != c.lane;
            let colour_lane = if k == 0 { c.lane } else { pc.lane };
            let col = git.branch[rp.lane_pos(colour_lane) % 8];
            scene.push(Prim::Path {
                path: line_path(&link(&fr, pr.center(), r.center(), across_first)),
                fill: None,
                stroke: Some(Stroke {
                    color: col,
                    width: LINK_WIDTH,
                    dash: None,
                }),
            });
        }
    }

    // Dots, labels and tags.
    for (i, c) in rp.commits.iter().enumerate() {
        let id = m.commit_eid(i);
        let (Some(r), true) = (rect_of(id), visible(id)) else {
            continue;
        };
        let ci = rp.lane_pos(c.lane) % 8;
        let (main, inv) = (git.branch[ci], git.branch_inv[ci]);
        let ctr = r.center();
        match c.kind {
            CommitKind::Normal => {
                scene.push(fill_path(Circle::new(ctr, DOT / 2.0).to_path(0.1), main, ring(inv, 1.5)));
            }
            CommitKind::Highlight => {
                let outer = Rect::from_center_size(ctr, (DOT + 4.0, DOT + 4.0));
                scene.push(fill_path(outer.to_path(0.1), inv, ring(main, 1.5)));
                scene.push(fill_path(
                    Rect::from_center_size(ctr, (DOT - 6.0, DOT - 6.0)).to_path(0.1),
                    main,
                    None,
                ));
            }
            CommitKind::Reverse => {
                scene.push(fill_path(Circle::new(ctr, DOT / 2.0).to_path(0.1), main, ring(inv, 2.5)));
                let d = 4.0;
                for (a, b) in [(-d, -d), (-d, d)] {
                    scene.push(Prim::Path {
                        path: line_path(&[ctr + (a, b).into_vec(), ctr - (a, b).into_vec()]),
                        fill: None,
                        stroke: ring(inv, 2.0),
                    });
                }
            }
            CommitKind::Merge => {
                scene.push(fill_path(Circle::new(ctr, DOT / 2.0 - 1.0).to_path(0.1), main, ring(inv, 1.5)));
                scene.push(fill_path(Circle::new(ctr, 4.5).to_path(0.1), inv, None));
            }
            CommitKind::CherryPick => {
                scene.push(fill_path(Circle::new(ctr, DOT / 2.0).to_path(0.1), main, ring(inv, 1.5)));
                for dx in [-3.0, 3.0] {
                    scene.push(fill_path(
                        Circle::new(ctr + (dx, -2.5).into_vec(), 1.8).to_path(0.1),
                        theme.background,
                        None,
                    ));
                }
                scene.push(Prim::Path {
                    path: line_path(&[ctr + (-3.0, -1.0).into_vec(), ctr + (0.0, 3.5).into_vec(), ctr + (3.0, -1.0).into_vec()]),
                    fill: None,
                    stroke: ring(theme.background, 1.2),
                });
            }
        }
        if !full {
            continue;
        }
        let st = &m.stmts[c.stmt];
        let cmd = st.cmd();
        // Label: the id, away from the lane axis.
        let along_dir = match fr.dir {
            Dir::Lr => (0.0, 1.0),
            Dir::Tb | Dir::Bt => (1.0, 0.0),
        };
        if show_labels && c.explicit && c.kind != CommitKind::CherryPick {
            let sz = cx.measurer.measure(&c.key, LABEL_SIZE, false);
            let off = if along_dir.1 > 0.0 { DOT / 2.0 + 4.0 + sz.height / 2.0 } else { DOT / 2.0 + 6.0 + sz.width / 2.0 };
            let at = ctr + (along_dir.0 * off, along_dir.1 * off).into_vec();
            let bg = Rect::from_center_size(at, (sz.width + 6.0, sz.height + 2.0));
            scene.push(fill_path(bg.to_path(0.1), git.commit_label_bg, None));
            scene.push(text(at, &c.key, LABEL_SIZE, git.commit_label, false));
        }
        let mut tags: Vec<String> = cmd
            .map(|c| c.all("tag").iter().map(|t| (*t).to_owned()).collect())
            .unwrap_or_default();
        if tags.is_empty() && c.kind == CommitKind::CherryPick {
            let src = cmd.and_then(|c| c.get("id")).unwrap_or("");
            let parent = cmd.and_then(|c| c.get("parent")).filter(|p| !p.is_empty());
            tags.push(match parent {
                Some(p) => format!("cherry-pick:{src}|parent:{p}"),
                None => format!("cherry-pick:{src}"),
            });
        }
        for (k, t) in tags.iter().enumerate() {
            let sz = cx.measurer.measure(t, TAG_SIZE, false);
            let step = k as f64 * (sz.height + 8.0);
            let at = if along_dir.1 > 0.0 {
                ctr + (0.0, -(DOT / 2.0 + 12.0 + step)).into_vec()
            } else {
                ctr + (-(DOT / 2.0 + 10.0 + sz.width / 2.0 + step), 0.0).into_vec()
            };
            let pill = Rect::from_center_size(at, (sz.width + 10.0, sz.height + 4.0));
            scene.push(fill_path(pill.to_path(0.1), git.tag_label_bg, ring(git.tag_label_border, 1.0)));
            scene.push(text(at, t, TAG_SIZE, git.tag_label, false));
        }
    }
    scene
}

/// `(f64, f64)` as a vector.
trait IntoVec {
    fn into_vec(self) -> kurbo::Vec2;
}

impl IntoVec for (f64, f64) {
    fn into_vec(self) -> kurbo::Vec2 {
        kurbo::Vec2::new(self.0, self.1)
    }
}
