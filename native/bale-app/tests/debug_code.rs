//! What only tests and the debug server need has no place in a viewer's build. Release packages are built only on request, so
//! code that loses its gate would otherwise be seen only then, by the few texts of it that
//! native/bale-xbox/package/check_package.py knows. This reads the sources instead: of every crate that is in a package.

use std::fs;
use std::path::{Path, PathBuf};

/// In bale.exe, and native/bale-gpu, which makes bale_gpu.dll.
const PROGRAM: [&str; 5] = [
    "bale-app",
    "bale-core",
    "bale-native",
    "bale-ui",
    "bale-xbox",
];
const GPU: &str = "bale-gpu";

/// Modules with such a name that are in every build, each with the reason.
const MODULES_FOR_EVERY_BUILD: [(&str, &str); 0] = [];
/// Files that read the environment in every build, each with the reason.
const READS_FOR_EVERY_BUILD: [(&str, &str); 0] = [];

/// Set in a debug package only (native/bale-xbox/package/build.sh).
const DEBUG_FEATURES: [&str; 2] = ["debug-probes", "stage-timing"];

/// Whether something is there in a viewer's build. None: it depends on something else, such as the system.
type Holds = Option<bool>;

/// `any(test, feature = "x")` as a viewer's build has it.
fn holds(predicate: &str) -> Holds {
    let predicate = predicate.trim();
    let inside = |name: &str| {
        let rest = predicate.strip_prefix(name)?.trim_start();
        rest.strip_prefix('(')?.strip_suffix(')')
    };
    if let Some(inner) = inside("not") {
        return holds(inner).map(|holds| !holds);
    }
    if let Some(inner) = inside("any") {
        return one_of(inner, true);
    }
    if let Some(inner) = inside("all") {
        return one_of(inner, false);
    }
    let is_debug = |feature: &&str| predicate == format!("feature = \"{feature}\"");
    let is_absent = predicate == "test" || DEBUG_FEATURES.iter().any(|name| is_debug(&name));
    is_absent.then_some(false)
}

/// `decides`: the value that a single one of them needs to settle it for all.
fn one_of(predicates: &str, decides: bool) -> Holds {
    let found: Vec<_> = split(predicates).into_iter().map(holds).collect();
    if found.contains(&Some(decides)) {
        Some(decides)
    } else if found.contains(&None) {
        None
    } else {
        Some(!decides)
    }
}

/// At the commas that are in no brackets.
fn split(list: &str) -> Vec<&str> {
    let (mut depth, mut start, mut parts) = (0, 0, Vec::new());
    for (at, character) in list.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&list[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&list[start..]);
    parts.retain(|part| !part.trim().is_empty());
    parts
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The attribute that begins in this line, in one piece, and the line after it.
fn attribute(lines: &[&str], at: usize) -> Option<(String, usize)> {
    let line = lines[at].trim();
    if !line.starts_with("#[") && !line.starts_with("#![") {
        return None;
    }
    if line.ends_with(']') {
        return Some((line.to_owned(), at + 1));
    }
    let end = (at..lines.len()).find(|end| {
        indent(lines[*end]) == indent(lines[at]) && lines[*end].trim_end().ends_with(")]")
    })?;
    let whole: Vec<_> = lines[at..=end].iter().map(|line| line.trim()).collect();
    Some((whole.join(" "), end + 1))
}

fn is_debug_only(attribute: &str) -> bool {
    let predicate = attribute
        .trim_start_matches(['#', '!', '['])
        .strip_prefix("cfg(");
    let predicate = predicate.and_then(|rest| rest.strip_suffix(")]"));
    predicate.is_some_and(|predicate| holds(predicate) == Some(false))
}

/// The last line of what begins here, going by rustfmt's indents: the first one as far to the left that ends something.
fn last_line(lines: &[&str], from: usize) -> usize {
    let ends = |line: &&str| {
        let end = line.trim_end();
        indent(line) == indent(lines[from]) && end.ends_with([';', ',', '}'])
    };
    let end = lines[from..].iter().position(|line| ends(&line));
    end.map_or(from, |end| from + end)
}

/// For each line, whether only tests and debug builds have it.
fn gates(lines: &[&str]) -> Vec<bool> {
    let mut gated = vec![false; lines.len()];
    for at in 0..lines.len() {
        let Some((text, mut next)) = attribute(lines, at).filter(|(text, _)| is_debug_only(text))
        else {
            continue;
        };
        if text.starts_with("#![") {
            // Of the whole file.
            return vec![true; lines.len()];
        }
        // More attributes and comments may come before the thing itself.
        while let Some(line) = lines.get(next) {
            if let Some((_, after)) = attribute(lines, next) {
                next = after;
            } else if line.trim().starts_with("//") {
                next += 1;
            } else {
                break;
            }
        }
        if next < lines.len() {
            gated[at..=last_line(lines, next)].fill(true);
        }
    }
    gated
}

/// `pub(crate) mod x;` or `mod x {`: `x`, and whether it is a file of its own.
fn module(line: &str) -> Option<(&str, bool)> {
    let line = line.trim();
    let line = match line.strip_prefix("pub") {
        Some(rest) => rest.trim_start_matches(|each| each != ' ').trim_start(),
        None => line,
    };
    let rest = line.strip_prefix("mod ")?;
    match rest.strip_suffix(';') {
        Some(name) => Some((name, true)),
        None => Some((rest.split_once(" {")?.0, false)),
    }
}

/// The file of a module that `file` declares: where `#[path]` says, `x.rs` or `x/mod.rs`.
fn module_file(file: &Path, name: &str, above: Option<&str>) -> PathBuf {
    let folder = file.parent().unwrap();
    let path = above.and_then(|line| {
        let path = line.trim().strip_prefix("#[path = \"")?;
        path.strip_suffix("\"]")
    });
    if let Some(path) = path {
        return folder.join(path);
    }
    let is_top = ["lib.rs", "main.rs", "mod.rs"]
        .iter()
        .any(|top| file.ends_with(top));
    let folder = if is_top {
        folder.to_owned()
    } else {
        file.with_extension("")
    };
    let flat = folder.join(format!("{name}.rs"));
    if flat.exists() {
        flat
    } else {
        folder.join(name).join("mod.rs")
    }
}

fn names_debug_code(module: &str) -> bool {
    matches!(module, "debug" | "sample" | "samples")
        || module.starts_with("debug_")
        || module.ends_with("_debug")
}

/// What a viewer's build has and shouldn't, as `crate/src/file.rs: …`.
#[derive(Default)]
struct Found {
    modules: Vec<String>,
    reads: Vec<String>,
    files: usize,
}

impl Found {
    fn of(names: &[&str]) -> Self {
        let native = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut found = Self::default();
        for name in names {
            let source = native.join(name).join("src");
            let tops = ["lib.rs", "main.rs"].map(|top| source.join(top));
            let tops: Vec<_> = tops.iter().filter(|top| top.exists()).collect();
            assert!(!tops.is_empty(), "{name} has no sources");
            for top in tops {
                found.read_module(native, top);
            }
        }
        found
    }

    /// A file that a viewer's build has, and the modules under it that it has too.
    fn read_module(&mut self, native: &Path, file: &Path) {
        let text = fs::read_to_string(file).unwrap_or_else(|error| panic!("{file:?}: {error}"));
        let name = file.strip_prefix(native).unwrap().display().to_string();
        self.files += 1;
        for (name, is_file, above) in self.read(&name, &text) {
            if is_file {
                self.read_module(native, &module_file(file, &name, above.as_deref()));
            }
        }
    }

    /// Notes what the file has, and gives its ungated modules: the name, whether it is a file, and the line above it.
    fn read(&mut self, file: &str, text: &str) -> Vec<(String, bool, Option<String>)> {
        let lines: Vec<_> = text.lines().collect();
        let mut modules = Vec::new();
        for (at, is_gated) in gates(&lines).into_iter().enumerate() {
            let line = lines[at];
            if is_gated || line.trim().starts_with("//") {
                continue;
            }
            if line.contains("env::var") {
                self.reads.push(file.to_owned());
            }
            if let Some((name, is_file)) = module(line) {
                if names_debug_code(name) {
                    self.modules.push(format!("{file}: {name}"));
                }
                let above = at.checked_sub(1).map(|above| lines[above].to_owned());
                modules.push((name.to_owned(), is_file, above));
            }
        }
        modules
    }
}

/// So that an exception goes with what it was for.
fn compare(mut found: Vec<String>, exceptions: &[(&str, &str)], advice: &str) {
    found.sort();
    found.dedup();
    let mut allowed: Vec<_> = exceptions.iter().map(|(name, _)| *name).collect();
    allowed.sort_unstable();
    assert_eq!(found, allowed, "{advice}");
}

#[test]
fn debug_and_sample_modules_are_only_in_debug_builds() {
    let found = Found::of(&PROGRAM);
    assert!(found.files > 500, "only {} files were read", found.files);
    compare(
        found.modules,
        &MODULES_FOR_EVERY_BUILD,
        "put #[cfg(any(test, feature = \"debug-probes\"))] over the module, or give it another name if viewers need it",
    );
}

#[test]
fn a_viewers_build_reads_no_environment_variables() {
    let mut names = PROGRAM.to_vec();
    names.push(GPU);
    compare(
        Found::of(&names).reads,
        &READS_FOR_EVERY_BUILD,
        "nobody can set a variable for a viewer's app: read it only with test or debug-probes",
    );
}

/// So that the two above can't pass because the sources are read wrongly.
#[test]
fn the_reading_of_the_sources_sees_each_kind_of_gate() {
    for (predicate, expected) in [
        ("test", Some(false)),
        (r#"feature = "debug-probes""#, Some(false)),
        (r#"any(test, feature = "debug-probes")"#, Some(false)),
        (r#"not(any(test, feature = "debug-probes"))"#, Some(true)),
        (r#"all(windows, feature = "debug-probes")"#, Some(false)),
        (r#"any(windows, feature = "debug-probes", test)"#, None),
        (r#"all(windows, not(feature = "debug-probes"))"#, None),
        (r#"feature = "other""#, None),
        ("windows", None),
    ] {
        assert_eq!(holds(predicate), expected, "{predicate}");
    }

    let text = r#"
#[cfg(any(test, feature = "debug-probes"))]
/// A comment and another attribute.
#[allow(unused)]
pub mod debug;
#[cfg(not(any(test, feature = "debug-probes")))]
mod open_debug;
#[cfg(any(
    windows,
    feature = "debug-probes",
))]
pub(crate) mod debug_line;
#[cfg(windows)]
mod sample;
mod plain;
#[cfg(all(
    windows,
    feature = "debug-probes"
))]
mod samples;

fn read() {
    #[cfg(feature = "debug-probes")]
    let gated = std::env::var("A");
}

#[cfg(test)]
fn long(
    name: &str,
) -> Option<String> {
    std::env::var(name).ok()
}

#[cfg(test)]
mod tests {
    mod debug {}
    fn reads() {
        std::env::var_os("B");
    }
}
"#;
    let mut found = Found::default();
    let modules = found.read("file", text);
    assert_eq!(
        found.modules,
        ["file: open_debug", "file: debug_line", "file: sample"]
    );
    assert!(found.reads.is_empty());
    assert!(modules.iter().any(|(name, ..)| name == "plain"));

    found.read(
        "after",
        "#[cfg(test)]\nuse std::fmt;\nfn read() {\n    std::env::var_os(\"C\");\n}\n",
    );
    assert_eq!(found.reads, ["after"]);
}
