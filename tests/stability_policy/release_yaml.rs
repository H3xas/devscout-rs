use std::collections::BTreeMap;
use yaml_rust2::parser::{Event, MarkedEventReceiver, Parser};
use yaml_rust2::scanner::{Marker, TScalarStyle};

#[derive(Debug, Clone)]
pub(super) struct Node {
    pub line: usize,
    pub value: Value,
    style: Option<TScalarStyle>,
}

#[derive(Debug, Clone)]
pub(super) enum Value {
    Scalar(String),
    Sequence(Vec<Node>),
    Mapping(BTreeMap<String, Node>),
}

impl Node {
    pub fn error(&self, reason: &str) -> String {
        format!("release.yml:{}: {reason}", self.line)
    }
    pub fn scalar(&self) -> Result<&str, String> {
        match &self.value {
            Value::Scalar(s) => Ok(s),
            _ => Err(self.error("expected scalar string")),
        }
    }
    pub fn literal_string(&self) -> Result<&str, String> {
        let value = self.scalar()?;
        if self.style == Some(TScalarStyle::Plain)
            && !matches!(
                yaml_rust2::Yaml::from_str(value),
                yaml_rust2::Yaml::String(_)
            )
        {
            return Err(self.error("matrix include values must be literal strings"));
        }
        Ok(value)
    }
    pub fn map(&self) -> Result<&BTreeMap<String, Node>, String> {
        match &self.value {
            Value::Mapping(m) => Ok(m),
            _ => Err(self.error("expected mapping")),
        }
    }
    pub fn sequence(&self) -> Result<&[Node], String> {
        match &self.value {
            Value::Sequence(s) if !s.is_empty() => Ok(s),
            _ => Err(self.error("expected nonempty sequence")),
        }
    }
    pub fn field(&self, key: &str) -> Result<&Node, String> {
        self.map()?
            .get(key)
            .ok_or_else(|| self.error(&format!("missing {key}")))
    }
    pub fn keys(&self, allowed: &[&str]) -> Result<(), String> {
        for key in self.map()?.keys() {
            if !allowed.contains(&key.as_str()) {
                return Err(self.error(&format!("unsupported key {key}")));
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Events(Vec<(Event, Marker)>);
impl MarkedEventReceiver for Events {
    fn on_event(&mut self, event: Event, marker: Marker) {
        self.0.push((event, marker));
    }
}

fn node(events: &[(Event, Marker)], cursor: &mut usize) -> Result<Node, String> {
    let (event, marker) = events.get(*cursor).ok_or("release.yml: truncated node")?;
    let line = marker.line();
    let error = |reason: &str| format!("release.yml:{line}: {reason}");
    *cursor += 1;
    let value = match event {
        Event::Scalar(s, style, 0, None) => {
            if *style == TScalarStyle::Plain
                && (s.is_empty() || matches!(s.as_str(), "null" | "Null" | "NULL" | "~"))
            {
                return Err(error("null scalar is unsupported"));
            }
            Value::Scalar(s.clone())
        }
        Event::SequenceStart(0, None) => {
            let mut values = Vec::new();
            while !matches!(events.get(*cursor), Some((Event::SequenceEnd, _))) {
                values.push(node(events, cursor)?);
            }
            *cursor += 1;
            Value::Sequence(values)
        }
        Event::MappingStart(0, None) => {
            let mut values = BTreeMap::new();
            while !matches!(events.get(*cursor), Some((Event::MappingEnd, _))) {
                let key = node(events, cursor)?;
                let name = key.scalar()?.to_string();
                if name == "<<" || name.contains("${{") {
                    return Err(key.error("merge keys and dynamic structural keys are unsupported"));
                }
                let value = node(events, cursor)?;
                if values.insert(name.clone(), value).is_some() {
                    return Err(key.error(&format!("duplicate key {name}")));
                }
            }
            *cursor += 1;
            Value::Mapping(values)
        }
        _ => {
            return Err(error(
                "unsupported YAML event (anchors, aliases and tags are forbidden)",
            ))
        }
    };
    let style = match event {
        Event::Scalar(_, style, _, _) => Some(*style),
        _ => None,
    };
    Ok(Node { line, value, style })
}

pub(super) fn parse(source: &str) -> Result<Node, String> {
    let mut events = Events::default();
    Parser::new_from_str(source)
        .load(&mut events, true)
        .map_err(|e| format!("release.yml: YAML parse error: {e}"))?;
    let mut cursor = 0;
    for expected in [Event::StreamStart, Event::DocumentStart] {
        if events.0.get(cursor).map(|v| &v.0) != Some(&expected) {
            return Err("release.yml: expected one nonempty document".to_string());
        }
        cursor += 1;
    }
    let root = node(&events.0, &mut cursor)?;
    root.map()?;
    if events.0.get(cursor).map(|v| &v.0) != Some(&Event::DocumentEnd)
        || events.0.get(cursor + 1).map(|v| &v.0) != Some(&Event::StreamEnd)
        || cursor + 2 != events.0.len()
    {
        return Err("release.yml: expected exactly one complete document".to_string());
    }
    Ok(root)
}
