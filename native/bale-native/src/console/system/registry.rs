//! The time zones that Windows knows, from its registry.

use std::ffi::c_void;

use bale_core::time_zone::{YearRules, ZoneEntry, ZoneRule};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_ROUTINE_FLAGS, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows_core::{HSTRING, PCWSTR, PWSTR, h, w};

use super::region::until_nul;

/// The longest name of a key, in UTF-16.
const NAME: usize = 256;
/// The bytes of a `TZI`.
const RULE: usize = 44;

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: opened by this value, and closed only here.
        _ = unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    fn open(parent: HKEY, name: &HSTRING) -> Option<Self> {
        let mut key = HKEY::default();
        // SAFETY: `parent` is open, and the name has its end.
        let opened = unsafe { RegOpenKeyExW(parent, name, None, KEY_READ, &mut key) };
        (opened == ERROR_SUCCESS).then_some(Self(key))
    }

    /// The bytes of a value, if it is one of the kind asked for and no longer than `to`.
    fn read(&self, name: PCWSTR, kind: REG_ROUTINE_FLAGS, to: &mut [u8]) -> Option<usize> {
        let mut size = u32::try_from(to.len()).ok()?;
        let room = to.as_mut_ptr().cast::<c_void>();
        // SAFETY: the key is open, the name has its end, and `to` has room for `size` bytes.
        let read =
            unsafe { RegGetValueW(self.0, None, name, kind, None, Some(room), Some(&mut size)) };
        (read == ERROR_SUCCESS).then_some(usize::try_from(size).ok()?)
    }

    fn number(&self, name: PCWSTR) -> Option<i32> {
        let mut bytes = [0; 4];
        self.read(name, RRF_RT_REG_DWORD, &mut bytes)?;
        Some(i32::from_le_bytes(bytes))
    }

    fn text(&self, name: PCWSTR) -> Option<String> {
        let mut bytes = [0; NAME * 2];
        let size = self.read(name, RRF_RT_REG_SZ, &mut bytes)?;
        let (units, _) = bytes[..size].as_chunks();
        let text: Vec<u16> = units.iter().copied().map(u16::from_le_bytes).collect();
        Some(until_nul(&text))
    }

    fn rule(&self, name: PCWSTR) -> Option<ZoneRule> {
        let mut bytes = [0; RULE];
        let size = self.read(name, RRF_RT_REG_BINARY, &mut bytes)?;
        ZoneRule::read(&bytes[..size])
    }

    fn name_of(&self, index: u32) -> Option<String> {
        let mut name = [0_u16; NAME];
        let mut length = NAME as u32;
        let to = Some(PWSTR(name.as_mut_ptr()));
        // SAFETY: the key is open, and `name` has room for `length` units.
        let found =
            unsafe { RegEnumKeyExW(self.0, index, to, &mut length, None, None, None, None) };
        (found == ERROR_SUCCESS).then(|| until_nul(&name))
    }
}

fn all_zones() -> Option<Key> {
    let name = h!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones");
    Key::open(HKEY_LOCAL_MACHINE, name)
}

pub fn zones() -> Vec<String> {
    let Some(all) = all_zones() else {
        return Vec::new();
    };
    (0..).map_while(|index| all.name_of(index)).collect()
}

pub fn zone(name: &str) -> Option<ZoneEntry> {
    let key = Key::open(all_zones()?.0, &HSTRING::from(name))?;
    let years = Key::open(key.0, h!("Dynamic DST"));
    Some(ZoneEntry {
        rule: key.rule(w!("TZI")),
        standard_name: key.text(w!("Std")).unwrap_or_default(),
        years: years.map(|years| year_rules(&years)),
    })
}

fn year_rules(key: &Key) -> YearRules {
    let (first, last) = (key.number(w!("FirstEntry")), key.number(w!("LastEntry")));
    let of_year = |year: i32| {
        let year = HSTRING::from(year.to_string());
        key.rule(PCWSTR(year.as_ptr()))
    };
    let years = first.zip(last).map(|(first, last)| first..=last);
    YearRules {
        first,
        last,
        rules: years
            .into_iter()
            .flatten()
            .take(MOST_YEARS)
            .map(of_year)
            .collect(),
    }
}

/// More than any zone has, should the registry hold nonsense.
const MOST_YEARS: usize = 1000;
