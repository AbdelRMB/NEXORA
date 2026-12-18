//! Logos of languages and technologies: SVG paths from Simple Icons 16.41.0
//! (CC0-1.0), the same set as the Go version, embedded (nothing is loaded
//! from the network). Technologies without a logo get a generic icon. The
//! logos remain trademarks of their owners and only identify a technology.

use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString, Styled,
    Window, div, svg,
};
use nexora_ui::a11y::Accessible;
use nexora_ui::scale::px;

use crate::IconName;
use crate::icon::{Icon, IconSize};

macro_rules! logos {
    ($($name:ident = $id:literal, $title:literal;)+) => {
        /// A technology that has a logo.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum TechLogo {
            $(#[doc = concat!("`", $title, "`")] $name,)+
        }

        impl TechLogo {
            /// Every logo.
            pub const ALL: &'static [TechLogo] = &[$(TechLogo::$name,)+];

            /// The logo of a technology identifier, as detected by discovery.
            #[must_use]
            pub fn of(technology: &str) -> Option<Self> {
                match technology {
                    $($id => Some(TechLogo::$name),)+
                    _ => None,
                }
            }

            /// Its name (a proper noun, not translated).
            #[must_use]
            pub const fn title(self) -> &'static str {
                match self {
                    $(TechLogo::$name => $title,)+
                }
            }

            /// The asset path, `tech/<id>.svg`.
            #[must_use]
            pub const fn path(self) -> &'static str {
                match self {
                    $(TechLogo::$name => concat!("tech/", $id, ".svg"),)+
                }
            }

            pub(crate) fn bytes(self) -> &'static [u8] {
                match self {
                    $(TechLogo::$name => include_bytes!(concat!("../assets/tech/", $id, ".svg")),)+
                }
            }
        }
    };
}

logos! {
    Node = "node", "Node.js";
    TypeScript = "typescript", "TypeScript";
    Pnpm = "pnpm", "pnpm";
    Npm = "npm", "npm";
    Bun = "bun", "Bun";
    Go = "go", "Go";
    Python = "python", "Python";
    Uv = "uv", "uv";
    Poetry = "poetry", "Poetry";
    Gradle = "gradle", "Gradle";
    Kotlin = "kotlin", "Kotlin";
    DotNet = "dotnet", ".NET";
    CSharp = "csharp", "C#";
    VbNet = "vbnet", "Visual Basic .NET";
    FSharp = "fsharp", "F#";
    Dart = "dart", "Dart";
    Swift = "swift", "Swift";
    Elixir = "elixir", "Elixir";
    CMake = "cmake", "CMake";
    Docker = "docker", "Docker";
    Terraform = "terraform", "Terraform";
    Wails = "wails", "Wails";
    GitHub = "github", "GitHub";
}

/// Names of the detected technologies that have no logo (proper nouns).
const NAMES: &[(&str, &str)] = &[
    ("deno", "Deno"),
    ("yarn", "Yarn"),
    ("rust", "Rust"),
    ("java", "Java"),
    ("php", "PHP"),
    ("ruby", "Ruby"),
    ("meson", "Meson"),
    ("make", "Make"),
    ("tauri", "Tauri"),
    ("javascript", "JavaScript"),
    ("c", "C"),
    ("cpp", "C++"),
    ("objectivec", "Objective-C"),
    ("scala", "Scala"),
    ("groovy", "Groovy"),
    ("erlang", "Erlang"),
    ("haskell", "Haskell"),
    ("lua", "Lua"),
    ("zig", "Zig"),
    ("nim", "Nim"),
    ("julia", "Julia"),
    ("r", "R"),
    ("clojure", "Clojure"),
    ("vue", "Vue"),
    ("svelte", "Svelte"),
    ("shell", "Shell"),
    ("powershell", "PowerShell"),
    ("sql", "SQL"),
];

/// Technologies that are languages: their generic icon is a code file.
const LANGUAGES: &[&str] = &[
    "deno",
    "rust",
    "java",
    "php",
    "ruby",
    "javascript",
    "c",
    "cpp",
    "objectivec",
    "scala",
    "groovy",
    "erlang",
    "haskell",
    "lua",
    "zig",
    "nim",
    "julia",
    "r",
    "clojure",
    "vue",
    "svelte",
    "shell",
    "powershell",
    "sql",
];

/// The display name of a technology identifier (`typescript` → `TypeScript`).
#[must_use]
pub fn tech_name(technology: &str) -> String {
    if let Some(logo) = TechLogo::of(technology) {
        return logo.title().to_string();
    }
    if let Some((_, name)) = NAMES.iter().find(|(id, _)| *id == technology) {
        return (*name).to_string();
    }
    let mut chars = technology.chars();
    chars
        .next()
        .map_or_default(|c| c.to_uppercase().chain(chars).collect())
}

/// The logo of a technology, in the current text colour.
#[derive(IntoElement, Debug)]
pub struct TechIcon {
    technology: SharedString,
    size: IconSize,
    color: Option<gpui::Hsla>,
    labelled: bool,
}

impl TechIcon {
    /// The logo of `technology` (`go`, `node`…).
    #[must_use]
    pub fn new(technology: impl Into<SharedString>) -> Self {
        Self {
            technology: technology.into(),
            size: IconSize::Md,
            color: None,
            labelled: false,
        }
    }

    /// Its size.
    #[must_use]
    pub fn size(mut self, size: IconSize) -> Self {
        self.size = size;
        self
    }

    /// Its colour (default: the muted text colour, like icons).
    #[must_use]
    pub fn color(mut self, color: impl Into<gpui::Hsla>) -> Self {
        self.color = Some(color.into());
        self
    }

    /// Gives it the technology name as accessible name (otherwise it is
    /// decorative).
    #[must_use]
    pub fn labelled(mut self) -> Self {
        self.labelled = true;
        self
    }
}

impl RenderOnce for TechIcon {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let label = self
            .labelled
            .then(|| SharedString::from(tech_name(&self.technology)));
        let Some(logo) = TechLogo::of(&self.technology) else {
            let fallback = if LANGUAGES.contains(&self.technology.as_ref()) {
                IconName::FileCode2
            } else {
                IconName::Box
            };
            let mut icon = Icon::new(fallback).size(self.size);
            if let Some(color) = self.color {
                icon = icon.color(color);
            }
            return match label {
                Some(label) => icon.label(nexora_i18n::Text::data(label)).into_any_element(),
                None => icon.into_any_element(),
            };
        };
        let pixels = self.size.pixels();
        let color = self
            .color
            .unwrap_or_else(|| crate::style::theme(cx).palette.text_muted.into());
        let image = svg()
            .path(logo.path())
            .size(px(pixels))
            .flex_shrink_0()
            .text_color(color);
        let frame = div().flex_shrink_0().size(px(pixels)).child(image);
        match label {
            Some(label) => frame
                .id(logo.path())
                .accessible(Role::Image, label)
                .into_any_element(),
            None => frame.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_logo_the_list_or_the_identifier() {
        assert_eq!(tech_name("typescript"), "TypeScript");
        assert_eq!(tech_name("cpp"), "C++");
        assert_eq!(tech_name("haxe"), "Haxe");
        assert_eq!(tech_name(""), "");
    }

    #[test]
    fn every_logo_is_a_24px_svg_path() {
        for logo in TechLogo::ALL {
            let text = String::from_utf8_lossy(logo.bytes());
            assert!(
                text.starts_with("<svg") && text.contains("viewBox=\"0 0 24 24\""),
                "{logo:?}"
            );
            assert_eq!(
                TechLogo::of(logo.path().trim_start_matches("tech/").trim_end_matches(".svg")),
                Some(*logo)
            );
        }
    }
}
