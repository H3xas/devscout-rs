//! The one reader of `SCOUT_EXPERIMENTAL`, the switch that turns Experimental
//! surfaces on.
//!
//! One value grammar serves every Experimental surface, so a later surface
//! reads the same parser rather than inventing a second spelling. Only an
//! Experimental surface calls the parser, so a malformed value cannot change
//! the answer of any other verb.

use std::ffi::OsStr;

/// The switch variable's name.
pub const VARIABLE: &str = "SCOUT_EXPERIMENTAL";

/// The one refusal a malformed value gets, from every Experimental surface.
/// It never repeats the value, so a control character inside it cannot reach
/// the output.
pub const MALFORMED: &str = "error: SCOUT_EXPERIMENTAL must be a comma-separated list of lowercase names, for example SCOUT_EXPERIMENTAL=at";

/// What a `SCOUT_EXPERIMENTAL` value says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    /// Unset or empty: every Experimental surface stays off.
    Off,
    /// The value is not a comma-separated list of lower-case names.
    Malformed,
    /// The well-formed list, in the order the value spells it.
    Names(Vec<String>),
}

impl Switch {
    /// Parses a variable value. `None` is an unset variable.
    pub fn parse(value: Option<&OsStr>) -> Switch {
        let Some(value) = value else {
            return Switch::Off;
        };
        let Some(value) = value.to_str() else {
            return Switch::Malformed;
        };
        if value.is_empty() {
            return Switch::Off;
        }
        let mut names = Vec::new();
        for part in value.split(',') {
            if !is_name(part) {
                return Switch::Malformed;
            }
            names.push(part.to_string());
        }
        Switch::Names(names)
    }

    /// Whether the value names `surface`. A malformed value names nothing.
    pub fn allows(&self, surface: &str) -> bool {
        match self {
            Switch::Names(names) => names.iter().any(|name| name == surface),
            Switch::Off | Switch::Malformed => false,
        }
    }
}

// `[a-z][a-z0-9-]*`, the spelling every surface name here already uses. A
// space, an upper-case letter or an empty part between two commas is not a
// name, so the whole value is refused rather than read as the names it might
// have meant.
fn is_name(part: &str) -> bool {
    let mut chars = part.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    fn parse(value: &str) -> Switch {
        Switch::parse(Some(&OsString::from(value)))
    }

    #[test]
    fn enclosing_declaration_ac_10_an_unset_or_empty_value_turns_everything_off() {
        assert_eq!(Switch::parse(None), Switch::Off);
        assert_eq!(parse(""), Switch::Off);
        assert!(!Switch::Off.allows("at"));
    }

    #[test]
    fn enclosing_declaration_ac_10_a_name_turns_only_its_own_surface_on() {
        assert!(parse("at").allows("at"));
        assert!(parse("x,at").allows("at"));
        assert!(parse("at,future-name").allows("at"));
        assert!(parse("future-name,at").allows("future-name"));
        assert!(!parse("x").allows("at"));
        assert!(!parse("future-name").allows("at"));
    }

    #[test]
    fn enclosing_declaration_ac_10_each_malformed_value_is_one_refusal() {
        for value in ["at,", ",at", "AT", "at x", "at,,x", " at", "1at", "-at"] {
            assert_eq!(parse(value), Switch::Malformed, "{value}");
            assert!(!parse(value).allows("at"), "{value}");
        }
        // A trailing hyphen is part of a well-formed name, so the value reads
        // as one name and simply turns nothing on.
        assert_eq!(parse("at-"), Switch::Names(vec!["at-".to_string()]));
    }

    #[cfg(unix)]
    #[test]
    fn enclosing_declaration_ac_10_a_value_that_is_not_text_is_refused() {
        use std::os::unix::ffi::OsStringExt as _;
        let not_unicode = OsString::from_vec(vec![b'a', 0xff]);
        assert_eq!(Switch::parse(Some(&not_unicode)), Switch::Malformed);
    }
}
