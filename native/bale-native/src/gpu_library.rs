//! The functions of bale_gpu.dll that this library calls, looked up in the DLL beside this one.

use std::ffi::CStr;
use std::sync::OnceLock;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadPackagedLibrary};
use windows_core::{PCSTR, w};

use crate::gpu_layer::{
    CAPTIONS_ABI, CaptionFunctions, Export, Libraries, Missing, SUBTITLES_ABI, SubtitleFunctions,
};

pub const BALE_GPU: Libraries = Libraries {
    subtitles,
    captions,
};

fn subtitles() -> Result<SubtitleFunctions, Missing> {
    static FOUND: OnceLock<Result<SubtitleFunctions, Missing>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let library = library(c"bale_sub_abi_version", SUBTITLES_ABI)?;
        // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
        unsafe { SubtitleFunctions::find(|name| export(library, name)) }.ok_or(Missing::Function)
    })
}

fn captions() -> Result<CaptionFunctions, Missing> {
    static FOUND: OnceLock<Result<CaptionFunctions, Missing>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let library = library(c"bale_cc_abi_version", CAPTIONS_ABI)?;
        // SAFETY: the library is bale_gpu.dll, in the version whose functions these are.
        unsafe { CaptionFunctions::find(|name| export(library, name)) }.ok_or(Missing::Function)
    })
}

/// bale_gpu.dll, if its function `version` answers `expected`: only then do the others take what they are given here.
pub fn library(version: &CStr, expected: u32) -> Result<HMODULE, Missing> {
    // SAFETY: a library of this package. It stays loaded until the process ends.
    let library =
        unsafe { LoadPackagedLibrary(w!("bale_gpu.dll"), None) }.map_err(|_| Missing::Library)?;
    let version = export(library, version).ok_or(Missing::Function)?;
    // SAFETY: every version of the library has these two functions, which take nothing and answer a number.
    let version =
        unsafe { std::mem::transmute::<Export, unsafe extern "C" fn() -> u32>(version)() };
    if version == expected {
        Ok(library)
    } else {
        Err(Missing::Abi(version))
    }
}

pub fn export(library: HMODULE, name: &CStr) -> Option<Export> {
    // SAFETY: a loaded library, and a name that ends in a zero byte.
    unsafe { GetProcAddress(library, PCSTR(name.as_ptr().cast())) }
}
