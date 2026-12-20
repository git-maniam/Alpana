//! Applying [`ModelCommand`]s to [`QuadrantChart`].

use super::model::{nk, AxisDef, Located, PointDef, QuadrantChart, QuadrantLabel, TitleDef};
use alp_core::model::{ModelCommand, ModelError, PropKey, PropValue};
use alp_core::ElementId;

/// Applies `cmd` to `m` in place.
pub fn apply(m: &mut QuadrantChart, cmd: &ModelCommand) -> Result<(), ModelError> {
    apply_mut(m, cmd)
}

fn apply_mut(m: &mut QuadrantChart, cmd: &ModelCommand) -> Result<(), ModelError> {
    match cmd {
        ModelCommand::AddElement {
            kind,
            id_hint,
            props,
            ..
        } => match kind.0.as_str() {
            nk::POINT => {
                let name = prop_str(props, "label")
                    .or_else(|| id_hint.clone())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| next_point_name(m));
                let x = prop_num(props, "x").unwrap_or(0.5).clamp(0.0, 1.0);
                let y = prop_num(props, "y").unwrap_or(0.5).clamp(0.0, 1.0);
                let radius = prop_num(props, "radius").filter(|r| *r > 0.0);
                let color = prop_str(props, "color").filter(|s| !s.is_empty());
                let stroke_color = prop_str(props, "stroke_color").filter(|s| !s.is_empty());
                let stroke_width = prop_str(props, "stroke_width").filter(|s| !s.is_empty());
                let class_name = prop_str(props, "class").filter(|s| !s.is_empty());
                let id = m.alloc_id();
                m.points.push(PointDef {
                    id,
                    name,
                    quoted: false,
                    class_name,
                    x,
                    y,
                    radius,
                    color,
                    stroke_color,
                    stroke_width,
                    stmt_span: 0..0,
                    name_span: 0..0,
                    coords_span: 0..0,
                    style_span: None,
                });
                Ok(())
            }
            nk::TITLE => {
                let text = prop_str(props, "label")
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "Quadrant Chart".to_owned());
                if let Some(t) = &mut m.title {
                    t.text = text;
                } else {
                    let id = m.alloc_id();
                    m.title = Some(TitleDef {
                        text,
                        id,
                        stmt_span: 0..0,
                        text_span: 0..0,
                    });
                }
                Ok(())
            }
            nk::AXIS_LABEL => {
                let axis = prop_str(props, "axis").unwrap_or_else(|| "x".to_owned());
                if axis == "y" {
                    let id1 = m.alloc_id();
                    let id2 = m.alloc_id();
                    if let Some(ay) = &mut m.y_axis {
                        if ay.second.is_none() {
                            ay.second = Some("High".to_owned());
                            ay.second_id = Some(id2);
                            Ok(())
                        } else {
                            Err(ModelError::Invalid(
                                "Y-Axis labels already exist. Double-click a label to edit it."
                                    .to_owned(),
                            ))
                        }
                    } else {
                        m.y_axis = Some(AxisDef {
                            first: "Low".to_owned(),
                            second: Some("High".to_owned()),
                            first_id: id1,
                            second_id: Some(id2),
                            stmt_span: 0..0,
                            first_span: 0..0,
                            second_span: None,
                        });
                        Ok(())
                    }
                } else {
                    let id1 = m.alloc_id();
                    let id2 = m.alloc_id();
                    if let Some(ax) = &mut m.x_axis {
                        if ax.second.is_none() {
                            ax.second = Some("High".to_owned());
                            ax.second_id = Some(id2);
                            Ok(())
                        } else {
                            Err(ModelError::Invalid(
                                "X-Axis labels already exist. Double-click a label to edit it."
                                    .to_owned(),
                            ))
                        }
                    } else {
                        m.x_axis = Some(AxisDef {
                            first: "Low".to_owned(),
                            second: Some("High".to_owned()),
                            first_id: id1,
                            second_id: Some(id2),
                            stmt_span: 0..0,
                            first_span: 0..0,
                            second_span: None,
                        });
                        Ok(())
                    }
                }
            }
            nk::QUADRANT_LABEL => {
                let q_num = prop_int(props, "quadrant").unwrap_or(1).clamp(1, 4) as usize;
                let idx = q_num - 1;
                let text = prop_str(props, "label")
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("Quadrant {q_num}"));
                if let Some(ql) = &mut m.quadrants[idx] {
                    ql.text = text;
                } else {
                    let id = m.alloc_id();
                    m.quadrants[idx] = Some(QuadrantLabel {
                        index: q_num,
                        text,
                        id,
                        stmt_span: 0..0,
                        text_span: 0..0,
                    });
                }
                Ok(())
            }
            "grid" => {
                if m.x_axis.is_some() && m.y_axis.is_some() && m.quadrants.iter().all(Option::is_some) {
                    return Err(ModelError::Invalid(
                        "The axes and all four quadrant labels already exist. Double-click a label to edit it."
                            .into(),
                    ));
                }
                if m.x_axis.is_none() {
                    let id1 = m.alloc_id();
                    let id2 = m.alloc_id();
                    m.x_axis = Some(AxisDef {
                        first: "Low".to_owned(),
                        second: Some("High".to_owned()),
                        first_id: id1,
                        second_id: Some(id2),
                        stmt_span: 0..0,
                        first_span: 0..0,
                        second_span: None,
                    });
                }
                if m.y_axis.is_none() {
                    let id1 = m.alloc_id();
                    let id2 = m.alloc_id();
                    m.y_axis = Some(AxisDef {
                        first: "Low".to_owned(),
                        second: Some("High".to_owned()),
                        first_id: id1,
                        second_id: Some(id2),
                        stmt_span: 0..0,
                        first_span: 0..0,
                        second_span: None,
                    });
                }
                let defaults = ["Quadrant 1", "Quadrant 2", "Quadrant 3", "Quadrant 4"];
                for (i, label) in defaults.iter().enumerate() {
                    if m.quadrants[i].is_none() {
                        let id = m.alloc_id();
                        m.quadrants[i] = Some(QuadrantLabel {
                            index: i + 1,
                            text: (*label).to_owned(),
                            id,
                            stmt_span: 0..0,
                            text_span: 0..0,
                        });
                    }
                }
                Ok(())
            }
            other => Err(ModelError::Invalid(format!(
                "unsupported element kind `{other}`"
            ))),
        },

        ModelCommand::RemoveElements { ids, .. } => {
            for &id in ids {
                match m.locate(id) {
                    Some(Located::Title) => m.title = None,
                    Some(Located::XFirst) => {
                        if let Some(ax) = &mut m.x_axis {
                            if let Some(sec) = ax.second.take() {
                                ax.first = sec;
                                ax.first_id = ax.second_id.take().unwrap_or(ax.first_id);
                            } else {
                                m.x_axis = None;
                            }
                        }
                    }
                    Some(Located::XSecond) => {
                        if let Some(ax) = &mut m.x_axis {
                            ax.second = None;
                            ax.second_id = None;
                        }
                    }
                    Some(Located::YFirst) => {
                        if let Some(ay) = &mut m.y_axis {
                            if let Some(sec) = ay.second.take() {
                                ay.first = sec;
                                ay.first_id = ay.second_id.take().unwrap_or(ay.first_id);
                            } else {
                                m.y_axis = None;
                            }
                        }
                    }
                    Some(Located::YSecond) => {
                        if let Some(ay) = &mut m.y_axis {
                            ay.second = None;
                            ay.second_id = None;
                        }
                    }
                    Some(Located::Quadrant(i)) => m.quadrants[i] = None,
                    Some(Located::Point(idx)) => {
                        m.points.remove(idx);
                    }
                    None => {}
                }
            }
            Ok(())
        }

        ModelCommand::SetProperty { ids, key, value } => {
            for &id in ids {
                set_prop(m, id, key, value)?;
            }
            Ok(())
        }

        ModelCommand::SetDiagramProperty { key, value } => set_diagram_prop(m, key, value),

        ModelCommand::Batch(cmds) => {
            for c in cmds {
                apply_mut(m, c)?;
            }
            Ok(())
        }

        _ => Err(ModelError::Unsupported),
    }
}

/// The text of a label: one line, and no `%%` (Mermaid reads the rest of the line as a comment).
fn label_text(value: &PropValue) -> Result<String, ModelError> {
    let s = value.as_str().unwrap_or("").trim().to_owned();
    if s.contains(['\n', '\r']) || s.contains("%%") {
        return Err(ModelError::Invalid(
            "A quadrant label must be one line and cannot contain `%%`.".to_owned(),
        ));
    }
    Ok(s)
}

fn set_prop(
    m: &mut QuadrantChart,
    id: ElementId,
    key: &str,
    value: &PropValue,
) -> Result<(), ModelError> {
    let Some(loc) = m.locate(id) else {
        return Err(ModelError::UnknownElement);
    };
    match loc {
        Located::Title => {
            if key == "label" {
                let s = label_text(value)?;
                if let Some(t) = &mut m.title {
                    t.text = s;
                }
                Ok(())
            } else {
                Err(ModelError::Invalid(format!("unknown title property `{key}`")))
            }
        }
        Located::XFirst => {
            if key == "label" {
                let s = label_text(value)?;
                if let Some(ax) = &mut m.x_axis {
                    ax.first = s;
                }
                Ok(())
            } else {
                Err(ModelError::Invalid(format!("unknown axis property `{key}`")))
            }
        }
        Located::XSecond => {
            if key == "label" {
                let s = label_text(value)?;
                if let Some(ax) = &mut m.x_axis {
                    ax.second = Some(s);
                }
                Ok(())
            } else {
                Err(ModelError::Invalid(format!("unknown axis property `{key}`")))
            }
        }
        Located::YFirst => {
            if key == "label" {
                let s = label_text(value)?;
                if let Some(ay) = &mut m.y_axis {
                    ay.first = s;
                }
                Ok(())
            } else {
                Err(ModelError::Invalid(format!("unknown axis property `{key}`")))
            }
        }
        Located::YSecond => {
            if key == "label" {
                let s = label_text(value)?;
                if let Some(ay) = &mut m.y_axis {
                    ay.second = Some(s);
                }
                Ok(())
            } else {
                Err(ModelError::Invalid(format!("unknown axis property `{key}`")))
            }
        }
        Located::Quadrant(i) => {
            if key == "label" {
                let s = label_text(value)?;
                if let Some(q) = &mut m.quadrants[i] {
                    q.text = s;
                }
                Ok(())
            } else {
                Err(ModelError::Invalid(format!("unknown quadrant property `{key}`")))
            }
        }
        Located::Point(idx) => {
            let p = &mut m.points[idx];
            match key {
                "label" => {
                    let s = value.as_str().unwrap_or("").trim();
                    if s.is_empty() {
                        return Err(ModelError::Invalid("Point name cannot be empty.".to_owned()));
                    }
                    p.name = s.to_owned();
                    Ok(())
                }
                "x" => {
                    let v = parse_num(value)
                        .ok_or_else(|| ModelError::Invalid("X must be a number.".to_owned()))?;
                    if !(0.0..=1.0).contains(&v) || !v.is_finite() {
                        return Err(ModelError::Invalid(
                            "X must be between 0.0 and 1.0.".to_owned(),
                        ));
                    }
                    p.x = v;
                    Ok(())
                }
                "y" => {
                    let v = parse_num(value)
                        .ok_or_else(|| ModelError::Invalid("Y must be a number.".to_owned()))?;
                    if !(0.0..=1.0).contains(&v) || !v.is_finite() {
                        return Err(ModelError::Invalid(
                            "Y must be between 0.0 and 1.0.".to_owned(),
                        ));
                    }
                    p.y = v;
                    Ok(())
                }
                "radius" => {
                    match value {
                        PropValue::None => p.radius = None,
                        _ => {
                            let r = parse_num(value).ok_or_else(|| {
                                ModelError::Invalid("Radius must be a number.".to_owned())
                            })?;
                            if !r.is_finite() || r < 1.0 || r > 100.0 {
                                return Err(ModelError::Invalid(
                                    "Radius must be between 1 and 100.".to_owned(),
                                ));
                            }
                            p.radius = Some(r);
                        }
                    }
                    Ok(())
                }
                "color" => {
                    p.color = opt_nonempty_str(value);
                    Ok(())
                }
                "stroke_color" => {
                    p.stroke_color = opt_nonempty_str(value);
                    Ok(())
                }
                "stroke_width" => {
                    p.stroke_width = opt_nonempty_str(value);
                    Ok(())
                }
                "class" => {
                    p.class_name = opt_nonempty_str(value);
                    Ok(())
                }
                _ => Err(ModelError::Invalid(format!("unknown point property `{key}`"))),
            }
        }
    }
}

fn set_diagram_prop(
    m: &mut QuadrantChart,
    key: &str,
    value: &PropValue,
) -> Result<(), ModelError> {
    let s = label_text(value)?;
    match key {
        "title" => {
            if s.is_empty() {
                m.title = None;
            } else if let Some(t) = &mut m.title {
                t.text = s;
            } else {
                let id = m.alloc_id();
                m.title = Some(TitleDef {
                    text: s,
                    id,
                    stmt_span: 0..0,
                    text_span: 0..0,
                });
            }
            Ok(())
        }
        "x_axis_left" => {
            if let Some(ax) = &mut m.x_axis {
                ax.first = s;
            } else if !s.is_empty() {
                let id = m.alloc_id();
                m.x_axis = Some(AxisDef {
                    first: s,
                    second: None,
                    first_id: id,
                    second_id: None,
                    stmt_span: 0..0,
                    first_span: 0..0,
                    second_span: None,
                });
            }
            Ok(())
        }
        "x_axis_right" => {
            let new_id1 = m.alloc_id();
            let new_id2 = m.alloc_id();
            if let Some(ax) = &mut m.x_axis {
                if s.is_empty() {
                    ax.second = None;
                    ax.second_id = None;
                } else {
                    ax.second = Some(s);
                    if ax.second_id.is_none() {
                        ax.second_id = Some(new_id2);
                    }
                }
            } else if !s.is_empty() {
                m.x_axis = Some(AxisDef {
                    first: "Low".to_owned(),
                    second: Some(s),
                    first_id: new_id1,
                    second_id: Some(new_id2),
                    stmt_span: 0..0,
                    first_span: 0..0,
                    second_span: None,
                });
            }
            Ok(())
        }
        "y_axis_bottom" => {
            if let Some(ay) = &mut m.y_axis {
                ay.first = s;
            } else if !s.is_empty() {
                let id = m.alloc_id();
                m.y_axis = Some(AxisDef {
                    first: s,
                    second: None,
                    first_id: id,
                    second_id: None,
                    stmt_span: 0..0,
                    first_span: 0..0,
                    second_span: None,
                });
            }
            Ok(())
        }
        "y_axis_top" => {
            let new_id1 = m.alloc_id();
            let new_id2 = m.alloc_id();
            if let Some(ay) = &mut m.y_axis {
                if s.is_empty() {
                    ay.second = None;
                    ay.second_id = None;
                } else {
                    ay.second = Some(s);
                    if ay.second_id.is_none() {
                        ay.second_id = Some(new_id2);
                    }
                }
            } else if !s.is_empty() {
                m.y_axis = Some(AxisDef {
                    first: "Low".to_owned(),
                    second: Some(s),
                    first_id: new_id1,
                    second_id: Some(new_id2),
                    stmt_span: 0..0,
                    first_span: 0..0,
                    second_span: None,
                });
            }
            Ok(())
        }
        "quadrant_1" | "quadrant_2" | "quadrant_3" | "quadrant_4" => {
            let idx = key
                .strip_prefix("quadrant_")
                .and_then(|d| d.parse::<usize>().ok())
                .unwrap_or(1)
                - 1;
            if s.is_empty() {
                m.quadrants[idx] = None;
            } else if let Some(ql) = &mut m.quadrants[idx] {
                ql.text = s;
            } else {
                let id = m.alloc_id();
                m.quadrants[idx] = Some(QuadrantLabel {
                    index: idx + 1,
                    text: s,
                    id,
                    stmt_span: 0..0,
                    text_span: 0..0,
                });
            }
            Ok(())
        }
        _ => Err(ModelError::Invalid(format!("unknown diagram property `{key}`"))),
    }
}

fn next_point_name(m: &QuadrantChart) -> String {
    let mut n = m.points.len() + 1;
    loop {
        let candidate = format!("Item {n}");
        if !m.points.iter().any(|p| p.name == candidate) {
            return candidate;
        }
        n += 1;
    }
}

fn prop_str(props: &[(PropKey, PropValue)], key: &str) -> Option<String> {
    props
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.as_str().map(str::to_owned))
}

fn prop_num(props: &[(PropKey, PropValue)], key: &str) -> Option<f64> {
    props
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| parse_num(v))
}

fn prop_int(props: &[(PropKey, PropValue)], key: &str) -> Option<i64> {
    props
        .iter()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| match v {
            PropValue::Int(i) => Some(*i),
            PropValue::Num(n) => Some(*n as i64),
            PropValue::Str(s) => s.trim().parse().ok(),
            _ => None,
        })
}

fn parse_num(v: &PropValue) -> Option<f64> {
    match v {
        PropValue::Num(n) => Some(*n),
        PropValue::Int(i) => Some(*i as f64),
        PropValue::Str(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn opt_nonempty_str(v: &PropValue) -> Option<String> {
    match v {
        PropValue::None => None,
        PropValue::Str(s) if s.trim().is_empty() => None,
        PropValue::Str(s) => Some(s.trim().to_owned()),
        _ => None,
    }
}
