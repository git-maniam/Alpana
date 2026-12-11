//! Lexical facts of Event Modeling, checked against the grammar of Mermaid 12.3's
//! `@mermaid-js/parser` (`eventmodeling` language): keywords, frame types, identifiers, frame
//! numbers and data types.

/// The kind of a time frame (`ui`, `pcr`/`processor`, `cmd`/`command`, `rmo`/`readmodel`,
/// `evt`/`event`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameType {
    /// A screen or other user interface.
    Ui,
    /// An automation (processor).
    Processor,
    /// A command.
    Command,
    /// A read model.
    ReadModel,
    /// An event.
    Event,
}

/// The default swimlane family of a frame type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    /// UI and processors (`UI/Automation`).
    Ui,
    /// Commands and read models (`Command/Read Model`).
    Command,
    /// Events (`Events`).
    Events,
}

impl Group {
    /// All groups, top lane first.
    pub const ALL: [Group; 3] = [Group::Ui, Group::Command, Group::Events];

    /// The label of the default lane of this group (Mermaid's own).
    pub fn label(self) -> &'static str {
        match self {
            Group::Ui => "UI/Automation",
            Group::Command => "Command/Read Model",
            Group::Events => "Events",
        }
    }

    /// The label prefix of a namespace lane of this group (Mermaid's own).
    pub fn prefix(self) -> &'static str {
        match self {
            Group::Ui => "UI/A: ",
            Group::Command => "C/RM: ",
            Group::Events => "Stream: ",
        }
    }
}

impl FrameType {
    /// Palette order.
    pub const ALL: [FrameType; 5] = [
        FrameType::Ui,
        FrameType::Processor,
        FrameType::Command,
        FrameType::ReadModel,
        FrameType::Event,
    ];

    /// The type spelled by `word` (compact or long), case-sensitive.
    pub fn parse(word: &str) -> Option<FrameType> {
        Some(match word {
            "ui" => FrameType::Ui,
            "pcr" | "processor" => FrameType::Processor,
            "cmd" | "command" => FrameType::Command,
            "rmo" | "readmodel" => FrameType::ReadModel,
            "evt" | "event" => FrameType::Event,
            _ => return None,
        })
    }

    /// The compact spelling (`cmd`).
    pub fn compact(self) -> &'static str {
        match self {
            FrameType::Ui => "ui",
            FrameType::Processor => "pcr",
            FrameType::Command => "cmd",
            FrameType::ReadModel => "rmo",
            FrameType::Event => "evt",
        }
    }

    /// The relaxed spelling (`command`).
    pub fn long(self) -> &'static str {
        match self {
            FrameType::Ui => "ui",
            FrameType::Processor => "processor",
            FrameType::Command => "command",
            FrameType::ReadModel => "readmodel",
            FrameType::Event => "event",
        }
    }

    /// The spelling in the notation of the file.
    pub fn word(self, relaxed: bool) -> &'static str {
        if relaxed {
            self.long()
        } else {
            self.compact()
        }
    }

    /// The name shown in the palette and inspector.
    pub fn name(self) -> &'static str {
        match self {
            FrameType::Ui => "UI",
            FrameType::Processor => "Processor",
            FrameType::Command => "Command",
            FrameType::ReadModel => "Read model",
            FrameType::Event => "Event",
        }
    }

    /// The swimlane family.
    pub fn group(self) -> Group {
        match self {
            FrameType::Ui | FrameType::Processor => Group::Ui,
            FrameType::Command | FrameType::ReadModel => Group::Command,
            FrameType::Event => Group::Events,
        }
    }

    /// The entity name a new frame of this type starts with.
    pub fn default_entity(self) -> &'static str {
        match self {
            FrameType::Ui => "Screen",
            FrameType::Processor => "Processor",
            FrameType::Command => "Command",
            FrameType::ReadModel => "ReadModel",
            FrameType::Event => "Event",
        }
    }

    /// The types a frame of this type may receive input from (Mermaid's validator, which the
    /// renderer does not run): a command from a UI or processor, an event from a command, a
    /// read model from an event, a processor from a read model, a UI from a read model.
    pub fn accepts_from(self, source: FrameType) -> bool {
        match self {
            FrameType::Command => matches!(source, FrameType::Ui | FrameType::Processor),
            FrameType::Event => source == FrameType::Command,
            FrameType::ReadModel => source == FrameType::Event,
            FrameType::Processor | FrameType::Ui => source == FrameType::ReadModel,
        }
    }

    /// What the validator says a frame of this type receives input from.
    pub fn expects(self) -> &'static str {
        match self {
            FrameType::Command => "a UI or processor",
            FrameType::Event => "a command",
            FrameType::ReadModel => "an event",
            FrameType::Processor | FrameType::Ui => "a read model",
        }
    }
}

/// The data types of a backtick prefix.
pub const DATA_TYPES: [&str; 8] = [
    "json", "jsobj", "figma", "salt", "uri", "md", "html", "text",
];

/// Every keyword of the grammar. None of them is an entity or data name.
pub const KEYWORDS: &[&str] = &[
    "eventmodeling",
    "tf",
    "timeframe",
    "rf",
    "resetframe",
    "rmo",
    "readmodel",
    "ui",
    "cmd",
    "command",
    "evt",
    "event",
    "pcr",
    "processor",
    "entity",
    "data",
    "note",
    "gwt",
    "given",
    "when",
    "then",
    "title",
    "json",
    "jsobj",
    "figma",
    "salt",
    "uri",
    "md",
    "html",
    "text",
];

/// Largest accepted inline value or data block body, in bytes.
pub const MAX_VALUE: usize = 1 << 20;

/// True for a grammar keyword.
pub fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word)
}

/// True for `[_a-zA-Z][_a-zA-Z0-9]*` (Mermaid's `\w` is ASCII).
pub fn is_word(s: &str) -> bool {
    let mut b = s.bytes();
    b.next().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// True for an identifier that is not a keyword (a data name, an entity part).
pub fn is_name(s: &str) -> bool {
    is_word(s) && !is_keyword(s)
}

/// True for a qualified entity name: names joined by single dots.
pub fn is_entity(s: &str) -> bool {
    !s.is_empty() && s.split('.').all(is_name)
}

/// True for one to three ASCII digits.
pub fn is_frame_number(s: &str) -> bool {
    (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

/// Mermaid reads a namespace only from a name of exactly two parts.
pub fn split_entity(s: &str) -> (Option<&str>, &str) {
    let mut parts = s.split('.');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(ns), Some(name), None) => (Some(ns), name),
        _ => (None, s),
    }
}

/// `ns.name` or `name`.
pub fn join_entity(ns: Option<&str>, name: &str) -> String {
    match ns {
        Some(ns) if !ns.is_empty() => format!("{ns}.{name}"),
        _ => name.to_owned(),
    }
}

/// The text of a frame number as the user typed it, padded with zeros to `width` digits.
pub fn pad_number(n: u32, width: usize) -> String {
    format!("{n:0width$}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_round_trip_through_both_spellings() {
        for t in FrameType::ALL {
            assert_eq!(FrameType::parse(t.compact()), Some(t));
            assert_eq!(FrameType::parse(t.long()), Some(t));
        }
        assert_eq!(FrameType::parse("UI"), None);
    }

    #[test]
    fn names_follow_the_lexer() {
        assert!(is_entity("Cart.InventoryChanged"));
        assert!(is_entity("_a1"));
        assert!(!is_entity("evt"));
        assert!(!is_entity("A..B"));
        assert!(!is_entity("My-Name"));
        assert!(!is_entity("Caf\u{e9}"));
        assert!(is_frame_number("007") && !is_frame_number("0007") && !is_frame_number(""));
        assert_eq!(split_entity("A.B"), (Some("A"), "B"));
        assert_eq!(split_entity("A.B.C"), (None, "A.B.C"));
        assert_eq!(split_entity("A"), (None, "A"));
    }
}
