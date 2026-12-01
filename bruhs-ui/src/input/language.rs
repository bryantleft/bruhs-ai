//! Language names, fence aliases, and theme-aware marks for the code picker.
use crate::{
    theme::{self, ActiveTheme},
    zoom::px,
};
use gpui::*;

#[derive(Clone, Copy)]
enum Color {
    Neutral,
    Green,
    Blue,
    Purple,
    Cyan,
    Magenta,
    Pink,
    Orange,
    Yellow,
    Red,
}

impl Color {
    fn rgb(self, dark: bool) -> Rgba {
        let (light, night) = match self {
            Self::Neutral => (0x84848a, 0xadadb1),
            Self::Green => (0x199f43, 0x5ecc71),
            Self::Blue => (0x1a85d4, 0x69b1ff),
            Self::Purple => (0x693acf, 0x9d6afb),
            Self::Cyan => (0x1ca1c7, 0x68cdf2),
            Self::Magenta => (0xa631be, 0xd568ea),
            Self::Pink => (0xd32a61, 0xff678d),
            Self::Orange => (0xd47628, 0xffa359),
            Self::Yellow => (0xd5a910, 0xffd452),
            Self::Red => (0xd52c36, 0xff6762),
        };
        rgb(if dark { night } else { light })
    }
}

pub(super) struct Language {
    pub id: &'static str,
    pub label: &'static str,
    aliases: &'static str,
    mark: &'static str,
    color: Color,
}

const fn entry(
    id: &'static str,
    label: &'static str,
    aliases: &'static str,
    mark: &'static str,
    color: Color,
) -> Language {
    Language {
        id,
        label,
        aliases,
        mark,
        color,
    }
}

pub(super) const LANGUAGES: &[Language] = &[
    entry(
        "",
        "Plain text",
        "text txt plaintext",
        "TXT",
        Color::Neutral,
    ),
    entry(
        "asm",
        "Assembly",
        "assembly nasm x86 s",
        "ASM",
        Color::Neutral,
    ),
    entry("bash", "Bash", "sh shell zsh", "SH", Color::Green),
    entry("c", "C", "", "C", Color::Blue),
    entry("cpp", "C++", "c++ cc cxx", "C++", Color::Blue),
    entry("csharp", "C#", "cs c#", "C#", Color::Purple),
    entry("css", "CSS", "", "CSS", Color::Purple),
    entry("dart", "Dart", "", "DA", Color::Cyan),
    entry("diff", "Diff", "", "±", Color::Green),
    entry("dockerfile", "Dockerfile", "docker", "DK", Color::Blue),
    entry("elixir", "Elixir", "ex exs", "EX", Color::Magenta),
    entry("go", "Go", "", "GO", Color::Cyan),
    entry("graphql", "GraphQL", "gql", "GQL", Color::Pink),
    entry("haskell", "Haskell", "hs", "HS", Color::Purple),
    entry("html", "HTML", "", "HT", Color::Orange),
    entry("java", "Java", "", "JV", Color::Orange),
    entry(
        "javascript",
        "JavaScript",
        "js mjs cjs",
        "JS",
        Color::Yellow,
    ),
    entry("json", "JSON", "", "{}", Color::Orange),
    entry("jsx", "JSX", "javascriptreact", "JSX", Color::Cyan),
    entry("kotlin", "Kotlin", "kt kts", "KT", Color::Purple),
    entry("lua", "Lua", "", "LU", Color::Blue),
    entry("markdown", "Markdown", "md", "MD", Color::Green),
    entry("php", "PHP", "", "PHP", Color::Purple),
    entry("powershell", "PowerShell", "ps1 pwsh", "PS", Color::Blue),
    entry("python", "Python", "py", "PY", Color::Blue),
    entry("r", "R", "", "R", Color::Blue),
    entry("ruby", "Ruby", "rb", "RB", Color::Red),
    entry("rust", "Rust", "rs", "RS", Color::Orange),
    entry("scala", "Scala", "", "SC", Color::Red),
    entry("scss", "SCSS", "", "SCSS", Color::Pink),
    entry("sql", "SQL", "", "SQL", Color::Magenta),
    entry("svelte", "Svelte", "", "SV", Color::Red),
    entry("swift", "Swift", "", "SW", Color::Orange),
    entry("toml", "TOML", "", "TL", Color::Neutral),
    entry("tsx", "TSX", "typescriptreact", "TSX", Color::Cyan),
    entry("typescript", "TypeScript", "ts mts cts", "TS", Color::Blue),
    entry("vue", "Vue", "", "VU", Color::Green),
    entry("xml", "XML", "", "XML", Color::Orange),
    entry("yaml", "YAML", "yml", "YML", Color::Red),
    entry("zig", "Zig", "", "ZG", Color::Orange),
];

pub(super) fn language(tag: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| {
        l.id.eq_ignore_ascii_case(tag)
            || l.aliases
                .split_whitespace()
                .any(|a| a.eq_ignore_ascii_case(tag))
    })
}

pub(super) fn mark(id: &str) -> AnyElement {
    let (label, color) = LANGUAGES
        .iter()
        .find(|language| language.id == id)
        .map_or(("<>", Color::Neutral), |language| {
            (language.mark, language.color)
        });
    LanguageMark(label, color).into_any_element()
}

#[derive(IntoElement)]
struct LanguageMark(&'static str, Color);

impl RenderOnce for LanguageMark {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .flex_none()
            .h(px(14.))
            .min_w(px(16.))
            .px(px(2.))
            .rounded(px(3.))
            .bg(theme::longan_700())
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(8.))
            .line_height(px(12.))
            .font_family(theme::UI_SMALL_FONT_FAMILY)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.1.rgb(cx.theme().is_dark()))
            .child(self.0)
    }
}
