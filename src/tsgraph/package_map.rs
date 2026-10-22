use super::modes::Mode;
use super::packages::OrderedValue;

pub(super) enum MapMatch {
    NotMatched,
    NoCondition,
    Targets(Vec<String>),
}

pub(super) fn exports(
    map: &OrderedValue,
    subpath: &str,
    usage: &str,
    mode: Mode,
    custom: &[String],
) -> MapMatch {
    if let Some(object) = map.as_object() {
        if object.iter().any(|(key, _)| key.starts_with('.')) {
            return select_key(map, subpath, usage, mode, custom);
        }
    }
    if subpath != "." {
        return MapMatch::NotMatched;
    }
    target(map, "", usage, mode, custom)
}

pub(super) fn imports(
    map: &OrderedValue,
    spec: &str,
    usage: &str,
    mode: Mode,
    custom: &[String],
) -> MapMatch {
    select_key(map, spec, usage, mode, custom)
}

fn select_key(
    map: &OrderedValue,
    spec: &str,
    usage: &str,
    mode: Mode,
    custom: &[String],
) -> MapMatch {
    let Some(object) = map.as_object() else {
        return MapMatch::NotMatched;
    };
    if let Some(value) = object.get(spec) {
        return target(value, "", usage, mode, custom);
    }
    let mut candidates = Vec::new();
    for (key, value) in object.iter() {
        if let Some(star) = key.find('*') {
            let (prefix, suffix) = (&key[..star], &key[star + 1..]);
            if spec.starts_with(prefix)
                && spec.ends_with(suffix)
                && spec.len() >= prefix.len() + suffix.len()
            {
                candidates.push((
                    prefix.len(),
                    suffix.len(),
                    &spec[prefix.len()..spec.len() - suffix.len()],
                    value,
                ));
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    if let Some((_, _, capture, value)) = candidates.first() {
        target(value, capture, usage, mode, custom)
    } else {
        MapMatch::NotMatched
    }
}

fn target(
    value: &OrderedValue,
    capture: &str,
    usage: &str,
    mode: Mode,
    custom: &[String],
) -> MapMatch {
    match value {
        OrderedValue::Null => MapMatch::NoCondition,
        OrderedValue::String(path) => {
            if path.starts_with("./") && (refused(&path[2..]) || refused(capture)) {
                return MapMatch::Targets(Vec::new());
            }
            let substituted = if path.contains('*') {
                path.replace('*', capture)
            } else if !capture.is_empty() && path.ends_with('/') {
                format!("{path}{capture}")
            } else {
                path.clone()
            };
            MapMatch::Targets(vec![substituted])
        }
        OrderedValue::Array(values) => {
            let mut targets = None;
            for value in values {
                if let MapMatch::Targets(more) = target(value, capture, usage, mode, custom) {
                    targets.get_or_insert_with(Vec::new).extend(more);
                }
            }
            targets.map_or(MapMatch::NoCondition, MapMatch::Targets)
        }
        OrderedValue::Object(object) => {
            let mut targets = None;
            for (condition, value) in object.iter() {
                let matches = condition != "types"
                    && (condition == "default"
                        || condition == usage
                        || condition == "node" && mode != Mode::Bundler
                        || custom.iter().any(|extra| extra == condition));
                if matches {
                    if let MapMatch::Targets(more) = target(value, capture, usage, mode, custom) {
                        targets.get_or_insert_with(Vec::new).extend(more);
                    }
                }
            }
            targets.map_or(MapMatch::NoCondition, MapMatch::Targets)
        }
        OrderedValue::Bool(_) | OrderedValue::Number(_) => MapMatch::NoCondition,
    }
}

// TypeScript refuses a `./` target, or a capture, that holds one of these
// segments before it probes any file. A refused target still counts as
// matched, so the walk goes on past it, and a map whose only targets are
// refused reports a missing target rather than no matching condition.
fn refused(path: &str) -> bool {
    path.split(['/', '\\'])
        .any(|segment| matches!(segment, "." | ".." | "node_modules"))
}

#[cfg(test)]
mod tests;
