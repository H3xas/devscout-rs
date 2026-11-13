use serde_json::Value;

pub(super) struct Coordinates {
    original: Vec<usize>,
    written: Vec<usize>,
    insertions: Vec<(usize, usize)>,
}

fn starts(source: &str) -> Vec<usize> {
    let mut lines = vec![0];
    let mut offset = 0;
    for ch in source.chars() {
        offset += ch.len_utf16() * 2;
        if ch == '\n' {
            lines.push(offset);
        }
    }
    lines
}

impl Coordinates {
    pub(super) fn insert(source: &str, edits: &[(usize, &str)]) -> (String, Self) {
        let mut output = String::new();
        let mut previous = 0;
        let mut insertions = Vec::new();
        for &(at, text) in edits {
            assert!(at >= previous && source.is_char_boundary(at));
            output.push_str(&source[previous..at]);
            let offset = output.encode_utf16().count() * 2;
            insertions.push((offset, text.encode_utf16().count() * 2));
            output.push_str(text);
            previous = at;
        }
        output.push_str(&source[previous..]);
        let map = Self {
            original: starts(source),
            written: starts(&output),
            insertions,
        };
        (output, map)
    }

    pub(super) fn offset(&self, at: usize) -> usize {
        let mut removed = 0;
        for &(start, size) in &self.insertions {
            if at < start {
                break;
            }
            if at <= start + size {
                return start - removed;
            }
            removed += size;
        }
        at - removed
    }

    fn point(&self, row: usize, column: usize) -> (usize, usize) {
        let offset = self.offset(self.written[row] + column);
        let row = self.original.partition_point(|&start| start <= offset) - 1;
        (row, offset - self.original[row])
    }

    fn line(&self, line: &mut Value) {
        let Some(n) = line.as_u64() else { return };
        if n > 0 {
            *line = Value::from(self.point(n as usize - 1, 0).0 + 1);
        }
    }

    fn array_point(&self, point: &mut Value) {
        if let Some(p) = point.as_array_mut() {
            assert_eq!(p.len(), 2);
            let (row, col) = self.point(
                p[0].as_u64().unwrap() as usize,
                p[1].as_u64().unwrap() as usize,
            );
            p[0] = row.into();
            p[1] = col.into();
        }
    }

    pub(super) fn facts(&self, value: &mut Value) {
        match value {
            Value::Array(values) => values.iter_mut().for_each(|v| self.facts(v)),
            Value::Object(fields) => {
                if let (Some(line), Some(column)) = (
                    fields.get("line").and_then(Value::as_u64),
                    fields.get("column").and_then(Value::as_u64),
                ) {
                    let (row, col) = self.point(line as usize - 1, column as usize);
                    fields.insert("line".into(), (row + 1).into());
                    fields.insert("column".into(), col.into());
                    return;
                }
                for (key, field) in fields.iter_mut() {
                    match key.as_str() {
                        "line" | "name_line" | "end_line" | "nameLine" | "endLine" => {
                            self.line(field)
                        }
                        "lines" => field
                            .as_array_mut()
                            .unwrap()
                            .iter_mut()
                            .for_each(|v| self.line(v)),
                        "at" | "start_at" | "end_at" | "startAt" | "endAt" | "start" | "end"
                            if field.is_array() =>
                        {
                            self.array_point(field)
                        }
                        "ats" => field
                            .as_array_mut()
                            .unwrap()
                            .iter_mut()
                            .for_each(|p| self.array_point(p)),
                        _ => self.facts(field),
                    }
                }
                // Rust stores per-segment positions only for multiline paths;
                // removing inserted newlines restores that coordinate layout.
                if fields.contains_key("role") && fields.contains_key("path") {
                    if let (Some(line), Some(lines)) = (
                        fields.get("line"),
                        fields.get("lines").and_then(Value::as_array),
                    ) {
                        if lines.iter().all(|value| value == line) {
                            fields.remove("lines");
                            fields.remove("ats");
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn difference(left: &Value, right: &Value, path: &str) -> Option<String> {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) if a.keys().eq(b.keys()) => a
            .iter()
            .find_map(|(k, v)| difference(v, &b[k], &format!("{path}.{k}"))),
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a
            .iter()
            .zip(b)
            .enumerate()
            .find_map(|(i, (a, b))| difference(a, b, &format!("{path}[{i}]"))),
        _ if left == right => None,
        _ => Some(format!("{path}: expected {left}; got {right}")),
    }
}

#[test]
fn extractor_comment_extras_ac_7_utf16_coordinates() {
    let source = "😀a\r\nbé\nc";
    let (written, map) = Coordinates::insert(source, &[(4, "/*😀*/"), (8, "//c\n"), (11, "/*x*/")]);
    assert!(written.contains("\r\n"));
    let mut facts = serde_json::json!({"at":[0,18],"extent":{"start":[2,0],"end":[3,12]},"line":4,"arg_count":4,"index":2});
    map.facts(&mut facts);
    assert_eq!(
        facts,
        serde_json::json!({"at":[0,6],"extent":{"start":[1,2],"end":[2,2]},"line":3,"arg_count":4,"index":2})
    );
}

#[test]
fn extractor_comment_extras_ac_7_multiline_path_coordinates() {
    let source = "fn f(){ helpers::empty(); }";
    let (written, map) = Coordinates::insert(source, &[(source.find("empty").unwrap(), "// ,\n")]);
    let mut actual = super::insertion::facts(&written, "rs");
    assert!(actual["fragment"]["sites"][0].get("ats").is_some());
    map.facts(&mut actual);
    assert_eq!(actual, super::insertion::facts(source, "rs"));
}
