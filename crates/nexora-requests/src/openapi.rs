//! Reading the requests an `OpenAPI` (3.x) or Swagger (2.0) description
//! offers, in JSON or YAML. Nothing outside the file is read.

use std::path::{Path, PathBuf};

use nexora_core::{AppError, ErrorCode};
use serde_json::{Map, Value, json};

use crate::model::{Draft, METHODS};
use crate::store::MAX_REQUESTS;

/// Bytes of a description at most.
pub const MAX_DESCRIPTION: u64 = 5 * 1024 * 1024;
/// How far `$ref` and the schemas are followed.
const MAX_DEPTH: usize = 6;
/// Folders of a project where a description usually is.
const FOLDERS: &[&str] = &["", "api", "docs", "doc", "spec", "openapi", "public"];
/// Its usual names.
const NAMES: &[&str] = &["openapi", "swagger", "api"];

/// The descriptions found at the usual places of a project, as paths from
/// `root`, with `/`.
#[must_use]
pub fn descriptions(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for folder in FOLDERS {
        for name in NAMES {
            for ending in ["yaml", "yml", "json"] {
                let file: PathBuf = [folder.to_string(), format!("{name}.{ending}")]
                    .iter()
                    .filter(|p| !p.is_empty())
                    .collect();
                // A link is not followed: it could lead out of the project.
                let plain = std::fs::symlink_metadata(root.join(&file)).is_ok_and(|m| m.is_file());
                if plain {
                    out.push(file.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    out
}

fn wrong() -> AppError {
    AppError::new(ErrorCode::RequestDescriptionInvalid)
}

/// The value `$ref` points to, in the same file only.
fn resolved<'a>(root: &'a Value, value: &'a Value) -> &'a Value {
    let mut value = value;
    for _ in 0..MAX_DEPTH {
        let Some(target) = value.get("$ref").and_then(Value::as_str) else {
            return value;
        };
        let Some(found) = target.strip_prefix('#').and_then(|p| root.pointer(p)) else {
            return &Value::Null;
        };
        value = found;
    }
    &Value::Null
}

/// An example of what `schema` describes.
fn example(root: &Value, schema: &Value, depth: usize) -> Value {
    let schema = resolved(root, schema);
    if let Some(given) = schema.get("example").or_else(|| schema.get("default")) {
        return given.clone();
    }
    if let Some(first) = schema
        .pointer("/enum/0")
        .or_else(|| schema.pointer("/examples/0"))
    {
        return first.clone();
    }
    if depth >= MAX_DEPTH {
        return Value::Null;
    }
    if let Some(parts) = schema.get("allOf").and_then(Value::as_array) {
        let mut all = Map::new();
        for part in parts {
            if let Value::Object(fields) = example(root, part, depth + 1) {
                all.extend(fields);
            }
        }
        return Value::Object(all);
    }
    if let Some(first) = schema.pointer("/oneOf/0").or_else(|| schema.pointer("/anyOf/0")) {
        return example(root, first, depth + 1);
    }
    // OpenAPI 3.1: `type` can be a list.
    let kind = schema
        .get("type")
        .and_then(|t| t.as_str().or_else(|| t.get(0).and_then(Value::as_str)));
    match kind {
        Some("string") => json!(""),
        Some("integer" | "number") => json!(0),
        Some("boolean") => json!(false),
        Some("array") => match schema.get("items") {
            Some(items) => json!([example(root, items, depth + 1)]),
            None => json!([]),
        },
        _ => match schema.get("properties").and_then(Value::as_object) {
            Some(fields) => Value::Object(
                fields
                    .iter()
                    // Given by the server.
                    .filter(|(_, v)| resolved(root, v).get("readOnly") != Some(&Value::Bool(true)))
                    .map(|(k, v)| (k.clone(), example(root, v, depth + 1)))
                    .collect(),
            ),
            None => json!({}),
        },
    }
}

/// `text` as the name of a variable.
fn variable(text: &str) -> String {
    let mut out: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if !out.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        out.insert(0, '_');
    }
    out
}

/// `/a/{id}` with a variable instead of each parameter.
fn path_of(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some((before, after)) = rest.split_once('{') {
        let Some((name, end)) = after.split_once('}') else {
            break;
        };
        out.push_str(before);
        out.push_str("{{");
        out.push_str(&variable(name));
        out.push_str("}}");
        rest = end;
    }
    out + rest
}

/// The address the paths start from.
fn base(root: &Value) -> String {
    let text = |p: &str| root.pointer(p).and_then(Value::as_str).unwrap_or_default();
    let server = if root.get("swagger").is_some() {
        let host = text("/host");
        let scheme = Some(text("/schemes/0"))
            .filter(|s| !s.is_empty())
            .unwrap_or("https");
        if host.is_empty() {
            format!("{{{{BASE_URL}}}}{}", text("/basePath"))
        } else {
            format!("{scheme}://{host}{}", text("/basePath"))
        }
    } else {
        let url = text("/servers/0/url");
        // `/v1`: from the address of the description, unknown here.
        if url.starts_with("http://") || url.starts_with("https://") {
            path_of(url)
        } else {
            format!("{{{{BASE_URL}}}}{}", path_of(url))
        }
    };
    server.trim_end_matches('/').to_string()
}

/// The headers of the first way to identify oneself that `operation` accepts,
/// their secret in a variable.
fn credentials(root: &Value, operation: &Value) -> Vec<String> {
    let asked = operation.get("security").or_else(|| root.get("security"));
    let Some(first) = asked.and_then(|s| s.get(0)).and_then(Value::as_object) else {
        return Vec::new();
    };
    let schemes = root
        .pointer("/components/securitySchemes")
        .or_else(|| root.get("securityDefinitions"));
    first
        .keys()
        .filter_map(|name| {
            let scheme = resolved(root, schemes?.get(name)?);
            let text = |k: &str| scheme.get(k).and_then(Value::as_str).unwrap_or_default();
            match (text("type"), text("in")) {
                ("apiKey", "header") => Some(format!("{}: {{{{{}}}}}", text("name"), variable(name))),
                ("http", _) if text("scheme").eq_ignore_ascii_case("basic") => {
                    Some("Authorization: Basic {{BASIC_AUTH}}".to_string())
                }
                ("basic", _) => Some("Authorization: Basic {{BASIC_AUTH}}".to_string()),
                ("http" | "oauth2" | "openIdConnect", _) => {
                    Some("Authorization: Bearer {{TOKEN}}".to_string())
                }
                _ => None,
            }
        })
        .collect()
}

/// The type and an example of the body `operation` takes.
fn body_of(root: &Value, operation: &Value, parameters: &[&Value]) -> Option<(String, String)> {
    let show = |v: &Value| match v {
        Value::String(s) => s.clone(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    if let Some(body) = operation.get("requestBody") {
        let content = resolved(root, body).get("content")?.as_object()?;
        let (kind, media) = content
            .iter()
            .find(|(k, _)| k.contains("json"))
            .or_else(|| content.iter().next())?;
        let given = media.get("example").or_else(|| {
            let first = media.get("examples")?.as_object()?.values().next()?;
            resolved(root, first).get("value")
        });
        let value = given.map_or_else(
            || example(root, media.get("schema").unwrap_or(&Value::Null), 0),
            Value::clone,
        );
        // A form or a file cannot be made of an example in JSON.
        let text = if kind.contains("json") || value.is_string() {
            show(&value)
        } else {
            String::new()
        };
        return Some((kind.clone(), text));
    }
    let body = parameters
        .iter()
        .find(|p| p.get("in").and_then(Value::as_str) == Some("body"))?;
    Some((
        "application/json".to_string(),
        show(&example(root, body.get("schema")?, 0)),
    ))
}

fn request(root: &Value, base: &str, path: &str, method: &str, shared: &Value, operation: &Value) -> Draft {
    let mut parameters: Vec<&Value> = Vec::new();
    for list in [operation.get("parameters"), shared.get("parameters")] {
        for p in list.and_then(Value::as_array).into_iter().flatten() {
            let p = resolved(root, p);
            let same = |o: &&Value| o.get("name") == p.get("name") && o.get("in") == p.get("in");
            // Those of the operation replace those of the path.
            if !parameters.iter().any(same) {
                parameters.push(p);
            }
        }
    }
    let named = |place: &'static str| {
        parameters
            .iter()
            .filter(move |p| p.get("in").and_then(Value::as_str) == Some(place))
            .filter_map(|p| {
                Some((
                    p.get("name")?.as_str()?,
                    p.get("required") == Some(&Value::Bool(true)),
                ))
            })
    };
    let mut url = format!("{base}{}", path_of(path));
    for (i, (name, _)) in named("query").filter(|(_, required)| *required).enumerate() {
        url.push(if i == 0 { '?' } else { '&' });
        url.extend([name, "={{", &variable(name), "}}"]);
    }
    let mut headers = credentials(root, operation);
    headers.extend(named("header").map(|(name, required)| {
        let off = if required { "" } else { "# " };
        format!("{off}{name}: {{{{{}}}}}", variable(name))
    }));
    let mut body = String::new();
    if let Some((kind, text)) = body_of(root, operation, &parameters) {
        headers.push(format!("Content-Type: {kind}"));
        body = text;
    }
    let text = |k: &str| {
        operation
            .get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let name = text("summary").or_else(|| text("operationId"));
    let one_line = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(100)
            .collect()
    };
    Draft {
        folder: operation
            .pointer("/tags/0")
            .and_then(Value::as_str)
            .map_or_default(one_line),
        name: name.map_or_else(|| one_line(&format!("{method} {path}")), one_line),
        method: method.to_string(),
        url,
        headers: headers.join("\n"),
        body,
    }
}

/// The requests of a description, in the order of its paths.
///
/// # Errors
///
/// `REQUEST_DESCRIPTION_INVALID`.
pub fn read_openapi(text: &str) -> Result<Vec<Draft>, AppError> {
    let text = text.trim_start_matches('\u{feff}');
    let root = serde_json::from_str(text)
        .ok()
        .or_else(|| crate::yaml::read(text))
        .ok_or_else(wrong)?;
    let known = |k: &str| root.get(k).is_some_and(|v| v.is_string() || v.is_number());
    if !known("openapi") && !known("swagger") {
        return Err(wrong());
    }
    let paths = root.get("paths").and_then(Value::as_object).ok_or_else(wrong)?;
    let base = base(&root);
    let mut out = Vec::new();
    for (path, item) in paths {
        let item = resolved(&root, item);
        for method in METHODS {
            if let Some(operation) = item.get(method.to_ascii_lowercase()).filter(|o| o.is_object()) {
                out.push(request(&root, &base, path, method, item, operation));
            }
        }
    }
    // What a description that cannot be kept says is not used at all.
    let out: Vec<Draft> = out.into_iter().filter_map(|d| d.checked().ok()).collect();
    if out.is_empty() || out.len() > MAX_REQUESTS {
        return Err(wrong());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const V3: &str = r"
openapi: 3.0.3
servers:
  - url: https://api.example.com/v1/
security:
  - token: []
components:
  securitySchemes:
    token: { type: http, scheme: bearer }
  schemas:
    Pet:
      type: object
      properties:
        id: { type: integer, readOnly: true }
        name: { type: string, example: Rex }
        tags: { type: array, items: { type: string } }
        friend: { $ref: '#/components/schemas/Pet' }
paths:
  /pets/{pet-id}:
    parameters:
      - { name: pet-id, in: path, required: true }
    get:
      tags: [Pets]
      summary: Read a pet
      parameters:
        - { name: full, in: query, required: true }
        - { name: X-Trace, in: header }
    put:
      operationId: updatePet
      security: []
      requestBody:
        content:
          application/json:
            schema: { $ref: '#/components/schemas/Pet' }
";

    #[test]
    fn the_operations_become_requests() {
        let read = read_openapi(V3).unwrap();
        assert_eq!(read.len(), 2);
        let get = &read[0];
        assert_eq!((get.folder.as_str(), get.name.as_str()), ("Pets", "Read a pet"));
        assert_eq!(
            get.url,
            "https://api.example.com/v1/pets/{{PET_ID}}?full={{FULL}}"
        );
        assert_eq!(
            get.headers,
            "Authorization: Bearer {{TOKEN}}\n# X-Trace: {{X_TRACE}}"
        );
        let put = &read[1];
        assert_eq!((put.method.as_str(), put.name.as_str()), ("PUT", "updatePet"));
        assert_eq!(put.headers, "Content-Type: application/json");
        let body: Value = serde_json::from_str(&put.body).unwrap();
        assert_eq!(body["name"], "Rex");
        assert_eq!(body["tags"], json!([""]));
        assert_eq!(body.get("id"), None);
    }

    #[test]
    fn swagger_and_a_server_unknown_are_read() {
        let v2 = r##"{"swagger":"2.0","basePath":"/v2","securityDefinitions":{"key":{"type":"apiKey","in":"header","name":"X-Api-Key"}},
            "definitions":{"A":{"properties":{"n":{"type":"number"}}}},
            "paths":{"/a":{"post":{"security":[{"key":[]}],"parameters":[{"in":"body","name":"b","schema":{"$ref":"#/definitions/A"}}]}}}}"##;
        let read = read_openapi(v2).unwrap();
        assert_eq!(read[0].url, "{{BASE_URL}}/v2/a");
        assert_eq!(read[0].name, "POST /a");
        assert_eq!(
            read[0].headers,
            "X-Api-Key: {{KEY}}\nContent-Type: application/json"
        );
        assert_eq!(read[0].body, "{\n  \"n\": 0\n}");
    }

    #[test]
    fn what_is_not_a_description_is_refused() {
        for wrong in [
            "",
            "{}",
            "a: b",
            "openapi: 3.0.0",
            "openapi: 3.0.0\npaths: {}",
            "[1",
        ] {
            let e = read_openapi(wrong).unwrap_err();
            assert_eq!(e.code(), ErrorCode::RequestDescriptionInvalid, "{wrong}");
        }
        // A reference that leads to itself ends.
        let turning = "openapi: 3.0.0\npaths:\n  /a:\n    $ref: '#/paths/~1a'\n";
        assert!(read_openapi(turning).is_err());
    }

    #[test]
    fn descriptions_are_looked_for_at_the_usual_places() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("docs")).unwrap();
        std::fs::write(dir.path().join("docs/openapi.yaml"), "").unwrap();
        std::fs::write(dir.path().join("swagger.json"), "").unwrap();
        std::fs::create_dir(dir.path().join("openapi.json")).unwrap();
        assert_eq!(descriptions(dir.path()), ["swagger.json", "docs/openapi.yaml"]);
    }

    proptest::proptest! {
        #[test]
        fn any_text_is_answered(text in ".{0,200}") {
            let _ = read_openapi(&text);
            let _ = path_of(&text);
        }
    }
}
