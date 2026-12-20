use super::tr;
use crate::fulgur::languages::supported_languages::{
    SupportedLanguage as Lang, language_from_filename, pretty_name,
};
use std::path::Path;

/// Asset path and tooltip for one workspace entry. Uses the same filename detection as the editor.
pub(super) fn entry_icon(
    name: &str,
    directory: bool,
    expanded: bool,
) -> (&'static str, &'static str) {
    if directory {
        return if expanded {
            ("icons/folder-open.svg", tr("Expanded folder", "펼친 폴더"))
        } else {
            ("icons/folder.svg", tr("Collapsed folder", "접힌 폴더"))
        };
    }
    let lang = language_from_filename(name);
    let path = match lang {
        Lang::Rust => "icons/file-types/rust.svg",
        Lang::JavaScript | Lang::JsDoc => "icons/file-types/javascript.svg",
        Lang::TypeScript => "icons/file-types/typescript.svg",
        Lang::React => "icons/file-types/react.svg",
        Lang::Python => "icons/file-types/python.svg",
        Lang::Java => "icons/file-types/java.svg",
        Lang::Swift => "icons/file-types/swift.svg",
        Lang::C | Lang::ObjectiveC => "icons/file-types/c.svg",
        Lang::Cpp => "icons/file-types/cpp.svg",
        Lang::CSharp => "icons/file-types/c-sharp.svg",
        Lang::Go => "icons/file-types/go.svg",
        Lang::Ruby => "icons/file-types/ruby.svg",
        Lang::Php => "icons/file-types/php.svg",
        Lang::Kotlin => "icons/file-types/kotlin.svg",
        Lang::Dart => "icons/file-types/dart.svg",
        Lang::Lua => "icons/file-types/lua.svg",
        Lang::Css => "icons/file-types/css.svg",
        Lang::Scss => "icons/file-types/sass.svg",
        Lang::Html => "icons/file-types/html.svg",
        Lang::Xml => "icons/file-types/xml.svg",
        Lang::Markdown | Lang::MarkdownInline => "icons/file-types/markdown.svg",
        Lang::Json => "icons/file-types/json.svg",
        Lang::Yaml => "icons/file-types/yaml.svg",
        Lang::Ini | Lang::Toml => "icons/file-types/config.svg",
        Lang::Bash | Lang::Powershell => "icons/file-types/shell.svg",
        Lang::Dockerfile => "icons/file-types/docker.svg",
        Lang::Sql => "icons/file-types/database.svg",
        Lang::Csv => "icons/table.svg",
        Lang::Svg => "icons/file-types/image.svg",
        Lang::Svelte => "icons/file-types/svelte.svg",
        Lang::Vue => "icons/file-types/vue.svg",
        Lang::Plain => return document_icon(name),
        _ => "icons/file-code.svg",
    };
    (path, pretty_name(&lang))
}

fn document_icon(name: &str) -> (&'static str, &'static str) {
    let ext = Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "avif" | "heic" | "tiff" => {
            ("icons/file-types/image.svg", tr("Image", "이미지"))
        }
        "zip" | "tar" | "gz" | "xz" | "bz2" | "7z" | "rar" | "tgz" => {
            ("icons/file-types/zip.svg", tr("Archive", "압축 파일"))
        }
        "mp3" | "wav" | "m4a" | "flac" | "ogg" | "aac" => {
            ("icons/file-types/audio.svg", tr("Audio", "오디오"))
        }
        "mp4" | "mov" | "webm" | "mkv" | "avi" => {
            ("icons/file-types/video.svg", tr("Video", "동영상"))
        }
        "pdf" => ("icons/file-types/pdf.svg", "PDF"),
        "log" => ("icons/list.svg", tr("Log file", "로그 파일")),
        "zsh" | "fish" => (
            "icons/file-types/shell.svg",
            tr("Shell script", "셸 스크립트"),
        ),
        _ => ("icons/file.svg", tr("File", "파일")),
    }
}

#[cfg(test)]
mod tests {
    use super::entry_icon;

    #[test]
    fn classifies_file_extensions_and_folder_states() {
        for (name, expected) in [
            ("Example.PY", "file-types/python"),
            ("script.ts", "file-types/typescript"),
            ("script.js", "file-types/javascript"),
            ("main.rs", "file-types/rust"),
            ("README.md", "file-types/markdown"),
            ("config.json", "file-types/json"),
            ("한글.CSV", "table"),
            ("backup.tar.gz", "file-types/zip"),
            ("photo.JPEG", "file-types/image"),
            (".gitignore", "file"),
            ("no-extension", "file"),
        ] {
            assert_eq!(
                entry_icon(name, false, false).0,
                format!("icons/{expected}.svg")
            );
        }
        assert_eq!(entry_icon("example.py", true, false).0, "icons/folder.svg");
        assert_eq!(
            entry_icon("example.py", true, true).0,
            "icons/folder-open.svg"
        );
    }
}
