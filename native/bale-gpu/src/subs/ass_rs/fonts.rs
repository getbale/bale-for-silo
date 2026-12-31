//! The fonts that ass-rs draws with: which ones are installed, and which one stands in for another. What asks Windows is in
//! `directwrite`.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use ass_renderer::RenderContext;
use ass_renderer::pipeline::platform_fonts::PlatformFonts;
use fontdb::{Database, Source};

/// The fonts of the system.
pub trait SystemFonts: Send + Sync {
    /// Looks for them the first time, which can take a while.
    fn installed(&self) -> Arc<Installed>;

    /// The family that has `character`, as the system's own programs would pick it. Without one, the family for any text.
    fn fallback(&self, character: Option<char>) -> Option<String>;
}

/// The installed fonts.
pub struct Installed {
    /// Every renderer shares what was read of these fonts. The context is of no use to draw with: it has no size.
    pub fonts: RenderContext,
    pub found: Found,
}

/// How many were found, by which way, and how long it took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub way: Way,
    /// Fonts; one file can hold several.
    pub faces: usize,
    /// Files that are read by their path.
    pub paths: usize,
    /// Files whose bytes only the system can give.
    pub streams: usize,
    pub took: Duration,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    None,
    /// The fonts folder was read.
    Folder,
    /// DirectWrite named them, since the folder can't be read or has none.
    DirectWrite,
}

impl Way {
    pub const fn name(self) -> &'static str {
        match self {
            Way::None => "nowhere",
            Way::Folder => "in the fonts folder",
            Way::DirectWrite => "through DirectWrite",
        }
    }
}

impl Installed {
    /// What was found by `way`.
    pub fn new(database: Database, way: Way, took: Duration) -> Self {
        let mut paths = HashSet::new();
        let mut streams = HashSet::new();
        for face in database.faces() {
            match &face.source {
                Source::File(path) | Source::SharedFile(path, _) => {
                    paths.insert(path.as_path());
                }
                Source::Binary(bytes) => {
                    streams.insert(Arc::as_ptr(bytes).cast::<u8>());
                }
            }
        }
        let faces = database.len();
        let found = Found {
            way: if faces == 0 { Way::None } else { way },
            faces,
            paths: paths.len(),
            streams: streams.len(),
            took,
        };
        let fonts = RenderContext::with_font_database(0, 0, database);
        Installed { fonts, found }
    }
}

/// The fonts in the system's folders, as ass-rs lists them: with the named styles of variable fonts, which it does for no other list.
pub fn in_folder() -> Database {
    RenderContext::new(1, 1).font_database().clone()
}

/// Maps the files of all fonts in `database` until its last copy goes. ass-rs reads a font from there; otherwise it would read the
/// whole file again for every renderer, 20 MB for a Japanese one, and keep a copy.
///
/// # Safety
/// Nothing may change the files as long as the app runs.
pub unsafe fn keep_mapped(database: &mut Database) {
    let faces: Vec<_> = database.faces().map(|face| face.id).collect();
    for face in faces {
        // SAFETY: forwarded contract. A file that can't be mapped stays as it was, and the others of a mapped one are done already.
        unsafe { database.make_shared_face_data(face) };
    }
}

/// Picks the fonts for what a script's own don't have: the system's choice, after a default family like libass's.
pub struct Picker {
    pub system: Arc<dyn SystemFonts>,
    /// `subs::fallback::family_for` the script.
    pub default_family: &'static str,
}

impl PlatformFonts for Picker {
    fn substitutes(&self, family: &str) -> Vec<String> {
        let others = replacement(family).into_iter().chain([self.default_family]);
        let mut families = vec![family.to_owned()];
        for other in others {
            if !families.iter().any(|each| each.eq_ignore_ascii_case(other)) {
                families.push(other.to_owned());
            }
        }
        families
    }

    /// As with libass, the family makes no difference.
    fn fallback(&self, _: &str, character: Option<char>) -> Option<String> {
        self.system.fallback(character)
    }
}

/// What a name stands for that is no family's: the list in libass's DirectWrite provider.
fn replacement(family: &str) -> Option<&'static str> {
    let names = [
        ("sans-serif", "Arial"),
        ("serif", "Times New Roman"),
        ("monospace", "Courier New"),
    ];
    let known = names
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(family));
    known.map(|(_, stands_for)| *stands_for)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A system with one font, the app's own, that stands in for all others.
    pub struct OneFont;

    pub const FONT: &[u8] = include_bytes!("../../../../../assets/app/Fonts/InterTight-Black.ttf");
    pub const FAMILY: &str = "Inter Tight Black";

    impl SystemFonts for OneFont {
        fn installed(&self) -> Arc<Installed> {
            let mut database = Database::new();
            database.load_font_data(FONT.to_vec());
            Arc::new(Installed::new(database, Way::Folder, Duration::ZERO))
        }

        fn fallback(&self, character: Option<char>) -> Option<String> {
            (character != Some('\u{4E00}')).then(|| FAMILY.to_owned())
        }
    }

    #[test]
    fn a_missing_family_has_the_scripts_default_last() {
        let picker = |default_family| Picker {
            system: Arc::new(OneFont),
            default_family,
        };
        let families = |family, default| picker(default).substitutes(family);
        assert_eq!(families("Gone", "Yu Gothic UI"), ["Gone", "Yu Gothic UI"]);
        let serif = ["Serif", "Times New Roman", "Arial"];
        assert_eq!(families("Serif", "Arial"), serif);
        assert_eq!(families("sans-serif", "Arial"), ["sans-serif", "Arial"]);
        assert_eq!(families("ARIAL", "Arial"), ["ARIAL"]);
        let picker = picker("Arial");
        assert_eq!(picker.fallback("Gone", Some('a')).as_deref(), Some(FAMILY));
        assert_eq!(picker.fallback("Gone", Some('\u{4E00}')), None);
    }

    #[test]
    fn fonts_are_counted_by_the_way_they_are_read() {
        let file = std::env::temp_dir().join(format!("bale-font-{}.ttf", std::process::id()));
        std::fs::write(&file, FONT).expect("a file");
        let mut database = Database::new();
        database.load_font_file(&file).expect("the app's font");
        std::fs::remove_file(&file).expect("the file");
        database.load_font_data(FONT.to_vec());
        let found = Installed::new(database, Way::DirectWrite, Duration::ZERO).found;
        assert_eq!(found.way, Way::DirectWrite);
        assert_eq!((found.faces, found.paths, found.streams), (2, 1, 1));
        let none = Installed::new(Database::new(), Way::Folder, Duration::ZERO);
        assert_eq!(none.found.way, Way::None);
    }

    #[test]
    fn a_file_is_mapped_once_and_one_that_is_gone_stays_as_it_was() {
        let file =
            |name| std::env::temp_dir().join(format!("bale-{name}-{}.ttf", std::process::id()));
        let (kept, gone) = (file("kept"), file("gone"));
        let mut database = Database::new();
        for path in [&kept, &kept, &gone] {
            std::fs::write(path, FONT).expect("a file");
            database.load_font_file(path).expect("the app's font");
        }
        std::fs::remove_file(&gone).expect("the file");
        // SAFETY: only this test knows the files, and it doesn't write to them any more.
        unsafe { keep_mapped(&mut database) };
        let mut mapped = Vec::new();
        for face in database.faces() {
            match &face.source {
                Source::SharedFile(path, bytes) => {
                    assert_eq!(path, &kept);
                    assert!((**bytes).as_ref() == FONT);
                    mapped.push(Arc::clone(bytes));
                }
                Source::File(path) => assert_eq!(path, &gone),
                Source::Binary(_) => panic!("nothing was given as bytes"),
            }
        }
        assert_eq!(mapped.len(), 2);
        assert!(Arc::ptr_eq(&mapped[0], &mapped[1]));
        std::fs::remove_file(&kept).expect("the file");
    }
}
