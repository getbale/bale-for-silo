//! Which threads the program has, the time they had, and how long the window's keeps others waiting.

use std::ffi::c_void;
use std::path::Path;
use std::sync::mpsc::channel;
use std::thread as std_thread;
use std::time::{Duration, Instant};

use bale_app::debug_server::threads::Thread;
use bale_app::debug_server::ui_delay::Delay;
use ui::win::UiThread;
use windows::Wdk::System::Threading::{NtQueryInformationThread, THREADINFOCLASS};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HLOCAL, HMODULE, LocalFree};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, GetProcessTimes,
    GetThreadDescription, GetThreadTimes, OpenThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
    THREAD_QUERY_INFORMATION, THREAD_QUERY_LIMITED_INFORMATION,
};
use windows_core::PCWSTR;

/// `ThreadQuerySetWin32StartAddress`.
const START_ADDRESS: THREADINFOCLASS = THREADINFOCLASS(9);
/// Between two pieces of work for the window's thread.
const PERIOD_MS: f64 = 10.0;
const GIVE_UP: Duration = Duration::from_secs(10);

/// A handle that is closed when it is no longer used.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle is this value's alone.
        _ = unsafe { CloseHandle(self.0) };
    }
}

fn ticks(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

/// Every thread of this program, with the time it has had. Err: why not.
pub fn threads() -> Result<Vec<Thread>, String> {
    // SAFETY: a snapshot of every thread there is, which needs no process.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    let snapshot = snapshot.map(Owned).map_err(|error| {
        let hr = error.code().0;
        format!("CreateToolhelp32Snapshot unavailable: 0x{hr:08X}")
    })?;
    // SAFETY: this only reads a number.
    let ours = unsafe { GetCurrentProcessId() };
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..THREADENTRY32::default()
    };
    let mut threads = Vec::new();
    // SAFETY: the snapshot is open, and the entry says its size.
    let mut is_there = unsafe { Thread32First(snapshot.0, &mut entry) }.is_ok();
    while is_there {
        if entry.th32OwnerProcessID == ours {
            threads.extend(look_at(entry.th32ThreadID));
        }
        // SAFETY: as above.
        is_there = unsafe { Thread32Next(snapshot.0, &mut entry) }.is_ok();
    }
    Ok(threads)
}

/// None: it is gone by now.
fn look_at(id: u32) -> Option<Thread> {
    let access = THREAD_QUERY_INFORMATION | THREAD_QUERY_LIMITED_INFORMATION;
    // SAFETY: the id is a number; a handle that comes back is this function's.
    let thread = unsafe { OpenThread(access, false, id) }.ok().map(Owned)?;
    let [mut begun, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the handle is open, and the four times are writable.
    unsafe { GetThreadTimes(thread.0, &mut begun, &mut ended, &mut kernel, &mut user) }.ok()?;
    let ticks = ticks(kernel) + ticks(user);
    let group = name(thread.0).map_or_else(
        || format!("start:{}", began_in(thread.0)),
        |name| format!("name:{name}"),
    );
    Some(Thread { id, group, ticks })
}

fn name(thread: HANDLE) -> Option<String> {
    // SAFETY: the handle is open.
    let text = unsafe { GetThreadDescription(thread) }.ok()?;
    if text.is_null() {
        return None;
    }
    // SAFETY: the text ends in a zero, and is this function's to free.
    let name = unsafe {
        let name = String::from_utf16_lossy(text.as_wide());
        LocalFree(Some(HLOCAL(text.as_ptr().cast())));
        name
    };
    Some(name).filter(|name| !name.is_empty())
}

/// The library's file name alone: a path says where the app is installed.
fn began_in(thread: HANDLE) -> String {
    let mut address: *mut c_void = std::ptr::null_mut();
    let size = size_of_val(&address) as u32;
    let out = (&raw mut address).cast();
    // SAFETY: the handle is open, and there is room for the address.
    let read =
        unsafe { NtQueryInformationThread(thread, START_ADDRESS, out, size, std::ptr::null_mut()) };
    if read.0 != 0 || address.is_null() {
        return "unknown".to_owned();
    }
    let mut library = HMODULE::default();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: with this flag the name is any address, which is only looked up.
    let found = unsafe { GetModuleHandleExW(flags, PCWSTR(address.cast()), &mut library) };
    if found.is_err() {
        return "unmapped".to_owned();
    }
    let mut path = [0; 520];
    // SAFETY: the library has a thread of this program in it.
    let length = unsafe { GetModuleFileNameW(Some(library), &mut path) } as usize;
    let path = String::from_utf16_lossy(&path[..length.min(path.len())]);
    let file = Path::new(&path).file_name();
    file.map_or_else(
        || "unnamed-module".to_owned(),
        |file| file.to_string_lossy().into_owned(),
    )
}

/// The time that the whole program had, or an HRESULT.
pub fn process_ticks() -> Result<u64, i32> {
    let [mut begun, mut ended, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the pseudo handle needs no closing, and the four times are writable.
    let read = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut begun,
            &mut ended,
            &mut kernel,
            &mut user,
        )
    };
    read.map(|()| ticks(kernel) + ticks(user))
        .map_err(|error| error.code().0)
}

/// Hands the window's thread an empty piece of work every 10 ms and sees when it was done.
pub fn ui_delays(ui: &UiThread, seconds: u64) -> Vec<Delay> {
    // Ahead of the work it measures against: its own late start would count as the window's. This thread ends with the answer.
    // SAFETY: the pseudo handle needs no closing.
    _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    let mut delays = Vec::new();
    let clock = Instant::now();
    let now = move || clock.elapsed().as_secs_f64() * 1000.0;
    while clock.elapsed() < Duration::from_secs(seconds) {
        let at = now();
        let (sender, done) = channel();
        ui.post(move || _ = sender.send(now()));
        let Ok(ran) = done.recv_timeout(GIVE_UP) else {
            let waited = GIVE_UP.as_secs_f64() * 1000.0;
            delays.push(Delay { at, waited });
            break;
        };
        let waited = ran - at;
        delays.push(Delay { at, waited });
        let rest = PERIOD_MS - (now() - at);
        if rest > 0.0 {
            std_thread::sleep(Duration::from_millis(rest.ceil() as u64));
        }
    }
    delays
}
