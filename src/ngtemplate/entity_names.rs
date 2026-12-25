mod part1;
mod part2;
mod part3;
mod part4;

const PARTS: &[&[(&str, &str)]] = &[
    part1::ENTRIES,
    part2::ENTRIES,
    part3::ENTRIES,
    part4::ENTRIES,
];

pub(super) fn lookup(name: &str) -> Option<&'static str> {
    let part = PARTS.iter().find(|part| name <= part.last().unwrap().0)?;
    part.binary_search_by_key(&name, |(key, _)| key)
        .ok()
        .map(|i| part[i].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angular_literal_entities_ac_2_pinned_named_values() {
        let entries: Vec<_> = PARTS.iter().flat_map(|p| p.iter()).collect();
        assert_eq!(entries.len(), 2126);
        assert!(entries.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(
            PARTS
                .iter()
                .map(|p| (p[0].0, p.last().unwrap().0))
                .collect::<Vec<_>>(),
            [
                ("AElig", "abreve"),
                ("ac", "laquo"),
                ("larr", "sfr"),
                ("sfrown", "zwnj")
            ]
        );
        assert_eq!(lookup("nbsp"), Some("\u{a0}"));
        assert_eq!(lookup("NotEqualTilde"), Some("\u{2242}\u{338}"));
        assert_eq!(lookup("Afr"), Some("\u{1d504}"));
        assert_eq!(lookup("ngsp"), Some("\u{e500}"));
        assert_eq!(lookup("frac12"), Some("½"));
        assert_eq!(lookup("NoSuchEntity"), None);
        assert_eq!(lookup("notEqualTilde"), None);
    }
}
