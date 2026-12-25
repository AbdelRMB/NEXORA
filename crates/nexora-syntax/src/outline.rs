//! The outline of a text: its functions, types, headings… read from its
//! tree, in order, each with its depth among the others.

use tree_sitter::{Node, Parser};

use crate::MAX_BYTES;

/// Symbols read, at most.
pub const MAX_SYMBOLS: usize = 5_000;
/// Characters kept of a name.
const MAX_NAME: usize = 200;

/// What a symbol is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    /// A function or a method.
    Function,
    /// A type: class, structure, interface, enumeration…
    Type,
    /// A module, a namespace, an implementation block.
    Module,
    /// A constant, a property, a key.
    Value,
    /// A heading of a document.
    Heading,
}

/// A symbol of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: SymbolKind,
    /// Its line, from 1.
    pub line: usize,
    /// Its column, in characters, from 1.
    pub column: usize,
    /// How many symbols hold it.
    pub depth: usize,
}

/// Where the name of a symbol is.
#[derive(Clone, Copy)]
enum Name {
    /// A field of the node.
    Field(&'static str),
    /// The first descendant of one of these kinds.
    Kind(&'static [&'static str]),
    /// Its text up to its body.
    Head,
}

const NAME: Name = Name::Field("name");

/// Whether a declaration may be in a function, where it is a detail.
fn top_level(node: Node<'_>) -> bool {
    let mut parent = node.parent();
    while let Some(p) = parent {
        match p.kind() {
            "program" | "source_file" | "translation_unit" => return true,
            "export_statement"
            | "lexical_declaration"
            | "variable_declaration"
            | "const_declaration"
            | "const_spec_list" => parent = p.parent(),
            _ => return false,
        }
    }
    false
}

/// The symbol a node of a language declares.
#[allow(clippy::too_many_lines, reason = "a table by language")]
fn declared(language: &str, node: Node<'_>) -> Option<(SymbolKind, Name)> {
    use SymbolKind::{Function, Heading, Module, Type, Value};
    let kind = node.kind();
    Some(match language {
        "rust" => match kind {
            "function_item" | "function_signature_item" | "macro_definition" => (Function, NAME),
            "struct_item" | "enum_item" | "union_item" | "trait_item" | "type_item" => (Type, NAME),
            "mod_item" => (Module, NAME),
            "impl_item" => (Module, Name::Head),
            "const_item" | "static_item" => (Value, NAME),
            _ => return None,
        },
        "javascript" | "typescript" | "tsx" => match kind {
            "function_declaration"
            | "generator_function_declaration"
            | "method_definition"
            | "function_signature" => (Function, NAME),
            "class_declaration"
            | "abstract_class_declaration"
            | "interface_declaration"
            | "type_alias_declaration"
            | "enum_declaration" => (Type, NAME),
            "internal_module" | "module" => (Module, NAME),
            "variable_declarator" => {
                let function = node.child_by_field_name("value").is_some_and(|v| {
                    matches!(
                        v.kind(),
                        "arrow_function" | "function_expression" | "generator_function"
                    )
                });
                if function {
                    (Function, NAME)
                } else if top_level(node) {
                    (Value, NAME)
                } else {
                    return None;
                }
            }
            _ => return None,
        },
        "python" => match kind {
            "function_definition" => (Function, NAME),
            "class_definition" => (Type, NAME),
            _ => return None,
        },
        "go" => match kind {
            "function_declaration" | "method_declaration" => (Function, NAME),
            "type_spec" | "type_alias" => (Type, NAME),
            "const_spec" if top_level(node) => (Value, NAME),
            _ => return None,
        },
        "c" | "cpp" => match kind {
            "function_definition" => (
                Function,
                Name::Kind(&[
                    "qualified_identifier",
                    "identifier",
                    "field_identifier",
                    "operator_name",
                    "destructor_name",
                ]),
            ),
            "struct_specifier" | "class_specifier" | "union_specifier" | "enum_specifier"
                if node.child_by_field_name("body").is_some() =>
            {
                (Type, NAME)
            }
            "namespace_definition" => (Module, NAME),
            _ => return None,
        },
        "csharp" | "java" => match kind {
            "method_declaration" | "constructor_declaration" | "local_function_statement" => (Function, NAME),
            "class_declaration"
            | "struct_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "record_declaration"
            | "annotation_type_declaration"
            | "delegate_declaration" => (Type, NAME),
            "namespace_declaration" | "file_scoped_namespace_declaration" => (Module, NAME),
            "property_declaration" => (Value, NAME),
            _ => return None,
        },
        "css" => match kind {
            "rule_set" | "media_statement" | "keyframes_statement" | "supports_statement" => {
                (Type, Name::Head)
            }
            _ => return None,
        },
        "markdown" => match kind {
            "atx_heading" | "setext_heading" => (Heading, Name::Field("heading_content")),
            _ => return None,
        },
        "json" => match kind {
            "pair" => (Value, Name::Field("key")),
            _ => return None,
        },
        "yaml" => match kind {
            "block_mapping_pair" => (Value, Name::Field("key")),
            _ => return None,
        },
        "toml" => match kind {
            "table" | "table_array_element" => {
                (Module, Name::Kind(&["dotted_key", "bare_key", "quoted_key"]))
            }
            _ => return None,
        },
        "sql" => match kind {
            "create_table" | "create_view" | "create_materialized_view" | "create_type" => {
                (Type, Name::Kind(&["object_reference"]))
            }
            "create_function" | "create_procedure" | "create_trigger" => {
                (Function, Name::Kind(&["object_reference"]))
            }
            "create_index" => (Value, Name::Kind(&["identifier"])),
            _ => return None,
        },
        "bash" => match kind {
            "function_definition" => (Function, NAME),
            _ => return None,
        },
        "powershell" => match kind {
            "function_statement" => (Function, Name::Kind(&["function_name"])),
            "class_statement" | "enum_statement" => (Type, Name::Kind(&["simple_name"])),
            "class_method_definition" => (Function, Name::Kind(&["simple_name"])),
            _ => return None,
        },
        _ => return None,
    })
}

/// The depth below which keys are details, in data.
fn deepest(language: &str) -> usize {
    if matches!(language, "json" | "yaml") {
        1
    } else {
        32
    }
}

fn first_of<'t>(node: Node<'t>, kinds: &[&str]) -> Option<Node<'t>> {
    let mut waiting = vec![node];
    // A name is near the start of its declaration.
    for _ in 0..64 {
        let next = waiting.pop()?;
        if next != node && kinds.contains(&next.kind()) {
            return Some(next);
        }
        let mut cursor = next.walk();
        let children: Vec<_> = next.children(&mut cursor).collect();
        waiting.extend(
            children
                .into_iter()
                .rev()
                .filter(|c| !matches!(c.kind(), "parameter_list" | "compound_statement")),
        );
    }
    None
}

/// The place and the text of the name of a symbol, on one line.
fn name_of<'t>(node: Node<'t>, name: Name, text: &str) -> Option<(Node<'t>, String)> {
    let (at, raw) = match name {
        Name::Field(field) => {
            let n = node.child_by_field_name(field)?;
            (n, text.get(n.byte_range())?)
        }
        Name::Kind(kinds) => {
            let n = first_of(node, kinds)?;
            (n, text.get(n.byte_range())?)
        }
        Name::Head => {
            let mut cursor = node.walk();
            let end = node
                .children(&mut cursor)
                .find(|c| matches!(c.kind(), "declaration_list" | "block" | "keyframe_block_list"))
                .map_or(node.end_byte(), |body| body.start_byte());
            (node, text.get(node.start_byte()..end)?)
        }
    };
    let words = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let name: String = words.trim_matches(['"', '\'']).chars().take(MAX_NAME).collect();
    (!name.is_empty()).then_some((at, name))
}

/// The level of a Markdown heading, from 0.
fn heading_level(node: Node<'_>) -> usize {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .find_map(|c| {
            let kind = c.kind();
            match kind {
                "setext_h1_underline" => Some(0),
                "setext_h2_underline" => Some(1),
                _ => kind
                    .strip_prefix("atx_h")
                    .and_then(|k| k.get(..1))
                    .and_then(|n| n.parse::<usize>().ok())
                    .map(|n| n.saturating_sub(1)),
            }
        })
        .unwrap_or_default()
}

/// The symbols of `text`, written in `language` (an extension or a name),
/// in order. Empty for a language without outline or a text too large.
#[must_use]
pub fn outline(text: &str, language: &str) -> Vec<Symbol> {
    let Some(language) = crate::language(language) else {
        return Vec::new();
    };
    if text.len() > MAX_BYTES {
        return Vec::new();
    }
    let mut parser = Parser::new();
    if parser.set_language(&language.grammar).is_err() {
        return Vec::new();
    }
    let Some(tree) = parser.parse(text, None) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let mut found = Vec::new();
    let mut cursor = tree.walk();
    // The symbols that hold the node, by their depth in the tree.
    let mut holders: Vec<u32> = Vec::new();
    loop {
        let node = cursor.node();
        while holders.last().is_some_and(|d| *d >= cursor.depth()) {
            holders.pop();
        }
        let mut deeper = true;
        if let Some((kind, name)) = declared(language.name, node)
            && let Some((at, name)) = name_of(node, name, text)
        {
            let start = at.start_position();
            let column = lines
                .get(start.row)
                .and_then(|l| l.get(..start.column))
                .map_or(0, |before| before.chars().count());
            found.push(Symbol {
                name,
                kind,
                line: start.row + 1,
                column: column + 1,
                depth: if kind == SymbolKind::Heading {
                    heading_level(node)
                } else {
                    holders.len()
                },
            });
            if found.len() >= MAX_SYMBOLS {
                break;
            }
            deeper = holders.len() < deepest(language.name);
            holders.push(cursor.depth());
        }
        if deeper && cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return found;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names, each after two spaces per depth.
    fn names(text: &str, language: &str) -> Vec<String> {
        outline(text, language)
            .iter()
            .map(|s| format!("{}{}", "  ".repeat(s.depth), s.name))
            .collect()
    }

    #[test]
    fn the_symbols_of_each_language() {
        let cases: [(&str, &str, &[&str]); 16] = [
            (
                "rs",
                "const A: u8 = 1;\nmod m {\n  struct S;\n}\nimpl<T> Clone for S<T>\nwhere T: X {\n  fn clone(&self) { let b = 1; }\n}\n",
                &["A", "m", "  S", "impl<T> Clone for S<T> where T: X", "  clone"],
            ),
            (
                "ts",
                "export const max = 3;\nexport const run = () => { const x = 1; };\ninterface I { a: string }\nclass C { go() {} }\nfunction f() { function g() {} }\n",
                &["max", "run", "I", "C", "  go", "f", "  g"],
            ),
            ("jsx", "const App = () => <a/>;\n", &["App"]),
            (
                "py",
                "class A:\n  def b(self): pass\n@dec\ndef c(): pass\n",
                &["A", "  b", "c"],
            ),
            (
                "go",
                "package p\nconst X = 1\ntype T struct{}\nfunc (t T) M() { const y = 2 }\nfunc F() {}\n",
                &["X", "T", "M", "F"],
            ),
            (
                "c",
                "struct p { int x; };\nstatic int *make(struct p a) { return 0; }\n",
                &["p", "make"],
            ),
            (
                "cpp",
                "namespace n { class K { void go() {} }; }\nvoid K::run() {}\n",
                &["n", "  K", "    go", "K::run"],
            ),
            (
                "cs",
                "namespace N { class K { public int P { get; set; } void Go() {} } }\n",
                &["N", "  K", "    P", "    Go"],
            ),
            ("java", "class K { K() {} void go() {} }\n", &["K", "  K", "  go"]),
            (
                "css",
                "a:hover, .b { color: red; }\n@media print { p { margin: 0; } }\n",
                &["a:hover, .b", "@media print", "  p"],
            ),
            (
                "md",
                "# One\ntext\n## Two\n```sh\n# not\n```\n# Three\n",
                &["One", "  Two", "Three"],
            ),
            (
                "json",
                "{\"a\": {\"b\": {\"c\": 1}}, \"d\": 2}",
                &["a", "  b", "d"],
            ),
            ("yaml", "jobs:\n  build:\n    steps: 1\n", &["jobs", "  build"]),
            ("toml", "[a.b]\nx = 1\n[[c]]\n", &["a.b", "c"]),
            (
                "sh",
                "greet() { echo; }\nfunction bye { echo; }\n",
                &["greet", "bye"],
            ),
            ("ps1", "function Get-It { 1 }\n", &["Get-It"]),
        ];
        for (language, text, expected) in cases {
            assert_eq!(names(text, language), expected, "{language}");
        }
        assert_eq!(names("fn a() {}", "unknown"), Vec::<String>::new());
    }

    #[test]
    fn a_symbol_says_where_its_name_is() {
        let list = outline("\n/* é */ fn a() {}\n", "rs");
        assert_eq!((list[0].line, list[0].column), (2, 12));
        assert_eq!(list[0].kind, SymbolKind::Function);
    }
}
