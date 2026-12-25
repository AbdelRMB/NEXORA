//! YAML read as JSON. An alias (`*name`) is refused: a few lines of them can
//! stand for gigabytes.

use serde_json::{Map, Number, Value};
use yaml_rust2::parser::{Event, MarkedEventReceiver, Parser};
use yaml_rust2::scanner::{Marker, TScalarStyle};

/// Values inside one another at most.
const MAX_DEPTH: usize = 100;

/// A list or a map being read.
enum Open {
    List(Vec<Value>),
    /// With the key whose value comes next.
    Map(Map<String, Value>, Option<String>),
}

#[derive(Default)]
struct Reader {
    open: Vec<Open>,
    done: Option<Value>,
    refused: bool,
}

impl Reader {
    fn put(&mut self, value: Value) {
        match self.open.last_mut() {
            Some(Open::List(list)) => list.push(value),
            Some(Open::Map(map, key)) => match key.take() {
                Some(key) => {
                    map.insert(key, value);
                }
                None => {
                    *key = Some(match value {
                        Value::String(s) => s,
                        // `200:` is a number, and the name of a response.
                        other => other.to_string(),
                    });
                }
            },
            // Only the first document counts.
            None => self.done = self.done.take().or(Some(value)),
        }
    }

    fn start(&mut self, open: Open) {
        self.refused |= self.open.len() >= MAX_DEPTH;
        if !self.refused {
            self.open.push(open);
        }
    }
}

/// A scalar without quotes.
fn plain(text: &str) -> Value {
    match text {
        "" | "~" | "null" | "Null" | "NULL" => Value::Null,
        "true" | "True" | "TRUE" => Value::Bool(true),
        "false" | "False" | "FALSE" => Value::Bool(false),
        _ => {
            let number = text
                .parse::<i64>()
                .ok()
                .map(Number::from)
                .or_else(|| text.parse::<f64>().ok().and_then(Number::from_f64));
            // `1.10` stays as it is written: a version is not a number.
            match number {
                Some(n) if n.to_string() == text => Value::Number(n),
                _ => Value::String(text.to_string()),
            }
        }
    }
}

impl MarkedEventReceiver for Reader {
    fn on_event(&mut self, event: Event, _: Marker) {
        if self.refused {
            return;
        }
        match event {
            Event::Alias(_) => self.refused = true,
            Event::Scalar(text, TScalarStyle::Plain, _, None) => self.put(plain(&text)),
            Event::Scalar(text, ..) => self.put(Value::String(text)),
            Event::SequenceStart(..) => self.start(Open::List(Vec::new())),
            Event::MappingStart(..) => self.start(Open::Map(Map::new(), None)),
            Event::SequenceEnd | Event::MappingEnd => {
                if let Some(open) = self.open.pop() {
                    self.put(match open {
                        Open::List(list) => Value::Array(list),
                        Open::Map(map, _) => Value::Object(map),
                    });
                }
            }
            _ => {}
        }
    }
}

/// The first document of `text`; `None` when it is not valid YAML.
pub(crate) fn read(text: &str) -> Option<Value> {
    let mut reader = Reader::default();
    Parser::new_from_str(text).load(&mut reader, false).ok()?;
    if reader.refused { None } else { reader.done }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::read;

    #[test]
    fn yaml_becomes_json() {
        let text = "a: 1\nb: [x, 'true', true, ~]\n200:\n  c: 1.10\n  d: |\n    two\n    lines\n";
        assert_eq!(
            read(text).unwrap(),
            json!({"a": 1, "b": ["x", "true", true, null], "200": {"c": "1.10", "d": "two\nlines\n"}})
        );
    }

    #[test]
    fn what_could_grow_or_nest_without_end_is_refused() {
        assert_eq!(read("a: &x [1, 2]\nb: *x\n"), None);
        assert_eq!(read(&"[".repeat(5000)), None);
        assert_eq!(read("a: [1"), None);
        let nested = format!("{}{}", "[".repeat(200), "]".repeat(200));
        assert_eq!(read(&nested), None);
    }
}
