//! The exports in this crate's sources against the lists by which the package's build checks a finished bale_gpu.dll
//! (native/bale-xbox/package/gpu_exports.py). Release packages are built only on request, so a probe that loses its Cargo
//! feature would otherwise be seen only then.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Each export's name, and whether a feature of the debug server gates it.
type Exports = BTreeMap<String, bool>;

fn crate_folder() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// The attributes and comments directly above a line.
fn attributes<'a>(lines: &[&'a str], at: usize) -> Vec<&'a str> {
    let above = lines[..at].iter().rev().map(|line| line.trim());
    above
        .take_while(|line| line.starts_with("#[") || line.starts_with("//"))
        .collect()
}

fn is_debug_only(attributes: &[&str]) -> bool {
    let gates = |line: &&str| {
        line.starts_with("#[cfg(")
            && ["debug-probes", "stage-timing"]
                .iter()
                .any(|feature| line.contains(&format!("feature = \"{feature}\"")))
    };
    attributes.iter().any(gates)
}

/// `pub unsafe extern "C" fn bale_x(`: `bale_x`.
fn export_name(line: &str) -> Option<&str> {
    let line = line.trim_start().strip_prefix("pub ")?;
    let line = line.strip_prefix("unsafe ").unwrap_or(line);
    let name = line.strip_prefix("extern \"C\" fn ")?.split('(').next()?;
    name.starts_with("bale_").then_some(name)
}

/// `pub(crate) mod x;`: `x`.
fn module_name(line: &str) -> Option<&str> {
    let line = line.trim();
    let line = match line.strip_prefix("pub") {
        Some(rest) => rest.trim_start_matches(|each| each != ' ').trim_start(),
        None => line,
    };
    line.strip_prefix("mod ")?.strip_suffix(';')
}

/// The file of a module that `file` declares: where `#[path]` says, `x.rs` or `x/mod.rs`.
fn module_file(file: &Path, name: &str, attributes: &[&str]) -> PathBuf {
    let folder = file.parent().unwrap();
    let path = attributes.iter().find_map(|line| {
        let path = line.strip_prefix("#[path = \"")?;
        path.strip_suffix("\"]")
    });
    if let Some(path) = path {
        return folder.join(path);
    }
    let folder = if file.ends_with("lib.rs") || file.ends_with("mod.rs") {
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

/// The exports of a module's file and of the modules under it, which its gate gates too.
fn read_module(file: &Path, is_gated: bool, exports: &mut Exports) {
    let text = fs::read_to_string(file).unwrap_or_else(|error| panic!("{file:?}: {error}"));
    let lines: Vec<_> = text.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        let above = attributes(&lines, at);
        let is_gated = is_gated || is_debug_only(&above);
        if let Some(name) = export_name(line) {
            let is_exported = above.iter().any(|line| line.contains("no_mangle"));
            assert!(is_exported, "{name} has no no_mangle");
            let earlier = exports.insert(name.to_owned(), is_gated);
            assert_eq!(earlier, None, "{name} is there twice");
        } else if let Some(name) = module_name(line)
            && !above.contains(&"#[cfg(test)]")
        {
            read_module(&module_file(file, name, &above), is_gated, exports);
        }
    }
}

fn exports() -> Exports {
    let mut exports = Exports::new();
    read_module(&crate_folder().join("src/lib.rs"), false, &mut exports);
    exports
}

/// A tuple of names in gpu_exports.py, sorted.
fn package_list(name: &str) -> Vec<String> {
    let file = crate_folder().join("../bale-xbox/package/gpu_exports.py");
    let text = fs::read_to_string(file).unwrap();
    let list = text.split_once(&format!("\n{name} = (\n"));
    let list = list.unwrap_or_else(|| panic!("no list {name}")).1;
    let list = list.split_once("\n)").unwrap().0;
    let mut names: Vec<_> = list
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect();
    names.sort();
    assert!(!names.is_empty(), "{name} is empty");
    names
}

fn names(exports: &Exports, is_gated: bool) -> Vec<&str> {
    let wanted = exports.iter().filter(|(_, gated)| **gated == is_gated);
    wanted.map(|(name, _)| name.as_str()).collect()
}

#[test]
fn the_debug_list_is_exactly_the_exports_behind_the_debug_features() {
    assert_eq!(package_list("GPU_DEBUG_EXPORTS"), names(&exports(), true));
}

#[test]
fn the_list_for_every_build_is_exactly_the_other_exports() {
    assert_eq!(package_list("GPU_EXPORTS"), names(&exports(), false));
}

#[test]
fn removed_exports_have_not_come_back() {
    let exports = exports();
    for name in package_list("GPU_REMOVED_EXPORTS") {
        assert!(!exports.contains_key(&name), "{name} is exported again");
    }
}

/// So that both lists can't be wrong together with the reading of the sources: gates on a module, on a function and none.
#[test]
fn the_reading_of_the_sources_sees_each_kind_of_gate() {
    let exports = exports();
    for (name, is_gated) in [
        ("bale_memprobe_create", true),
        ("bale_tonemap_peak_read", true),
        ("bale_frame_observer_create", true),
        ("bale_gpu_engine_present", true),
        ("bale_gpu_debug_heap_bytes", true),
        ("bale_mem_snapshot", true),
        ("bale_mem_reset_peaks", true),
        ("bale_mem_underflows", true),
        ("bale_gpu_engine_session_open_target", false),
        ("bale_gpu_engine_session_events", false),
        ("bale_sub_overlay_load_text_styled", false),
        ("bale_mem_abi_version", false),
        ("bale_mem_account", false),
        ("bale_grain_gpu_apply", false),
        ("bale_tonemap_apply", false),
        ("bale_ui_gradient_render", false),
        ("bale_gpu_dolby_output", false),
    ] {
        assert_eq!(exports.get(name), Some(&is_gated), "{name}");
    }
}
