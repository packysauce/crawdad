//! Colour lives in one file.
//!
//! A widget that names a shade is a widget that cannot be restyled, and the one place to change
//! a colour should be `theme.rs`. This is a source scan rather than a type check because the
//! rule is about what the crate *says*, and `rgb(0x…)` is the way it would say it.

use std::path::Path;

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn only_the_theme_names_a_colour() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(
        files.len() > 3,
        "expected the crate's sources, found {files:?}"
    );

    let mut offenders = Vec::new();
    for file in files {
        if file.file_name().is_some_and(|n| n == "theme.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("read");
        for (number, line) in text.lines().enumerate() {
            // A comment may talk about the rule; code may not break it.
            let code = line.split("//").next().unwrap_or("");
            if code.contains("rgb(") || code.contains("hsla(") {
                offenders.push(format!("{}:{} {}", file.display(), number + 1, line.trim()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "colours outside theme.rs:\n{}",
        offenders.join("\n")
    );
}
