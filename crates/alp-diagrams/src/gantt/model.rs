//! The Gantt model: settings, sections and tasks in source order, each with the source spans
//! the planner needs.
//!
//! Span conventions: absolute byte offsets into the text the model was parsed from. The model
//! is edited through [`super::edits::apply`], which keeps the structure valid but not the
//! spans; the planner always works on a freshly parsed model.

use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::cst::NodeKind as CstKind;
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::Diagnostic;
use std::any::Any;
use std::collections::HashMap;

/// CST node kinds of the Gantt parser.
pub mod nk {
    use super::CstKind;
    /// The `gantt` header.
    pub const HEADER: CstKind = CstKind(1);
    /// A setting statement (`dateFormat ...`).
    pub const SETTING: CstKind = CstKind(2);
    /// `section name`.
    pub const SECTION: CstKind = CstKind(3);
    /// A task line.
    pub const TASK: CstKind = CstKind(4);
    /// `click ...`, `accTitle`, `accDescr`: kept verbatim.
    pub const VERBATIM: CstKind = CstKind(5);
    /// A statement that could not be understood.
    pub const ERROR: CstKind = CstKind::ERROR;
}

/// The task tags Mermaid knows, in canonical order.
pub const TAGS: [&str; 5] = ["done", "active", "crit", "milestone", "vert"];

/// Which setting a statement is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    /// `title text`.
    Title,
    /// `dateFormat fmt`.
    DateFormat,
    /// `axisFormat fmt`.
    AxisFormat,
    /// `tickInterval 1week`.
    TickInterval,
    /// `excludes weekends, 2014-01-02`.
    Excludes,
    /// `includes 2014-01-04`.
    Includes,
    /// `todayMarker off`.
    TodayMarker,
    /// `weekday monday`.
    Weekday,
    /// `weekend friday`.
    Weekend,
    /// `inclusiveEndDates`.
    InclusiveEndDates,
    /// `topAxis`.
    TopAxis,
}

impl SettingKind {
    /// Canonical keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            SettingKind::Title => "title",
            SettingKind::DateFormat => "dateFormat",
            SettingKind::AxisFormat => "axisFormat",
            SettingKind::TickInterval => "tickInterval",
            SettingKind::Excludes => "excludes",
            SettingKind::Includes => "includes",
            SettingKind::TodayMarker => "todayMarker",
            SettingKind::Weekday => "weekday",
            SettingKind::Weekend => "weekend",
            SettingKind::InclusiveEndDates => "inclusiveEndDates",
            SettingKind::TopAxis => "topAxis",
        }
    }

    /// True for the statements without a value.
    pub fn is_flag(self) -> bool {
        matches!(self, SettingKind::InclusiveEndDates | SettingKind::TopAxis)
    }

    /// The order the canonical serializer writes the settings in.
    pub const CANONICAL: [SettingKind; 11] = [
        SettingKind::Title,
        SettingKind::DateFormat,
        SettingKind::AxisFormat,
        SettingKind::TickInterval,
        SettingKind::Weekday,
        SettingKind::Weekend,
        SettingKind::InclusiveEndDates,
        SettingKind::TopAxis,
        SettingKind::Excludes,
        SettingKind::Includes,
        SettingKind::TodayMarker,
    ];

    /// The setting with this diagram property key.
    pub fn from_prop(key: &str) -> Option<SettingKind> {
        Self::CANONICAL.into_iter().find(|k| k.keyword() == key)
    }
}

/// One setting statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    /// Internal id (only `excludes` and `includes` are elements).
    pub eid: ElementId,
    /// Creation order.
    pub seq: u32,
    /// Which setting.
    pub kind: SettingKind,
    /// The value, trimmed (empty for flags).
    pub value: String,
    /// The whole statement.
    pub stmt: Span,
    /// The value.
    pub value_span: Span,
}

/// `section name`.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order.
    pub seq: u32,
    /// The name, trimmed.
    pub name: String,
    /// The whole statement.
    pub stmt: Span,
    /// The name.
    pub name_span: Span,
}

/// One comma-separated field of a task, trimmed, with its span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// The text.
    pub text: String,
    /// Where it is.
    pub span: Span,
}

impl Field {
    /// A field without a source.
    pub fn new(text: &str) -> Field {
        Field { text: text.to_owned(), span: 0..0 }
    }
}

/// A task line: `name :tags, id, start, end`.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    /// Internal id.
    pub eid: ElementId,
    /// Creation order.
    pub seq: u32,
    /// The name, trimmed.
    pub name: String,
    /// The name.
    pub name_span: Span,
    /// The whole statement (name to the end of the data).
    pub stmt: Span,
    /// Offset of the colon.
    pub colon: usize,
    /// The data after the colon up to its end (untrimmed).
    pub data: Span,
    /// Leading tags, as written.
    pub tags: Vec<Field>,
    /// The explicit id (three-field form).
    pub id: Option<Field>,
    /// The start (two- and three-field forms).
    pub start: Option<Field>,
    /// The end or duration.
    pub end: Field,
}

impl Task {
    /// A task with no source.
    pub fn new(name: &str) -> Task {
        Task {
            eid: ElementId(0),
            seq: 0,
            name: name.to_owned(),
            name_span: 0..0,
            stmt: 0..0,
            colon: 0,
            data: 0..0,
            tags: Vec::new(),
            id: None,
            start: None,
            end: Field::new("3d"),
        }
    }

    /// True when the task has this tag.
    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t.text == tag)
    }

    /// The explicit id, if it is not empty.
    pub fn explicit_id(&self) -> Option<&str> {
        self.id.as_ref().map(|f| f.text.as_str()).filter(|s| !s.is_empty())
    }

    /// The fields after the colon, in order, as the serializer writes them.
    pub fn field_texts(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self.tags.iter().map(|t| t.text.as_str()).collect();
        if let Some(id) = &self.id {
            v.push(&id.text);
        }
        if let Some(s) = &self.start {
            v.push(&s.text);
        }
        v.push(&self.end.text);
        v
    }
}

/// A statement kept verbatim (`click`, `accTitle`, `accDescr`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verbatim {
    /// The lines of the statement, trimmed.
    pub lines: Vec<String>,
    /// The statement.
    pub span: Span,
    /// True for `click` (kept in place); accessibility statements move to the header.
    pub is_click: bool,
}

/// One body statement.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// A setting.
    Setting(Setting),
    /// A section.
    Section(Section),
    /// A task.
    Task(Task),
    /// A verbatim statement.
    Verbatim(Verbatim),
}

/// Configuration values the layout needs, read when the document is parsed.
#[derive(Debug, Clone, PartialEq)]
pub struct Cfg {
    /// `displayMode: compact`.
    pub compact: bool,
    /// `topAxis: true`.
    pub top_axis: bool,
    /// Config `axisFormat`.
    pub axis_format: Option<String>,
    /// Config `tickInterval`.
    pub tick_interval: Option<String>,
    /// Config `weekday`.
    pub weekday: Option<String>,
    /// `barHeight`.
    pub bar_height: f64,
    /// `barGap`.
    pub bar_gap: f64,
    /// `topPadding`.
    pub top_padding: f64,
    /// `leftPadding`.
    pub left_padding: f64,
    /// `rightPadding`.
    pub right_padding: f64,
    /// `gridLineStartPadding`.
    pub grid_start: f64,
    /// `fontSize`.
    pub font_size: f64,
    /// `numberSectionStyles`.
    pub section_styles: usize,
}

impl Default for Cfg {
    fn default() -> Self {
        Cfg {
            compact: false,
            top_axis: false,
            axis_format: None,
            tick_interval: None,
            weekday: None,
            bar_height: 20.0,
            bar_gap: 4.0,
            top_padding: 50.0,
            left_padding: 75.0,
            right_padding: 75.0,
            grid_start: 35.0,
            font_size: 11.0,
            section_styles: 4,
        }
    }
}

/// A Gantt diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct Gantt {
    /// The `gantt` token.
    pub header: Span,
    /// Body statements in source order.
    pub items: Vec<Item>,
    /// Element to statement spans.
    pub span_map: SpanMap,
    /// Next creation number.
    pub next_seq: u32,
    /// Configuration snapshot.
    pub cfg: Cfg,
    /// Midnight UTC to use for "today" (tests); `None` reads the clock.
    pub today: Option<i64>,
}

impl Default for Gantt {
    fn default() -> Self {
        Gantt::new()
    }
}

impl Gantt {
    /// An empty diagram.
    pub fn new() -> Gantt {
        Gantt {
            header: 0..0,
            items: Vec::new(),
            span_map: SpanMap::default(),
            next_seq: 0,
            cfg: Cfg::default(),
            today: None,
        }
    }

    /// Hand out the next creation number.
    pub fn bump_seq(&mut self) -> u32 {
        let s = self.next_seq;
        self.next_seq += 1;
        s
    }

    /// `text` (a date in the diagram's `dateFormat`) as ISO `YYYY-MM-DD`, or empty when it is not
    /// a date (`after x`, a duration, nothing).
    pub fn iso_date(&self, text: &str) -> String {
        match super::dayfmt::parse_strict(text.trim(), self.date_format().trim(), self.today_ms()) {
            Some(ms) if !text.trim().is_empty() => super::dayfmt::format(ms, "YYYY-MM-DD"),
            _ => String::new(),
        }
    }

    /// The date to treat as today.
    pub fn today_ms(&self) -> i64 {
        self.today.unwrap_or_else(super::dates::today_ms)
    }

    /// True when `item` is an element of the canvas.
    pub fn is_element(item: &Item) -> bool {
        match item {
            Item::Section(_) | Item::Task(_) => true,
            Item::Setting(s) => matches!(s.kind, SettingKind::Excludes | SettingKind::Includes),
            Item::Verbatim(_) => false,
        }
    }

    /// The element id of an item.
    pub fn eid_of(item: &Item) -> Option<ElementId> {
        match item {
            Item::Section(s) => Some(s.eid),
            Item::Task(t) => Some(t.eid),
            Item::Setting(s) if Self::is_element(item) => Some(s.eid),
            _ => None,
        }
    }

    /// Index of the item with element id `id`.
    pub fn index_of(&self, id: ElementId) -> Option<usize> {
        self.items.iter().position(|i| Self::eid_of(i) == Some(id))
    }

    /// The task with element id `id`.
    pub fn task(&self, id: ElementId) -> Option<&Task> {
        self.items.iter().find_map(|i| match i {
            Item::Task(t) if t.eid == id => Some(t),
            _ => None,
        })
    }

    /// All tasks in order.
    pub fn tasks(&self) -> impl Iterator<Item = &Task> {
        self.items.iter().filter_map(|i| match i {
            Item::Task(t) => Some(t),
            _ => None,
        })
    }

    /// The last value of setting `kind`.
    pub fn setting(&self, kind: SettingKind) -> Option<&Setting> {
        self.items.iter().rev().find_map(|i| match i {
            Item::Setting(s) if s.kind == kind => Some(s),
            _ => None,
        })
    }

    /// The effective `dateFormat` (empty when unset).
    pub fn date_format(&self) -> String {
        self.setting(SettingKind::DateFormat).map(|s| s.value.clone()).unwrap_or_default()
    }

    /// Excluded and included tokens, lowercased, in first-seen order without duplicates.
    pub fn merged_tokens(&self, kind: SettingKind) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for i in &self.items {
            if let Item::Setting(s) = i {
                if s.kind == kind {
                    for t in s.value.to_lowercase().split(|c: char| c.is_whitespace() || c == ',') {
                        if !t.is_empty() && !out.iter().any(|o| o == t) {
                            out.push(t.to_owned());
                        }
                    }
                }
            }
        }
        out
    }

    /// The section a task at item index `idx` belongs to: the index of the nearest earlier
    /// section item.
    pub fn section_of(&self, idx: usize) -> Option<usize> {
        self.items[..idx.min(self.items.len())]
            .iter()
            .rposition(|i| matches!(i, Item::Section(_)))
    }

    /// Item index range of a section: its line and the tasks up to the next section.
    pub fn section_block(&self, idx: usize) -> std::ops::Range<usize> {
        let end = self.items[idx + 1..]
            .iter()
            .position(|i| matches!(i, Item::Section(_)))
            .map_or(self.items.len(), |p| idx + 1 + p);
        idx..end
    }

    /// Reassign element ids sequentially from 1 in source order and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut n = 0u64;
        for item in &mut self.items {
            if !Self::is_element(item) {
                continue;
            }
            n += 1;
            match item {
                Item::Section(s) => s.eid = ElementId(n),
                Item::Task(t) => t.eid = ElementId(n),
                Item::Setting(s) => s.eid = ElementId(n),
                Item::Verbatim(_) => {}
            }
        }
        self.rebuild_span_map();
    }

    /// The largest element id in use.
    pub fn max_eid(&self) -> u64 {
        self.items.iter().filter_map(Self::eid_of).map(|e| e.0).max().unwrap_or(0)
    }

    /// Recompute the span map from the element spans.
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for item in &self.items {
            let span = match item {
                Item::Section(s) => &s.stmt,
                Item::Task(t) => &t.stmt,
                Item::Setting(s) if Self::is_element(item) => &s.stmt,
                _ => continue,
            };
            if let Some(id) = Self::eid_of(item) {
                m.insert(id, span.clone());
            }
        }
        self.span_map = SpanMap { spans: m };
    }

    /// Explicit task ids that appear more than once, in first-seen order.
    pub fn duplicate_ids(&self) -> Vec<String> {
        let mut seen: Vec<&str> = Vec::new();
        let mut dup: Vec<String> = Vec::new();
        for t in self.tasks() {
            if let Some(id) = t.explicit_id() {
                if seen.contains(&id) {
                    if !dup.iter().any(|d| d == id) {
                        dup.push(id.to_owned());
                    }
                } else {
                    seen.push(id);
                }
            }
        }
        dup
    }
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

/// The ids named by an `after` or `until` field, with their offsets inside `text`. `None` when
/// the field is not of that form (`after a b` matches `^after\s+[\d\w- ]+`).
pub fn ref_ids<'a>(text: &'a str, keyword: &str) -> Option<Vec<(&'a str, std::ops::Range<usize>)>> {
    let rest = text.strip_prefix(keyword)?;
    let ws = rest.len() - rest.trim_start().len();
    if ws == 0 {
        return None;
    }
    let base = keyword.len() + ws;
    let body = &rest[ws..];
    let ok = |c: char| c.is_alphanumeric() || c == '_' || c == '-' || c == ' ';
    let take = body.find(|c: char| !ok(c)).unwrap_or(body.len());
    if take == 0 {
        return None;
    }
    // Anything after the id list means the field is not a plain reference.
    if take < body.len() {
        return None;
    }
    let mut out = Vec::new();
    let mut at = 0;
    for part in body[..take].split(' ') {
        if !part.is_empty() {
            out.push((&body[at..at + part.len()], base + at..base + at + part.len()));
        }
        at += part.len() + 1;
    }
    (!out.is_empty()).then_some(out)
}

impl DiagramModel for Gantt {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("gantt")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let mut out = Vec::new();
        let mut section: Option<ElementId> = None;
        let (mut n_sec, mut n_task, mut n_rule) = (0u32, 0u32, 0u32);
        let mut keys: HashMap<String, u32> = HashMap::new();
        let mut uniq = |base: String| -> String {
            let c = keys.entry(base.clone()).or_insert(0);
            let k = *c;
            *c += 1;
            if k == 0 {
                base
            } else {
                format!("{base}#{k}")
            }
        };
        for item in &self.items {
            match item {
                Item::Section(sec) => {
                    section = Some(sec.eid);
                    out.push(ElementRef {
                        id: sec.eid,
                        kind: ElementKind::new("section"),
                        mermaid_id: None,
                        label: sec.name.clone(),
                        parent: None,
                        ends: None,
                        layout_key: uniq(format!("section:{}", sec.name)),
                        ordinal: n_sec,
                        is_container: true,
                    });
                    n_sec += 1;
                }
                Item::Task(t) => {
                    let key = match t.explicit_id() {
                        Some(id) => uniq(id.to_owned()),
                        None => uniq(format!("task#{n_task}")),
                    };
                    out.push(ElementRef {
                        id: t.eid,
                        kind: ElementKind::new("task"),
                        mermaid_id: t.explicit_id().map(str::to_owned),
                        label: t.name.clone(),
                        parent: section,
                        ends: None,
                        layout_key: key,
                        ordinal: n_task,
                        is_container: false,
                    });
                    n_task += 1;
                }
                Item::Setting(st) if Self::is_element(item) => {
                    out.push(ElementRef {
                        id: st.eid,
                        kind: ElementKind::new("rule"),
                        mermaid_id: None,
                        label: st.value.clone(),
                        parent: None,
                        ends: None,
                        layout_key: uniq(format!("rule#{n_rule}")),
                        ordinal: n_rule,
                        is_container: false,
                    });
                    n_rule += 1;
                }
                _ => {}
            }
        }
        out
    }

    /// Task keys: `label`, `id`, `start`, `end` (text as written), and a `Bool` per tag
    /// (`done`, `active`, `crit`, `milestone`, `vert`). Sections have `label`; rules have
    /// `label`/`value` (the tokens) and `mode` (`excludes` or `includes`).
    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        let item = self.items.iter().find(|i| Self::eid_of(i) == Some(id))?;
        match item {
            Item::Section(sec) => (key == "label").then(|| s(&sec.name)),
            Item::Task(t) => match key {
                "label" => Some(s(&t.name)),
                "id" => t.id.as_ref().map(|f| s(&f.text)),
                "start" => t.start.as_ref().map(|f| s(&f.text)),
                "end" => Some(s(&t.end.text)),
                "startDate" => Some(s(&self.iso_date(t.start.as_ref().map_or("", |f| &f.text)))),
                "endDate" => Some(s(&self.iso_date(&t.end.text))),
                k if TAGS.contains(&k) => Some(PropValue::Bool(t.has_tag(k))),
                _ => None,
            },
            Item::Setting(st) => match key {
                "label" | "value" => Some(s(&st.value)),
                "mode" => Some(s(st.kind.keyword())),
                _ => None,
            },
            Item::Verbatim(_) => None,
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        let kind = SettingKind::from_prop(key)?;
        if matches!(kind, SettingKind::Excludes | SettingKind::Includes) {
            return None;
        }
        let st = self.setting(kind);
        if kind.is_flag() {
            return Some(PropValue::Bool(st.is_some()));
        }
        st.map(|x| s(&x.value))
    }

    fn validate(&self) -> Vec<Diagnostic> {
        super::compile::validate(self)
    }

    fn source_spans(&self) -> &SpanMap {
        &self.span_map
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for r in self.elements() {
            map.insert(r.id, choose(&r));
        }
        for item in &mut self.items {
            match item {
                Item::Section(x) => x.eid = map.get(&x.eid).copied().unwrap_or(x.eid),
                Item::Task(x) => x.eid = map.get(&x.eid).copied().unwrap_or(x.eid),
                Item::Setting(x) => x.eid = map.get(&x.eid).copied().unwrap_or(x.eid),
                Item::Verbatim(_) => {}
            }
        }
        self.rebuild_span_map();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
