//! The registry of diagram types and diagram-type detection (spec §5.3, §6.2, §9.6, ADR-0007).
//!
//! [`register_kinds!`] below is the only list of kinds. It declares `mod <kind>;` (the file
//! `src/<kind>.rs`) and adds `<kind>::KIND` to the registry. Nothing else needs editing to add a
//! diagram type: the header-keyword table, detection, the gallery and the palette all read the
//! registry.

use std::collections::HashMap;
use std::sync::OnceLock;

use alp_core::{DiagramKind, DiagramTypeId};

/// Declares one module per diagram type and builds the static kind list.
///
/// Each named module is the file `src/<name>.rs` and must export
/// `pub const KIND: &dyn DiagramKind`.
macro_rules! register_kinds {
    ($($kind:ident),+ $(,)?) => {
        $( mod $kind; )+

        /// Every registered diagram type, in the order listed in `register_kinds!`.
        const KINDS: &[&dyn DiagramKind] = &[ $( $kind::KIND ),+ ];

        /// The module names listed in `register_kinds!` (checked against `src/` by a test).
        #[cfg(test)]
        pub(crate) const KIND_MODULES: &[&str] = &[ $( stringify!($kind) ),+ ];
    };
}

// Adding a type = a new file `my_type.rs` + one line here: `my_type,`.
register_kinds! {
    flowchart,
    grid_layout,
    swimlane,
    sequence,
    class,
    state,
    er,
    journey,
    gantt,
    pie,
    quadrant,
    requirement,
    usecase,
    gitgraph,
    c4,
    mindmap,
    timeline,
    zenuml,
    sankey,
    xychart,
    block,
    packet,
    kanban,
    architecture,
    radar,
    eventmodeling,
    treemap,
    venn,
    ishikawa,
    wardley,
    cynefin,
    treeview,
    agentflow,
}

/// Id of the Grid Layout type, which is selected by configuration and not by a header keyword.
const GRID_LAYOUT: DiagramTypeId = DiagramTypeId("grid_layout");

/// The `layout` value that turns a grid-capable document into Grid Layout (spec §9.6 rule 3).
const GRID_LAYOUT_VALUE: &str = "grid";

/// One row of the single `DiagramTypeId -> (header keywords, config key)` table (spec §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigKeyEntry {
    /// The diagram type.
    pub id: DiagramTypeId,
    /// Header keywords of the type, canonical first. Empty for Grid Layout.
    pub header_keywords: &'static [&'static str],
    /// Key that scopes configuration to this type (`sequence` for `sequenceDiagram`, ...).
    pub config_key: &'static str,
}

/// Result of [`DiagramRegistry::detect`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detection {
    /// The document is of a known type.
    Known {
        /// The detected type.
        id: DiagramTypeId,
        /// For Grid Layout, the type whose syntax the document uses (its header keyword's type).
        /// `None` for every other type.
        base: Option<DiagramTypeId>,
    },
    /// No type matched. The canvas stays empty and the UI lists `supported`.
    Unknown {
        /// Every supported header keyword, aliases included, in registry order.
        supported: Vec<&'static str>,
    },
}

/// All diagram types, with lookup by id and by header keyword.
pub struct DiagramRegistry {
    kinds: Vec<&'static dyn DiagramKind>,
    by_id: HashMap<&'static str, usize>,
    by_header: HashMap<&'static str, usize>,
    config_keys: Vec<ConfigKeyEntry>,
}

impl DiagramRegistry {
    fn build(kinds: &[&'static dyn DiagramKind]) -> Self {
        let mut by_id = HashMap::new();
        let mut by_header = HashMap::new();
        let mut config_keys = Vec::with_capacity(kinds.len());
        for (i, kind) in kinds.iter().enumerate() {
            by_id.entry(kind.id().as_str()).or_insert(i);
            for keyword in kind.header_keywords() {
                by_header.entry(*keyword).or_insert(i);
            }
            config_keys.push(ConfigKeyEntry {
                id: kind.id(),
                header_keywords: kind.header_keywords(),
                config_key: kind.defaults().config_key,
            });
        }
        DiagramRegistry {
            kinds: kinds.to_vec(),
            by_id,
            by_header,
            config_keys,
        }
    }

    /// Every diagram type, in registration order.
    #[must_use]
    pub fn all(&self) -> &[&'static dyn DiagramKind] {
        &self.kinds
    }

    /// The type with this id.
    #[must_use]
    pub fn get(&self, id: DiagramTypeId) -> Option<&'static dyn DiagramKind> {
        self.by_id.get(id.as_str()).map(|&i| self.kinds[i])
    }

    /// The type that owns this header keyword (exact, case-sensitive; aliases included).
    /// Grid Layout has no header keyword and is never returned.
    #[must_use]
    pub fn by_header(&self, keyword: &str) -> Option<&'static dyn DiagramKind> {
        self.by_header.get(keyword).map(|&i| self.kinds[i])
    }

    /// The single `DiagramTypeId -> (header keywords, config key)` table (spec §6.2).
    #[must_use]
    pub fn config_keys(&self) -> &[ConfigKeyEntry] {
        &self.config_keys
    }

    /// Every supported header keyword, aliases included, in registry order.
    #[must_use]
    pub fn header_keywords(&self) -> Vec<&'static str> {
        self.kinds
            .iter()
            .flat_map(|k| k.header_keywords().iter().copied())
            .collect()
    }

    /// Detects the diagram type from the first statement (spec §9.6). The caller has already
    /// skipped frontmatter, directives, blank lines and comments.
    ///
    /// The first whitespace-delimited token is matched case-sensitively against the header
    /// keywords. When the matching type is grid-capable and `effective_layout` is `grid`, the
    /// result is Grid Layout with the matched type as `base`. No match gives
    /// [`Detection::Unknown`].
    #[must_use]
    pub fn detect(&self, first_statement: &str, effective_layout: Option<&str>) -> Detection {
        let matched = self.kinds.iter().find(|k| k.detect(first_statement));
        match matched {
            Some(kind) if kind.grid_capable() && effective_layout == Some(GRID_LAYOUT_VALUE) => {
                Detection::Known {
                    id: GRID_LAYOUT,
                    base: Some(kind.id()),
                }
            }
            Some(kind) => Detection::Known {
                id: kind.id(),
                base: None,
            },
            None => Detection::Unknown {
                supported: self.header_keywords(),
            },
        }
    }
}

/// The process-wide registry of all diagram types.
#[must_use]
pub fn registry() -> &'static DiagramRegistry {
    static REGISTRY: OnceLock<DiagramRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| DiagramRegistry::build(KINDS))
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet};
    use std::fs;
    use std::path::Path;

    use alp_core::{EditingParadigm, GalleryCategory, Since, SyntaxStatus};
    use proptest::prelude::*;

    use super::*;

    /// Header keyword -> owning type: the spec §9.6 list, aliases included.
    const DETECTION_TABLE: &[(&str, &str)] = &[
        ("flowchart", "flowchart"),
        ("graph", "flowchart"),
        ("swimlane-beta", "swimlane"),
        ("sequenceDiagram", "sequence"),
        ("classDiagram", "class"),
        ("classDiagram-v2", "class"),
        ("stateDiagram", "state"),
        ("stateDiagram-v2", "state"),
        ("erDiagram", "er"),
        ("journey", "journey"),
        ("gantt", "gantt"),
        ("pie", "pie"),
        ("quadrantChart", "quadrant"),
        ("requirementDiagram", "requirement"),
        ("usecase-beta", "usecase"),
        ("gitGraph", "gitgraph"),
        ("C4Context", "c4"),
        ("C4Container", "c4"),
        ("C4Component", "c4"),
        ("C4Dynamic", "c4"),
        ("C4Deployment", "c4"),
        ("mindmap", "mindmap"),
        ("timeline", "timeline"),
        ("zenuml", "zenuml"),
        ("sankey", "sankey"),
        ("sankey-beta", "sankey"),
        ("xychart", "xychart"),
        ("xychart-beta", "xychart"),
        ("block", "block"),
        ("block-beta", "block"),
        ("packet", "packet"),
        ("packet-beta", "packet"),
        ("kanban", "kanban"),
        ("architecture-beta", "architecture"),
        ("radar-beta", "radar"),
        ("eventmodeling", "eventmodeling"),
        ("treemap-beta", "treemap"),
        ("treemap", "treemap"),
        ("venn-beta", "venn"),
        ("ishikawa-beta", "ishikawa"),
        ("wardley-beta", "wardley"),
        ("cynefin-beta", "cynefin"),
        ("treeView-beta", "treeview"),
        ("agentflow", "agentflow"),
        ("agentflow-beta", "agentflow"),
    ];

    /// Types that `layout: grid` turns into Grid Layout (spec §9.6 rule 3).
    const GRID_CAPABLE: &[&str] = &[
        "flowchart",
        "agentflow",
        "state",
        "class",
        "er",
        "requirement",
        "usecase",
        "mindmap",
    ];

    fn id(s: &'static str) -> DiagramTypeId {
        DiagramTypeId(s)
    }

    fn known(s: &'static str) -> Detection {
        Detection::Known {
            id: id(s),
            base: None,
        }
    }

    #[test]
    fn registry_has_33_kinds_with_unique_ids() {
        let all = registry().all();
        assert_eq!(all.len(), 33);
        let ids: HashSet<_> = all.iter().map(|k| k.id()).collect();
        assert_eq!(ids.len(), all.len(), "duplicate DiagramTypeId");
        assert_eq!(KINDS.len(), KIND_MODULES.len());
    }

    #[test]
    fn every_source_file_is_registered_and_vice_versa() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let files: BTreeSet<String> = fs::read_dir(&src)
            .expect("read src dir")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "rs"))
            .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .filter(|s| s != "lib" && s != "registry")
            .collect();
        let listed: BTreeSet<String> = KIND_MODULES.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(files, listed, "src/*.rs and register_kinds! disagree");
        let ids: BTreeSet<String> = registry()
            .all()
            .iter()
            .map(|k| k.id().as_str().to_owned())
            .collect();
        assert_eq!(files, ids, "file stems and DiagramTypeIds disagree");
        // Every kind file carries the uniform `//!` header and the same export.
        for stem in &files {
            let text = fs::read_to_string(src.join(format!("{stem}.rs"))).expect("read kind file");
            assert!(text.starts_with("//!"), "{stem}.rs lacks a //! header");
            assert!(
                text.contains("https://mermaid.js.org/"),
                "{stem}.rs lacks docs URL"
            );
            assert!(text.contains("Supported:"), "{stem}.rs lacks Supported:");
            assert!(
                text.contains("Unsupported:"),
                "{stem}.rs lacks Unsupported:"
            );
            assert!(
                text.contains("pub const KIND: &dyn DiagramKind"),
                "{stem}.rs lacks KIND"
            );
        }
    }

    #[test]
    fn header_keywords_are_unique_across_kinds() {
        let mut seen: HashSet<&str> = HashSet::new();
        for kind in registry().all() {
            let mut own: HashSet<&str> = HashSet::new();
            for kw in kind.header_keywords() {
                assert!(own.insert(kw), "{} repeats keyword {kw}", kind.id());
                assert!(seen.insert(kw), "keyword {kw} claimed by two kinds");
                assert!(!kw.is_empty() && !kw.contains(char::is_whitespace));
            }
        }
        // Aliases live inside one kind, so the per-kind view is a partition of the table.
        assert_eq!(seen.len(), registry().header_keywords().len());
    }

    #[test]
    fn detection_table_covers_every_header_keyword() {
        let reg = registry();
        for (keyword, owner) in DETECTION_TABLE {
            assert_eq!(
                reg.detect(keyword, None),
                known(owner),
                "bare header {keyword}"
            );
            assert_eq!(reg.by_header(keyword).map(|k| k.id()), Some(id(owner)));
        }
        let table: HashSet<&str> = DETECTION_TABLE.iter().map(|(k, _)| *k).collect();
        let registered: HashSet<&str> = reg.header_keywords().into_iter().collect();
        assert_eq!(table, registered, "§9.6 list and registry keywords differ");
    }

    #[test]
    fn detection_uses_only_the_first_token() {
        let reg = registry();
        assert_eq!(reg.detect("flowchart LR", None), known("flowchart"));
        assert_eq!(reg.detect("  graph TD", None), known("flowchart"));
        assert_eq!(reg.detect("gitGraph LR:", None), known("gitgraph"));
        assert_eq!(reg.detect("pie showData title Pets", None), known("pie"));
        assert_eq!(reg.detect("xychart horizontal", None), known("xychart"));
        assert_eq!(reg.detect("timeline LR", None), known("timeline"));
        assert_eq!(reg.detect("agentflow\tTB", None), known("agentflow"));
        assert_eq!(
            reg.detect("sequenceDiagram\n    A->>B: hi", None),
            known("sequence")
        );
    }

    #[test]
    fn detection_is_case_sensitive() {
        let reg = registry();
        for s in [
            "Flowchart",
            "SEQUENCEDIAGRAM",
            "c4context",
            "gitgraph",
            "treeview-beta",
        ] {
            assert!(
                matches!(reg.detect(s, None), Detection::Unknown { .. }),
                "{s}"
            );
        }
    }

    #[test]
    fn grid_layout_rule() {
        let reg = registry();
        for (keyword, owner) in DETECTION_TABLE {
            let capable = GRID_CAPABLE.contains(owner);
            let got = reg.detect(keyword, Some("grid"));
            if capable {
                assert_eq!(
                    got,
                    Detection::Known {
                        id: id("grid_layout"),
                        base: Some(id(owner))
                    },
                    "{keyword} with layout grid"
                );
            } else {
                assert_eq!(got, known(owner), "{keyword} is not grid-capable");
            }
            // Any other layout, or none, leaves the base type alone.
            for layout in [None, Some("elk"), Some("dagre"), Some("Grid"), Some("")] {
                assert_eq!(reg.detect(keyword, layout), known(owner));
            }
        }
        let capable: BTreeSet<_> = reg
            .all()
            .iter()
            .filter(|k| k.grid_capable())
            .map(|k| k.id().as_str())
            .collect();
        assert_eq!(capable, GRID_CAPABLE.iter().copied().collect());
    }

    #[test]
    fn grid_layout_kind_is_selected_by_config_not_header() {
        let reg = registry();
        let grid = reg.get(id("grid_layout")).expect("grid_layout registered");
        assert!(grid.header_keywords().is_empty());
        assert!(!grid.detect("flowchart"));
        assert!(!grid.detect(""));
        assert_eq!(grid.defaults().config_key, "grid");
        assert_eq!(
            grid.docs_url(),
            "https://mermaid.js.org/syntax/grid-layout.html"
        );
        assert_eq!(grid.since(), Since::new(12, 3, 0));
    }

    #[test]
    fn unknown_lists_supported_keywords() {
        let reg = registry();
        for s in [
            "",
            "   ",
            "hello",
            "%% comment",
            "---",
            "flow-chart",
            "flowchart-elk",
        ] {
            match reg.detect(s, None) {
                Detection::Unknown { supported } => {
                    assert_eq!(supported.len(), DETECTION_TABLE.len());
                    assert!(supported.contains(&"flowchart"));
                    assert!(supported.contains(&"C4Deployment"));
                }
                other => panic!("{s:?} detected as {other:?}"),
            }
        }
        // Unknown even with layout grid.
        assert!(matches!(
            reg.detect("hello", Some("grid")),
            Detection::Unknown { .. }
        ));
    }

    #[test]
    fn config_key_table_matches_spec_6_2() {
        let reg = registry();
        let expect = [
            ("flowchart", "flowchart"),
            ("grid_layout", "grid"),
            ("swimlane", "swimlane"),
            ("sequence", "sequence"),
            ("class", "class"),
            ("state", "state"),
            ("er", "er"),
            ("journey", "journey"),
            ("gantt", "gantt"),
            ("pie", "pie"),
            ("quadrant", "quadrantChart"),
            ("requirement", "requirement"),
            ("usecase", "usecase"),
            ("gitgraph", "gitGraph"),
            ("c4", "c4"),
            ("mindmap", "mindmap"),
            ("timeline", "timeline"),
            ("zenuml", "zenuml"),
            ("sankey", "sankey"),
            ("xychart", "xyChart"),
            ("block", "block"),
            ("packet", "packet"),
            ("kanban", "kanban"),
            ("architecture", "architecture"),
            ("radar", "radar"),
            ("eventmodeling", "eventmodeling"),
            ("treemap", "treemap"),
            ("venn", "venn"),
            ("ishikawa", "ishikawa"),
            ("wardley", "wardley-beta"),
            ("cynefin", "cynefin"),
            ("treeview", "treeView"),
            ("agentflow", "agentflow"),
        ];
        assert_eq!(reg.config_keys().len(), expect.len());
        for (entry, (stem, key)) in reg.config_keys().iter().zip(expect) {
            assert_eq!(entry.id, id(stem));
            assert_eq!(entry.config_key, key, "{stem}");
            assert_eq!(
                entry.header_keywords,
                reg.get(entry.id).expect("registered").header_keywords()
            );
        }
        let keys: HashSet<_> = reg.config_keys().iter().map(|e| e.config_key).collect();
        assert_eq!(keys.len(), 33, "config keys must be unique");
    }

    #[test]
    fn defaults_table_matches_spec_6_4() {
        const REDUX: &[&str] = &[
            "agentflow",
            "flowchart",
            "swimlane",
            "class",
            "er",
            "requirement",
            "sequence",
            "state",
            "usecase",
            "venn",
            // Grid Layout's default base type is the flowchart.
            "grid_layout",
        ];
        for kind in registry().all() {
            let stem = kind.id().as_str();
            let d = kind.defaults();
            let (theme, look) = if REDUX.contains(&stem) {
                ("redux-color", "neo")
            } else {
                ("default", "classic")
            };
            assert_eq!((d.theme, d.look), (theme, look), "{stem} theme/look");
            let layout = match stem {
                "flowchart" | "state" | "class" | "er" | "requirement" | "usecase"
                | "agentflow" => "elk",
                "swimlane" => "swimlane",
                "mindmap" => "cose-bilkent",
                "grid_layout" => "grid",
                _ => "dagre",
            };
            assert_eq!(d.layout, layout, "{stem} layout");
        }
    }

    #[test]
    fn metadata_matches_spec_12_overview() {
        use EditingParadigm::{DataChart, FreeGraph, Hierarchy, Structured};
        use SyntaxStatus::{Beta, Stable};
        let table: &[(&str, EditingParadigm, SyntaxStatus, Since)] = &[
            ("flowchart", FreeGraph, Stable, Since::UNSPECIFIED),
            ("grid_layout", FreeGraph, Stable, Since::new(12, 3, 0)),
            ("swimlane", FreeGraph, Beta, Since::new(11, 16, 0)),
            ("sequence", Structured, Stable, Since::UNSPECIFIED),
            ("class", FreeGraph, Stable, Since::UNSPECIFIED),
            ("state", FreeGraph, Stable, Since::UNSPECIFIED),
            ("er", FreeGraph, Stable, Since::UNSPECIFIED),
            ("journey", Structured, Stable, Since::UNSPECIFIED),
            ("gantt", Structured, Stable, Since::UNSPECIFIED),
            ("pie", DataChart, Stable, Since::UNSPECIFIED),
            ("quadrant", DataChart, Stable, Since::UNSPECIFIED),
            ("requirement", FreeGraph, Stable, Since::UNSPECIFIED),
            ("usecase", FreeGraph, Beta, Since::new(12, 0, 0)),
            ("gitgraph", Structured, Stable, Since::UNSPECIFIED),
            ("c4", FreeGraph, Stable, Since::UNSPECIFIED),
            ("mindmap", Hierarchy, Stable, Since::UNSPECIFIED),
            ("timeline", Structured, Stable, Since::UNSPECIFIED),
            ("zenuml", Structured, Stable, Since::UNSPECIFIED),
            ("sankey", DataChart, Stable, Since::new(10, 3, 0)),
            ("xychart", DataChart, Stable, Since::UNSPECIFIED),
            ("block", FreeGraph, Stable, Since::UNSPECIFIED),
            ("packet", Structured, Stable, Since::new(11, 0, 0)),
            ("kanban", Structured, Stable, Since::UNSPECIFIED),
            ("architecture", FreeGraph, Beta, Since::new(11, 1, 0)),
            ("radar", DataChart, Beta, Since::new(11, 6, 0)),
            ("eventmodeling", Structured, Stable, Since::new(11, 15, 0)),
            ("treemap", Hierarchy, Beta, Since::UNSPECIFIED),
            ("venn", DataChart, Beta, Since::new(11, 12, 3)),
            ("ishikawa", Hierarchy, Beta, Since::new(11, 12, 3)),
            ("wardley", DataChart, Beta, Since::new(11, 14, 0)),
            ("cynefin", DataChart, Beta, Since::new(11, 16, 0)),
            ("treeview", Hierarchy, Beta, Since::new(11, 14, 0)),
            ("agentflow", FreeGraph, Stable, Since::new(12, 0, 0)),
        ];
        assert_eq!(table.len(), 33);
        for (stem, paradigm, status, since) in table {
            let kind = registry().get(id(stem)).expect("registered");
            assert_eq!(kind.paradigm(), *paradigm, "{stem} paradigm");
            assert_eq!(kind.status(), *status, "{stem} status");
            assert_eq!(kind.since(), *since, "{stem} since");
        }
    }

    #[test]
    fn beta_kinds_have_a_beta_header_and_are_badged() {
        for kind in registry().all() {
            let has_beta_header = kind.header_keywords().iter().any(|k| k.ends_with("-beta"));
            if kind.status() == SyntaxStatus::Beta {
                assert!(
                    has_beta_header || kind.id().as_str() == "treemap",
                    "{} is beta without a -beta header",
                    kind.id()
                );
            }
        }
        let beta: BTreeSet<_> = registry()
            .all()
            .iter()
            .filter(|k| k.status() == SyntaxStatus::Beta)
            .map(|k| k.display_name())
            .collect();
        // §7.2 gallery: Swimlanes, Use Case, Architecture, Radar, Treemap, Venn, Ishikawa,
        // Wardley Map, Cynefin, TreeView.
        assert_eq!(beta.len(), 10);
    }

    #[test]
    fn gallery_categories_match_spec_7_2() {
        use GalleryCategory::{
            Architecture, DataAndCharts, FlowAndProcess, Planning, SoftwareDesign,
            ThinkingAndStrategy,
        };
        let expect: &[(GalleryCategory, &[&str])] = &[
            (
                FlowAndProcess,
                &[
                    "flowchart",
                    "grid_layout",
                    "swimlane",
                    "agentflow",
                    "block",
                    "journey",
                    "eventmodeling",
                ],
            ),
            (
                SoftwareDesign,
                &[
                    "sequence",
                    "zenuml",
                    "class",
                    "state",
                    "er",
                    "requirement",
                    "usecase",
                ],
            ),
            (Architecture, &["c4", "architecture"]),
            (Planning, &["gantt", "timeline", "kanban", "gitgraph"]),
            (
                DataAndCharts,
                &[
                    "pie", "xychart", "quadrant", "sankey", "radar", "treemap", "venn", "packet",
                ],
            ),
            (
                ThinkingAndStrategy,
                &["mindmap", "ishikawa", "wardley", "cynefin", "treeview"],
            ),
        ];
        let mut total = 0;
        for (category, stems) in expect {
            let got: BTreeSet<_> = registry()
                .all()
                .iter()
                .filter(|k| k.category() == *category)
                .map(|k| k.id().as_str())
                .collect();
            assert_eq!(got, stems.iter().copied().collect(), "{category:?}");
            total += got.len();
        }
        assert_eq!(total, 33);
    }

    #[test]
    fn metadata_is_well_formed() {
        for kind in registry().all() {
            let stem = kind.id().as_str();
            assert!(!kind.display_name().is_empty(), "{stem}");
            assert!(
                kind.docs_url()
                    .starts_with("https://mermaid.js.org/syntax/")
                    && kind.docs_url().ends_with(".html"),
                "{stem} docs url"
            );
            assert!(!kind.defaults().config_key.is_empty());
            assert!(
                kind.since().available_in(Since::DOCS),
                "{stem} newer than docs"
            );
            assert!(
                !kind.synonyms().is_empty(),
                "{stem} has no gallery synonyms"
            );
            for kw in kind.keywords() {
                assert!(
                    !kw.is_empty() && !kw.contains(char::is_whitespace),
                    "{stem}: {kw:?}"
                );
            }
            // Every kind must survive arbitrary text; kinds without a parser say so.
            let pre = alp_mermaid_common::preamble::parse_preamble("anything");
            let cfg = alp_mermaid_common::config::EffectiveConfig::resolve(
                alp_mermaid_common::config::ConfigSources {
                    frontmatter: &serde_json::Value::Null,
                    directives: &serde_json::Value::Null,
                    site: &serde_json::Value::Null,
                },
                &kind.defaults(),
            );
            let input = alp_core::ParseInput {
                src: "anything",
                body_start: 0,
                preamble: &pre,
                config: &cfg,
                base: None,
            };
            let _ = kind.parse(&input);
        }
    }

    #[test]
    fn display_names_are_unique() {
        let names: HashSet<_> = registry().all().iter().map(|k| k.display_name()).collect();
        assert_eq!(names.len(), 33);
    }

    #[test]
    fn get_and_by_header_reject_unknown_input() {
        let reg = registry();
        assert!(reg.get(id("nope")).is_none());
        assert!(reg.by_header("nope").is_none());
        assert!(reg.by_header("").is_none());
        // by_header is exact: no token splitting, no case folding.
        assert!(reg.by_header("flowchart LR").is_none());
        assert!(reg.by_header("Flowchart").is_none());
    }

    proptest! {
        #[test]
        fn detect_never_panics_and_agrees_with_by_header(
            s in ".{0,200}",
            layout in proptest::option::of(".{0,10}"),
        ) {
            let reg = registry();
            let result = reg.detect(&s, layout.as_deref());
            let first = s.split_whitespace().next();
            match (result, first.and_then(|t| reg.by_header(t))) {
                (Detection::Known { id, base }, Some(kind)) => {
                    if let Some(base) = base {
                        prop_assert_eq!(base, kind.id());
                        prop_assert_eq!(id, DiagramTypeId("grid_layout"));
                        prop_assert!(kind.grid_capable());
                        prop_assert_eq!(layout.as_deref(), Some("grid"));
                    } else {
                        prop_assert_eq!(id, kind.id());
                    }
                }
                (Detection::Unknown { .. }, None) => {}
                (got, want) => {
                    prop_assert!(false, "mismatch: {:?} vs {:?}", got, want.map(|k| k.id()));
                }
            }
        }

        #[test]
        fn every_header_keyword_with_any_tail_detects(
            idx in 0..DETECTION_TABLE.len(),
            tail in "[ \t][^\n]{0,40}|",
        ) {
            let (keyword, owner) = DETECTION_TABLE[idx];
            let stmt = format!("{keyword}{tail}");
            prop_assert_eq!(registry().detect(&stmt, None), known(owner));
        }
    }
}
