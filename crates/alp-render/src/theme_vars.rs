//! Turns Mermaid theme variables (`mainBkg`, `lineColor`, `cScale0` ...) into a [`Theme`].
//!
//! The variables of `neo`, `neo-dark`, `redux`, `redux-dark` and `redux-dark-color` come from
//! [`crate::theme_tables`] (printed by mermaid 12.3.0); `base` derives them from its seeds in
//! [`crate::theme_base`]. In both cases `themeVariables` of the diagram config win.

use crate::mermaid_theme::{
    is_dark, journey_colors, parse_color, rgb, GanttColors, GitColors, QuadrantColors,
    SequenceColors, Theme, KANBAN_FIXED, PACKET_FIXED,
};
use crate::theme_base::{BaseVars, UserVars};
use crate::theme_tables;
use crate::Color;

const BLACK: Color = Color(0, 0, 0, 255);

/// Edge label backgrounds are drawn translucent like Mermaid's `.labelBkg`.
const LABEL_ALPHA: u8 = 204;

/// A variable lookup: `Some` when the theme defines the variable.
pub type Lookup<'a> = &'a dyn Fn(&str) -> Option<Color>;

/// The colour of `themeVariables.<k>` when the diagram sets it.
fn user_color(user: UserVars<'_>, k: &str) -> Option<Color> {
    user(k).and_then(|v| parse_color(&v))
}

/// The theme `name` when it is one of the table-driven themes or `base`.
pub fn from_name(name: &str, user: UserVars<'_>) -> Option<Theme> {
    if name == "base" {
        let b = BaseVars::new(user);
        return Some(build(&|k| b.get(k), b.background_is_dark()));
    }
    let table = theme_tables::table(name)?;
    let lookup = |k: &str| {
        user_color(user, k).or_else(|| {
            table
                .iter()
                .find(|(n, _)| *n == k)
                .and_then(|(_, v)| parse_color(v))
        })
    };
    let dark = lookup("background").is_some_and(is_dark);
    let mut t = build(&lookup, dark);
    if let Some(a) = theme_tables::border_colors(name) {
        t.border_color_array = Some(a);
    }
    Some(t)
}

/// Patches the fields the diagram's own `themeVariables` name onto an already built theme. Used
/// for the hand-written themes (`default`, `dark`, `forest`, `neutral`, `redux-color`), whose
/// tables are not derived from variables.
pub fn overlay(t: &mut Theme, user: UserVars<'_>) {
    let u = |k: &str| user_color(user, k);
    let set = |slot: &mut Color, k: &str| {
        if let Some(c) = u(k) {
            *slot = c;
        }
    };
    set(&mut t.node_fill, "mainBkg");
    set(&mut t.node_stroke, "nodeBorder");
    set(&mut t.line, "lineColor");
    set(&mut t.cluster_fill, "clusterBkg");
    set(&mut t.cluster_stroke, "clusterBorder");
    set(&mut t.label_bg, "edgeLabelBackground");
    set(&mut t.primary, "primaryColor");
    set(&mut t.secondary, "secondaryColor");
    set(&mut t.tertiary, "tertiaryColor");
    set(&mut t.title, "titleColor");
    set(&mut t.primary_text, "primaryTextColor");
    set(&mut t.background, "background");
    set(&mut t.note_fill, "noteBkgColor");
    set(&mut t.note_stroke, "noteBorderColor");
    set(&mut t.note_text, "noteTextColor");
    if let Some(c) = u("nodeTextColor").or_else(|| u("textColor")) {
        t.text = c;
    }
    for i in 0..4 {
        set(&mut t.quadrant.fill[i], &format!("quadrant{}Fill", i + 1));
        set(
            &mut t.quadrant.text[i],
            &format!("quadrant{}TextFill", i + 1),
        );
    }
    let q = &mut t.quadrant;
    set(&mut q.point_fill, "quadrantPointFill");
    set(&mut q.point_text, "quadrantPointTextFill");
    set(&mut q.x_axis_text, "quadrantXAxisTextFill");
    set(&mut q.y_axis_text, "quadrantYAxisTextFill");
    set(&mut q.internal_border, "quadrantInternalBorderStrokeFill");
    set(&mut q.external_border, "quadrantExternalBorderStrokeFill");
    set(&mut q.title, "quadrantTitleFill");
    for (i, slot) in t.c_scale.iter_mut().enumerate() {
        set(slot, &format!("cScale{i}"));
    }
}

/// Maps variables onto a [`Theme`]. Variables a theme does not define fall back to Mermaid's
/// base-theme defaults (the Event Modeling and swimlane colours).
pub fn build(get: Lookup<'_>, dark: bool) -> Theme {
    let c = |k: &str| get(k).unwrap_or(BLACK);
    let o = |k: &str, d: Color| get(k).unwrap_or(d);
    let arr12 = |p: &str| std::array::from_fn(|i| c(&format!("{p}{i}")));
    let arr8 = |p: &str| std::array::from_fn(|i| c(&format!("{p}{i}")));
    let label_bg = {
        let l = c("edgeLabelBackground");
        Color(l.0, l.1, l.2, l.3.min(LABEL_ALPHA))
    };
    let line = c("lineColor");
    Theme {
        node_fill: c("mainBkg"),
        node_stroke: c("nodeBorder"),
        text: o("nodeTextColor", c("textColor")),
        line,
        cluster_fill: c("clusterBkg"),
        cluster_stroke: c("clusterBorder"),
        label_bg,
        stroke_width: 1.0,
        edge_width: 2.0,
        primary: c("primaryColor"),
        secondary: c("secondaryColor"),
        tertiary: c("tertiaryColor"),
        title: c("titleColor"),
        primary_text: c("primaryTextColor"),
        note_fill: c("noteBkgColor"),
        note_stroke: c("noteBorderColor"),
        note_text: c("noteTextColor"),
        row_odd: c("attributeBackgroundColorOdd"),
        row_even: c("attributeBackgroundColorEven"),
        special_state: c("specialStateColor"),
        inner_end: c("innerEndBackground"),
        composite_bg: c("compositeBackground"),
        composite_title_bg: c("compositeTitleBackground"),
        actor_fill: o("usecaseActorBkg", c("mainBkg")),
        actor_stroke: o("usecaseActorBorder", c("actorBorder")),
        usecase_fill: o("usecaseBkg", c("mainBkg")),
        usecase_stroke: o("usecaseBorder", c("nodeBorder")),
        boundary_fill: o("usecaseBoundaryBkg", c("clusterBkg")),
        boundary_stroke: o("usecaseBoundaryBorder", c("clusterBorder")),
        include_line: o("usecaseIncludeLine", line),
        extend_line: o("usecaseExtendLine", line),
        requirement_bg: c("requirementBackground"),
        requirement_border: c("requirementBorderColor"),
        relation: c("relationColor"),
        flow_container_stroke: c("flowContainerStroke"),
        lane_fill_odd: o("emSwimlaneBackgroundOdd", rgb(0xfafafa)),
        lane_fill_even: c("background"),
        lane_stroke: o("emSwimlaneBackgroundStroke", rgb(0xf0f0f0)),
        em_ui_fill: o("emUiFill", rgb(0xffffff)),
        em_ui_stroke: o("emUiStroke", rgb(0xdbdada)),
        em_processor_fill: o("emProcessorFill", rgb(0xedb3f6)),
        em_processor_stroke: o("emProcessorStroke", rgb(0xb88cbf)),
        em_read_model_fill: o("emReadModelFill", rgb(0xd3f1a2)),
        em_read_model_stroke: o("emReadModelStroke", rgb(0xa3b732)),
        em_command_fill: o("emCommandFill", rgb(0xbcd6fe)),
        em_command_stroke: o("emCommandStroke", rgb(0x679ac3)),
        em_event_fill: o("emEventFill", rgb(0xffb778)),
        em_event_stroke: o("emEventStroke", rgb(0xc19a0f)),
        background: c("background"),
        dark_mode: dark,
        sequence: SequenceColors {
            actor_bkg: c("actorBkg"),
            actor_border: c("actorBorder"),
            actor_text: c("actorTextColor"),
            actor_line: c("actorLineColor"),
            signal: c("signalColor"),
            signal_text: c("signalTextColor"),
            label_box_bkg: c("labelBoxBkgColor"),
            label_box_border: c("labelBoxBorderColor"),
            label_text: c("labelTextColor"),
            loop_text: c("loopTextColor"),
            activation_bkg: c("activationBkgColor"),
            activation_border: c("activationBorderColor"),
            sequence_number: c("sequenceNumberColor"),
        },
        gantt: GanttColors {
            section_bkg: c("sectionBkgColor"),
            section_bkg2: c("sectionBkgColor2"),
            alt_section_bkg: c("altSectionBkgColor"),
            exclude_bkg: c("excludeBkgColor"),
            grid: c("gridColor"),
            today_line: c("todayLineColor"),
            vert_line: c("vertLineColor"),
            task_bkg: c("taskBkgColor"),
            task_border: c("taskBorderColor"),
            task_text: c("taskTextColor"),
            task_text_light: c("taskTextLightColor"),
            task_text_dark: c("taskTextDarkColor"),
            task_text_outside: c("taskTextOutsideColor"),
            task_text_clickable: c("taskTextClickableColor"),
            active_bkg: c("activeTaskBkgColor"),
            active_border: c("activeTaskBorderColor"),
            done_bkg: c("doneTaskBkgColor"),
            done_border: c("doneTaskBorderColor"),
            crit_bkg: c("critBkgColor"),
            crit_border: c("critBorderColor"),
        },
        git: GitColors {
            branch: arr8("git"),
            branch_inv: arr8("gitInv"),
            branch_label: arr8("gitBranchLabel"),
            commit_label: c("commitLabelColor"),
            commit_label_bg: c("commitLabelBackground"),
            tag_label: c("tagLabelColor"),
            tag_label_bg: c("tagLabelBackground"),
            tag_label_border: c("tagLabelBorder"),
            commit_line: o("commitLineColor", line),
        },
        journey: journey_colors(arr8("fillType")),
        kanban: KANBAN_FIXED,
        packet: PACKET_FIXED,
        quadrant: QuadrantColors {
            fill: std::array::from_fn(|i| c(&format!("quadrant{}Fill", i + 1))),
            text: std::array::from_fn(|i| c(&format!("quadrant{}TextFill", i + 1))),
            point_fill: o("quadrantPointFill", c("quadrantPointTextFill")),
            point_text: c("quadrantPointTextFill"),
            x_axis_text: c("quadrantXAxisTextFill"),
            y_axis_text: c("quadrantYAxisTextFill"),
            internal_border: c("quadrantInternalBorderStrokeFill"),
            external_border: c("quadrantExternalBorderStrokeFill"),
            title: c("quadrantTitleFill"),
        },
        c_scale: arr12("cScale"),
        c_scale_label: arr12("cScaleLabel"),
        c_scale_inv: arr12("cScaleInv"),
        border_color_array: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Variables `build` may do without (it has a fallback for each).
    const OPTIONAL: &[&str] = &[
        "nodeTextColor",
        "usecaseActorBkg",
        "usecaseActorBorder",
        "usecaseBkg",
        "usecaseBorder",
        "usecaseBoundaryBkg",
        "usecaseBoundaryBorder",
        "usecaseIncludeLine",
        "usecaseExtendLine",
        "commitLineColor",
        "quadrantPointFill",
    ];

    #[test]
    fn tables_define_every_required_variable() {
        for name in [
            "neo",
            "neo-dark",
            "redux",
            "redux-dark",
            "redux-dark-color",
            "base",
        ] {
            let missing = RefCell::new(Vec::new());
            let none = |_: &str| None;
            let base = BaseVars::new(&none);
            let table = theme_tables::table(name);
            let lookup = |k: &str| {
                let v = match table {
                    Some(t) => t
                        .iter()
                        .find(|(n, _)| *n == k)
                        .and_then(|(_, v)| parse_color(v)),
                    None => base.get(k),
                };
                if v.is_none() && !OPTIONAL.contains(&k) && !k.starts_with("em") {
                    missing.borrow_mut().push(k.to_string());
                }
                v
            };
            build(&lookup, false);
            let missing = missing.into_inner();
            assert!(missing.is_empty(), "{name}: {missing:?}");
        }
    }

    #[test]
    fn user_variables_beat_the_table() {
        let user = |k: &str| (k == "mainBkg").then(|| "#010203".to_string());
        let t = from_name("neo", &user).expect("neo is table driven");
        assert_eq!(t.node_fill, Color(1, 2, 3, 255));
        assert!(from_name("default", &user).is_none());
    }
}
