//! huitzil_packet_source.dll, an optional library that reads HLS into packets. No build packages it: without the file nothing is
//! loaded, and HLS plays through Bale's own reader. It is loaded on first use, with `packet-source on` or when somebody asks for its
//! state, and never freed: its threads and packets can outlive the player that opened them.

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;

use bale_app::player_host::debug::Packets;
use bale_core::film_media::PACKETS_VERSION as VERSION;
use windows::ApplicationModel::Package;
use windows::Win32::Foundation::{HMODULE, WIN32_ERROR};
use windows::Win32::System::LibraryLoader::LoadPackagedLibrary;
use windows_core::HSTRING;

use crate::app_log;
use crate::gpu_layer::Export;
use crate::gpu_library::export;

pub const FILE: &str = "huitzil_packet_source.dll";

/// Gives the table of its functions for a version, or null.
type GetApi = unsafe extern "C" fn(version: u32) -> *const c_void;

/// The first call loads it, which takes a while.
pub fn packets() -> &'static Packets {
    static LOADED: OnceLock<Packets> = OnceLock::new();
    LOADED.get_or_init(|| {
        let packets = match load() {
            Ok(functions) => Packets {
                functions,
                detail: format!("version {VERSION} ready"),
            },
            Err(detail) => Packets {
                functions: 0,
                detail,
            },
        };
        app_log::info(&format!("player: {FILE} {}", packets.detail));
        packets
    })
}

fn load() -> Result<u64, String> {
    let file = file().map_err(|error| format!("check failed (0x{:08X})", error.code().0))?;
    if !file.exists() {
        return Err("not packaged".to_owned());
    }
    let library = library()?;
    let name = c"huitzil_packet_source_get_api";
    let get = export(library, name)
        .ok_or_else(|| format!("has no {}", name.to_str().unwrap_or_default()))?;
    // SAFETY: what the library has by this name takes a version and gives a pointer that stays good.
    let functions = unsafe { std::mem::transmute::<Export, GetApi>(get)(VERSION) };
    if functions.is_null() {
        return Err(format!("does not support version {VERSION}"));
    }
    Ok(functions.expose_provenance() as u64)
}

fn file() -> windows_core::Result<PathBuf> {
    let folder = Package::Current()?.InstalledLocation()?.Path()?;
    Ok(PathBuf::from(folder.to_os_string()).join(FILE))
}

fn library() -> Result<HMODULE, String> {
    // SAFETY: a library of this package. It stays loaded until the process ends.
    let library = unsafe { LoadPackagedLibrary(&HSTRING::from(FILE), None) };
    library.map_err(|error| {
        let code = WIN32_ERROR::from_error(&error).map_or(0, |error| error.0);
        format!("failed to load (error {code})")
    })
}
