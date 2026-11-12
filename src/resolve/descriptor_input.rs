#[derive(Debug)]
pub(super) struct Descriptor<'a> {
    pub(super) head: &'a str,
    pub(super) args: Vec<&'a str>,
    pub(super) suffix: &'a str,
}

pub(super) fn parse_descriptor(input: &str) -> Option<Descriptor<'_>> {
    let result = split(input)?;
    let mut pending = result.args.clone();
    while let Some(argument) = pending.pop() {
        pending.extend(split(argument)?.args);
    }
    Some(result)
}

fn split(input: &str) -> Option<Descriptor<'_>> {
    let input = input.trim();
    let open = input.find(['<', '[']).unwrap_or(input.len());
    let (head, rest) = input.split_at(open);
    if head.is_empty()
        || !(matches!(head, "?" | "*")
            || head
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '@')))
    {
        return None;
    }
    let mut args = Vec::new();
    let mut suffix = rest;
    if rest.starts_with('<') {
        let mut depth = 0usize;
        let mut start = 1;
        let mut close = None;
        for (at, ch) in rest.char_indices() {
            match ch {
                '<' => depth += 1,
                '>' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        args.push(rest[start..at].trim());
                        close = Some(at + 1);
                        break;
                    }
                }
                ',' if depth == 1 => {
                    args.push(rest[start..at].trim());
                    start = at + 1;
                }
                _ => {}
            }
        }
        suffix = &rest[close?..];
    }
    let mut remaining = suffix;
    while let Some(next) = remaining.strip_prefix("[]") {
        remaining = next;
    }
    remaining
        .is_empty()
        .then_some(Descriptor { head, args, suffix })
}

pub(super) fn tight_input(input: &str) -> Option<String> {
    parse_descriptor(input)?;
    Some(input.chars().filter(|c| !c.is_whitespace()).collect())
}

pub(super) fn equivalent(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    let (left_marker, left) = parameter(left);
    let (right_marker, right) = parameter(right);
    left_marker == right_marker
        && matches!((tight_input(left), tight_input(right)), (Some(a), Some(b)) if a == b)
}

fn parameter(input: &str) -> (bool, &str) {
    input
        .strip_prefix("this ")
        .map_or((false, input), |s| (true, s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extractor_comment_extras_ac_10_descriptor_inputs() {
        for (tight, spaced) in [
            ("Action<Options,Endpoint>", "Action<Options, Endpoint>"),
            (
                "Action<Options,Func<Endpoint,bool>>",
                "Action<Options, Func<Endpoint, bool>>",
            ),
            (
                "Expression<Func<Options[],Endpoint>>",
                "Expression<Func<Options[], Endpoint>>",
            ),
            ("Custom<Box<A,B>[],C>[][]", "Custom<Box<A, B>[], C>[][]"),
        ] {
            assert!(equivalent(tight, spaced));
            assert_eq!(tight_input(spaced).as_deref(), Some(tight));
        }
        assert!(!equivalent("this Box<A,B>", "Box<A, B>"));
        assert!(equivalent("this Box<A,B>", "this Box<A, B>"));
        for invalid in [
            "",
            "Ab cd",
            "Box<>",
            "Box<A,>",
            "Box<,A>",
            "Box<A",
            "Box<A>>",
            "Box<A>tail",
            "Box<Ab cd>",
            "Box<A][>",
            "A][",
            "Box<Bad<>>",
            "Box<A, Bad<B,>>",
        ] {
            assert!(parse_descriptor(invalid).is_none(), "{invalid}");
            assert!(tight_input(invalid).is_none(), "{invalid}");
        }
    }
}
