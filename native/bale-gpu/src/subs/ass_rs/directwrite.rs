//! The fonts of Windows for ass-rs, asked for as an app package may: DirectWrite's system fallback and its system collection.
//!
//! ass-rs lists the fonts folder by itself, which an Xbox in Dev Mode lets an app read (seen on 2026-12-30). When that gives nothing,
//! DirectWrite names the installed fonts, and reads those whose files can't be opened.

use std::collections::HashSet;
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use fontdb::{Database, Source};
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, Interface, OutRef, Result, implement, w};

use super::fonts::{Installed, SystemFonts, Way, in_folder, keep_mapped};

/// The system's fonts, through DirectWrite's shared factory. `None`: it can't be had, so nothing stands in for another font.
pub struct DirectWrite {
    factory: Option<IDWriteFactory2>,
    fallback: Option<IDWriteFontFallback>,
}

impl DirectWrite {
    pub fn new() -> Self {
        // SAFETY: a plain constructor.
        let factory: Option<IDWriteFactory2> =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.ok();
        // SAFETY: a live factory.
        let system = |factory: &IDWriteFactory2| unsafe { factory.GetSystemFontFallback() }.ok();
        DirectWrite {
            fallback: factory.as_ref().and_then(system),
            factory,
        }
    }
}

impl Default for DirectWrite {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemFonts for DirectWrite {
    /// Once in the process: the fonts don't change while the app runs, and a film's opening shouldn't wait for them again.
    fn installed(&self) -> Arc<Installed> {
        static FOUND: OnceLock<Arc<Installed>> = OnceLock::new();
        let find = || {
            let start = Instant::now();
            let (mut database, mut way) = (in_folder(), Way::Folder);
            if database.is_empty() {
                way = Way::DirectWrite;
                if let Some(factory) = &self.factory {
                    // What was found until something failed is better than nothing.
                    let _ = add_system_collection(factory, &mut database);
                }
            }
            // SAFETY: these are the system's fonts, which don't change while an app runs.
            unsafe { keep_mapped(&mut database) };
            let installed = Installed::new(database, way, start.elapsed());
            installed.fonts.read_font_names();
            Arc::new(installed)
        };
        Arc::clone(FOUND.get_or_init(find))
    }

    fn fallback(&self, character: Option<char>) -> Option<String> {
        family_with(self.fallback.as_ref()?, character).ok()?
    }
}

/// The family in which the system's programs draw `character`, as libass asks for it: from Arial, in no language, a little heavier than
/// normal. A family that lacks the character after all is no answer.
fn family_with(fallback: &IDWriteFontFallback, character: Option<char>) -> Result<Option<String>> {
    let mut units = [0; 2];
    let text = character.unwrap_or('a').encode_utf16(&mut units);
    let length = text.len() as u32;
    let source: IDWriteTextAnalysisSource = Text { units, length }.into();
    let mut font = None;
    let (mut mapped, mut scale) = (0, 0.0);
    // SAFETY: a live interface; the text has `length` units, and the numbers and the font are writable.
    unsafe {
        fallback.MapCharacters(
            &source,
            0,
            length,
            None,
            w!("Arial"),
            DWRITE_FONT_WEIGHT_MEDIUM,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            &mut mapped,
            &mut font,
            &mut scale,
        )?;
    }
    let Some(font) = font else {
        return Ok(None);
    };
    if let Some(character) = character {
        // SAFETY: a live interface.
        let has_it = unsafe { font.HasCharacter(character.into()) }?;
        if !has_it.as_bool() {
            return Ok(None);
        }
    }
    family_of(&font).map(Some)
}

/// The font's family by the name that scripts use for it: Windows's older one, where each family has four styles at most.
fn family_of(font: &IDWriteFont) -> Result<String> {
    let (mut names, mut exists) = (None, BOOL::default());
    // SAFETY: live interfaces; the names and the flag are writable.
    unsafe {
        font.GetInformationalStrings(
            DWRITE_INFORMATIONAL_STRING_WIN32_FAMILY_NAMES,
            &mut names,
            &mut exists,
        )?;
        let names = match names.filter(|_| exists.as_bool()) {
            Some(names) => names,
            None => font.GetFontFamily()?.GetFamilyNames()?,
        };
        let mut name = vec![0; names.GetStringLength(0)? as usize + 1];
        names.GetString(0, &mut name)?;
        name.pop();
        Ok(String::from_utf16_lossy(&name))
    }
}

/// One character as a text to analyse: from left to right, in no language.
#[implement(IDWriteTextAnalysisSource)]
struct Text {
    units: [u16; 2],
    length: u32,
}

impl IDWriteTextAnalysisSource_Impl for Text_Impl {
    fn GetTextAtPosition(
        &self,
        position: u32,
        text: *mut *mut u16,
        length: *mut u32,
    ) -> Result<()> {
        let rest = self.units[..self.length as usize].get(position as usize..);
        let rest = rest.unwrap_or_default();
        let start = if rest.is_empty() {
            std::ptr::null_mut()
        } else {
            rest.as_ptr().cast_mut()
        };
        // SAFETY: DirectWrite gives writable places, and only reads the text, which lives as long as this object.
        unsafe {
            text.write(start);
            length.write(rest.len() as u32);
        }
        Ok(())
    }

    fn GetTextBeforePosition(
        &self,
        position: u32,
        text: *mut *mut u16,
        length: *mut u32,
    ) -> Result<()> {
        let before = position.min(self.length);
        let start = if before == 0 {
            std::ptr::null_mut()
        } else {
            self.units.as_ptr().cast_mut()
        };
        // SAFETY: as above.
        unsafe {
            text.write(start);
            length.write(before);
        }
        Ok(())
    }

    fn GetParagraphReadingDirection(&self) -> DWRITE_READING_DIRECTION {
        DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
    }

    fn GetLocaleName(&self, position: u32, length: *mut u32, name: *mut *mut u16) -> Result<()> {
        // SAFETY: DirectWrite gives writable places; the name is a constant that ends with a null.
        unsafe {
            length.write(self.length.saturating_sub(position));
            name.write(w!("").as_ptr().cast_mut());
        }
        Ok(())
    }

    fn GetNumberSubstitution(
        &self,
        position: u32,
        length: *mut u32,
        substitution: OutRef<IDWriteNumberSubstitution>,
    ) -> Result<()> {
        // SAFETY: DirectWrite gives a writable place.
        unsafe { length.write(self.length.saturating_sub(position)) };
        substitution.write(None)
    }
}

/// Adds the fonts that are installed on this machine, each file once.
fn add_system_collection(factory: &IDWriteFactory2, database: &mut Database) -> Result<()> {
    let mut collection = None;
    let mut seen = HashSet::new();
    // SAFETY: live interfaces; the collection is writable, and the numbers are below the counts.
    unsafe {
        factory.GetSystemFontCollection(&mut collection, false)?;
        let Some(collection) = collection else {
            return Ok(());
        };
        for family in 0..collection.GetFontFamilyCount() {
            let Ok(family) = collection.GetFontFamily(family) else {
                continue;
            };
            for font in 0..family.GetFontCount() {
                // One that can't be read doesn't keep the others away.
                let _ = family
                    .GetFont(font)
                    .and_then(|font| add_file(&font, &mut seen, database));
            }
        }
    }
    Ok(())
}

/// Adds the file of `font`, with all fonts in it, unless its key was `seen`.
fn add_file(
    font: &IDWriteFont,
    seen: &mut HashSet<Vec<u8>>,
    database: &mut Database,
) -> Result<()> {
    // SAFETY: live interfaces; a font of the formats that ass-rs reads has one file, for which there is room. The key belongs to
    // the file, which outlives its uses here.
    unsafe {
        if font.GetSimulations() != DWRITE_FONT_SIMULATIONS_NONE {
            // DirectWrite makes it from another one. ass-rs does that by itself.
            return Ok(());
        }
        let face = font.CreateFontFace()?;
        let (mut count, mut file) = (0, None);
        face.GetFiles(&mut count, None)?;
        if count != 1 {
            return Ok(());
        }
        face.GetFiles(&mut count, Some(&mut file))?;
        let Some(file) = file else {
            return Ok(());
        };
        let (mut key, mut size) = (std::ptr::null_mut(), 0);
        file.GetReferenceKey(&mut key, &mut size)?;
        if !seen.insert(std::slice::from_raw_parts(key.cast::<u8>(), size as usize).to_vec()) {
            return Ok(());
        }
        let loader = file.GetLoader()?;
        let is_read = path(&loader, key, size).is_some_and(|path| {
            // Without its bytes: ass-rs maps the file while it uses the font.
            database.load_font_file(path).is_ok()
        });
        if !is_read {
            let stream = loader.CreateStreamFromKey(key, size)?;
            let bytes = StreamBytes::of(stream)?;
            database.load_font_source(Source::Binary(Arc::new(bytes)));
        }
    }
    Ok(())
}

/// Where the file is, if it is on this machine.
///
/// # Safety
/// `key` has `size` bytes, and is one of the loader's.
unsafe fn path(loader: &IDWriteFontFileLoader, key: *const c_void, size: u32) -> Option<PathBuf> {
    let loader: IDWriteLocalFontFileLoader = loader.cast().ok()?;
    // SAFETY: forwarded contract; there is room for the path and the null after it.
    let path = unsafe {
        let mut path = vec![0; loader.GetFilePathLengthFromKey(key, size).ok()? as usize + 1];
        loader.GetFilePathFromKey(key, size, &mut path).ok()?;
        path.pop();
        path
    };
    Some(OsString::from_wide(&path).into())
}

/// A font file that DirectWrite reads. It keeps the file mapped as long as this lives, so this isn't a copy, and only what is read of
/// it takes memory.
struct StreamBytes {
    stream: IDWriteFontFileStream,
    start: *const u8,
    size: usize,
    /// What the fragment is given back with.
    context: *mut c_void,
}

// SAFETY: the bytes don't change until Drop, and DirectWrite's objects can be used on any thread (windows-rs says so of the stream).
unsafe impl Send for StreamBytes {}
// SAFETY: as above.
unsafe impl Sync for StreamBytes {}

impl StreamBytes {
    fn of(stream: IDWriteFontFileStream) -> Result<Self> {
        let (mut start, mut context) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: a live interface; the whole file is asked for, and both pointers are writable.
        let size = unsafe {
            let size = stream.GetFileSize()?;
            stream.ReadFileFragment(&mut start, 0, size, &mut context)?;
            size as usize
        };
        Ok(StreamBytes {
            stream,
            start: start.cast(),
            size,
            context,
        })
    }
}

impl AsRef<[u8]> for StreamBytes {
    fn as_ref(&self) -> &[u8] {
        if self.start.is_null() {
            return &[];
        }
        // SAFETY: DirectWrite gave `size` bytes there, until Drop gives them back.
        unsafe { std::slice::from_raw_parts(self.start, self.size) }
    }
}

impl Drop for StreamBytes {
    fn drop(&mut self) {
        // SAFETY: the fragment that `of` got, given back once.
        unsafe { self.stream.ReleaseFileFragment(self.context) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the system has the family that the fallback starts from. Wine has not.
    fn has_arial(system: &DirectWrite) -> bool {
        let factory = system.factory.as_ref().expect("a factory");
        let (mut collection, mut index, mut exists) = (None, 0, BOOL::default());
        // SAFETY: live interfaces; everything that is asked for is writable.
        unsafe {
            factory
                .GetSystemFontCollection(&mut collection, false)
                .expect("a collection");
            collection
                .expect("a collection")
                .FindFamilyName(w!("Arial"), &mut index, &mut exists)
                .expect("an answer");
        }
        exists.as_bool()
    }

    #[test]
    fn a_character_has_a_family() {
        let system = DirectWrite::new();
        if has_arial(&system) {
            assert_eq!(system.fallback(Some('a')).as_deref(), Some("Arial"));
            assert_eq!(system.fallback(None).as_deref(), Some("Arial"));
        }
        // It is no character, so no font has it.
        assert_eq!(system.fallback(Some('\u{10FFFF}')), None);
    }

    #[test]
    fn the_installed_fonts_are_found_without_their_folder() {
        let system = DirectWrite::new();
        let mut database = Database::new();
        let factory = system.factory.as_ref().expect("a factory");
        add_system_collection(factory, &mut database).expect("a collection");
        assert!(!database.is_empty());
        let mut faces = HashSet::new();
        for face in database.faces() {
            let place = (format!("{:?}", face.source), face.index);
            assert!(faces.insert(place), "a font is listed twice");
        }
    }

    #[test]
    fn a_file_that_only_the_system_reads_has_all_its_bytes() {
        let system = DirectWrite::new();
        let factory = system.factory.as_ref().expect("a factory");
        let mut collection = None;
        // SAFETY: live interfaces; everything that is asked for is writable.
        let (stream, path) = unsafe {
            factory
                .GetSystemFontCollection(&mut collection, false)
                .expect("a collection");
            let family = collection.expect("a collection").GetFontFamily(0);
            let font = family.expect("a family").GetFont(0).expect("a font");
            let (face, mut file) = (font.CreateFontFace().expect("a face"), None);
            face.GetFiles(&mut 1, Some(&mut file)).expect("a file");
            let (mut key, mut size) = (std::ptr::null_mut(), 0);
            let file = file.expect("a file");
            file.GetReferenceKey(&mut key, &mut size).expect("a key");
            let loader = file.GetLoader().expect("a loader");
            let stream = loader.CreateStreamFromKey(key, size).expect("a stream");
            (stream, path(&loader, key, size).expect("a path"))
        };
        let bytes = StreamBytes::of(stream).expect("the bytes");
        assert!(bytes.as_ref() == std::fs::read(path).expect("the file"));
        let mut database = Database::new();
        database.load_font_source(Source::Binary(Arc::new(bytes)));
        assert!(!database.is_empty());
    }
}
