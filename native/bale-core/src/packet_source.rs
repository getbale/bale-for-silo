//! Host ownership of the packet source and the C descriptors it exchanges with the library.

use std::ffi::{CString, c_char, c_void};
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::auth_client::AuthClient;
use crate::media_fault;
use crate::outage_budget::Policy;
use crate::packet_source_net::Host;
use crate::progressive_stream::ProgressiveStats;

/// Of the library's interface (huitzil_packet_source.h); FFmpegInteropX takes only this one too.
pub const VERSION: u32 = 2;
pub(crate) const OK: i32 = 0;
pub(crate) const END: i32 = 1;
pub(crate) const END_EMPTY: i32 = 2;
const CANCELLED: i32 = -7;
pub(crate) const INVALID: i32 = -1;
pub(crate) const INTERNAL: i32 = -9;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[repr(C)]
pub(crate) struct NetRequest {
    pub size: u32,
    pub kind: u32,
    pub uri: *const c_char,
    pub offset: u64,
    pub len: u64,
    pub sequence: u64,
    pub reserved: [u64; 2],
}

#[repr(C)]
pub(crate) struct Net {
    pub size: u32,
    pub ctx: *mut c_void,
    pub open: unsafe extern "C" fn(*mut c_void, *const NetRequest, *mut *mut c_void) -> i32,
    pub read: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut u8, u64) -> i64,
    pub final_uri: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const c_char,
    pub close: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub interrupt: unsafe extern "C" fn(*mut c_void, i32),
    pub released: unsafe extern "C" fn(*mut c_void),
    pub reserved: [u64; 2],
}

#[repr(C)]
struct Config {
    size: u32,
    list_wait_ms: u32,
    start_us: i64,
    tolerance_us: u64,
    queue_bytes: u64,
    reserved: [u64; 2],
}

#[repr(C)]
#[derive(Default)]
struct LibraryInfo {
    size: u32,
    track_count: u32,
    container: u32,
    reserved32: u32,
    landed_us: i64,
    list_position_us: i64,
    duration_us: i64,
    zero_us: i64,
    reserved: [u64; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct State {
    size: u32,
    phase: u32,
    status: i32,
    net_error: i64,
    queued_bytes: u64,
    queued_us: u64,
    reserved: [u64; 2],
}

type Source = *mut c_void;
type SourceAction = unsafe extern "C" fn(Source);

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Api {
    size: u32,
    version: u32,
    create:
        Option<unsafe extern "C" fn(*const c_char, *const Net, *const Config, *mut Source) -> i32>,
    wait_open: Option<unsafe extern "C" fn(Source, *mut LibraryInfo) -> i32>,
    track: Option<unsafe extern "C" fn(Source, u32, *mut c_void) -> i32>,
    read: Option<unsafe extern "C" fn(Source, *mut c_void) -> i32>,
    seek: Option<unsafe extern "C" fn(Source, i64, u64, *mut i64) -> i32>,
    state: Option<unsafe extern "C" fn(Source, *mut State)>,
    interrupt_read: Option<unsafe extern "C" fn(Source, i32)>,
    cancel: Option<SourceAction>,
    retain: Option<SourceAction>,
    release: Option<SourceAction>,
    free_packet: Option<SourceAction>,
    reserved: [u64; 2],
}

impl Api {
    /// # Safety
    /// The table pointer must be null or point to its size field and its declared readable bytes.
    pub unsafe fn copy_checked(raw: *const c_void) -> Option<Self> {
        // SAFETY: the caller supplies a readable size field even for short tables.
        let size = unsafe { raw.cast::<u32>().as_ref() }.copied()?;
        if size < size_of::<Self>() as u32 {
            return None;
        }
        // SAFETY: the declared size includes the table and the caller supplies valid C pointers.
        let api = unsafe { *raw.cast::<Self>() };
        if api.version != VERSION {
            return None;
        }
        api.create?;
        api.wait_open?;
        api.track?;
        api.read?;
        api.seek?;
        api.state?;
        api.interrupt_read?;
        api.cancel?;
        api.retain?;
        api.release?;
        api.free_packet?;
        Some(api)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Info {
    pub track_count: u32,
    pub landed_us: i64,
    pub list_position_us: i64,
    pub duration_us: i64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub progressive: ProgressiveStats,
    pub status: i32,
    pub phase: u32,
    pub net_error: i64,
    pub queued_us: u64,
}

#[derive(Default)]
struct Lifecycle {
    closed: bool,
    terminal: Option<(i32, i64)>,
    counted_empty: bool,
}

impl Lifecycle {
    fn record_terminal(&mut self, status: i32, net_error: i64) {
        if status == END_EMPTY && !self.counted_empty {
            media_fault::count(&media_fault::HLS_NO_MEDIA);
            self.counted_empty = true;
        }
        self.terminal = Some((status, net_error));
    }
}

pub struct PacketSource {
    api: Api,
    source: Source,
    host: Arc<Host>,
    lifecycle: Mutex<Lifecycle>,
}

// SAFETY: the library takes its source's calls from any thread, a cancel also during another one; everything else in here
// is Rust's own and locked.
unsafe impl Send for PacketSource {}
// SAFETY: as above.
unsafe impl Sync for PacketSource {}

/// The library couldn't make sense of what the server gave it, or of itself. Another reader may.
pub(crate) fn is_content_failure(status: i32) -> bool {
    matches!(status, -2 | -3 | INTERNAL)
}

impl PacketSource {
    pub(crate) fn create(
        api: Api,
        url: &str,
        server: &str,
        headers: Vec<(String, String)>,
        start_us: i64,
        tolerance_us: u64,
    ) -> Result<Self, i32> {
        let uri = CString::new(url).map_err(|_| INVALID)?;
        if url.is_empty() || server.is_empty() {
            return Err(INVALID);
        }
        let client = Arc::new(AuthClient::new(headers));
        client.expect_refresher();
        let host = Arc::new(Host::new(
            client,
            server.to_owned(),
            url.to_owned(),
            Policy::WEB,
        ));
        let ctx = Arc::into_raw(host.clone());
        let net = Host::net(ctx);
        let config = Config {
            size: size_of::<Config>() as u32,
            list_wait_ms: 0,
            start_us,
            tolerance_us,
            queue_bytes: 0,
            reserved: [0; 2],
        };
        let mut source = ptr::null_mut();
        // SAFETY: descriptors live through create, which copies them. The host reference is transferred on success.
        let status =
            unsafe { api.create.expect("checked table")(uri.as_ptr(), &net, &config, &mut source) };
        if status != OK {
            // SAFETY: a failed create has no worker and never takes ownership of ctx.
            drop(unsafe { Arc::from_raw(ctx) });
            return Err(status);
        }
        Ok(Self {
            api,
            source,
            host,
            lifecycle: Mutex::default(),
        })
    }

    pub(crate) fn wait_open(&self, out: &mut Info) -> i32 {
        // Starting the HTTP workers here lets the caller install its refresh callback first.
        self.host.start();
        let mut info = LibraryInfo {
            size: size_of::<LibraryInfo>() as u32,
            ..LibraryInfo::default()
        };
        // SAFETY: we hold the reference returned by create throughout the call.
        let status = unsafe { self.api.wait_open.expect("checked table")(self.source, &mut info) };
        if status == OK {
            self.host.opened();
            *out = Info {
                track_count: info.track_count,
                landed_us: info.landed_us,
                list_position_us: info.list_position_us,
                duration_us: info.duration_us,
            };
        } else if status == END_EMPTY {
            lock(&self.lifecycle).record_terminal(END_EMPTY, 0);
        }
        status
    }

    pub(crate) fn pointer(&self) -> Source {
        self.source
    }

    pub(crate) fn client(&self) -> &AuthClient {
        &self.host.client
    }

    fn state(&self, lifecycle: &mut Lifecycle) -> State {
        let mut state = State {
            size: size_of::<State>() as u32,
            ..State::default()
        };
        // SAFETY: state is writable and we hold a source reference.
        unsafe { self.api.state.expect("checked table")(self.source, &mut state) };
        match state.status {
            CANCELLED => {
                if let Some((status, net_error)) = lifecycle.terminal {
                    state.status = status;
                    state.net_error = net_error;
                }
            }
            OK => {}
            status => lifecycle.record_terminal(status, state.net_error),
        }
        state
    }

    pub(crate) fn stats(&self) -> Stats {
        let state = self.state(&mut lock(&self.lifecycle));
        let completed = matches!(state.status, END | END_EMPTY);
        Stats {
            progressive: ProgressiveStats {
                buffered_bytes: state.queued_bytes,
                faulted: u64::from(state.status != OK && !completed),
                completed: u64::from(completed),
                no_media: u64::from(state.status == END_EMPTY),
                ..self.host.stats()
            },
            status: state.status,
            phase: state.phase,
            net_error: state.net_error,
            queued_us: state.queued_us,
        }
    }

    pub(crate) fn close(&self) {
        let mut lifecycle = lock(&self.lifecycle);
        if lifecycle.closed {
            return;
        }
        lifecycle.closed = true;
        self.state(&mut lifecycle);
        // SAFETY: cancel can run alongside another call and we retain the source until destroy.
        unsafe { self.api.cancel.expect("checked table")(self.source) };
        self.host.close();
    }
}

impl Drop for PacketSource {
    fn drop(&mut self) {
        self.close();
        // SAFETY: destroy runs after other calls return; this is the reference from create.
        unsafe { self.api.release.expect("checked table")(self.source) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::sync::Weak;
    use std::sync::atomic::{AtomicI32, Ordering};

    thread_local! {
        static HOST: RefCell<Weak<Host>> = const { RefCell::new(Weak::new()) };
    }

    struct Fake {
        ctx: *mut c_void,
        released: unsafe extern "C" fn(*mut c_void),
        status: AtomicI32,
    }

    unsafe extern "C" fn create(
        _: *const c_char,
        net: *const Net,
        config: *const Config,
        out: *mut Source,
    ) -> i32 {
        // SAFETY: the host supplies live descriptors and one ctx reference.
        let (net, config) = unsafe { (&*net, &*config) };
        let host_ptr = net.ctx.cast::<Host>();
        // SAFETY: borrow an extra reference solely to obtain a weak observer.
        let host = unsafe {
            Arc::increment_strong_count(host_ptr);
            Arc::from_raw(host_ptr)
        };
        HOST.with(|slot| *slot.borrow_mut() = Arc::downgrade(&host));
        if config.start_us < 0 {
            return INTERNAL;
        }
        let fake = Box::new(Fake {
            ctx: net.ctx,
            released: net.released,
            status: AtomicI32::new(OK),
        });
        // SAFETY: the host supplies a writable output.
        unsafe { out.write(Box::into_raw(fake).cast()) };
        OK
    }

    unsafe extern "C" fn wait_open(_: Source, _: *mut LibraryInfo) -> i32 {
        OK
    }
    unsafe extern "C" fn track(_: Source, _: u32, _: *mut c_void) -> i32 {
        OK
    }
    unsafe extern "C" fn read(_: Source, _: *mut c_void) -> i32 {
        END
    }
    unsafe extern "C" fn seek(_: Source, _: i64, _: u64, _: *mut i64) -> i32 {
        OK
    }
    unsafe extern "C" fn ignore_interrupt(_: Source, _: i32) {}
    unsafe extern "C" fn ignore(_: Source) {}

    unsafe extern "C" fn state(source: Source, state: *mut State) {
        // SAFETY: the host holds the fake reference and provides writable state.
        unsafe { (*state).status = (*source.cast::<Fake>()).status.load(Ordering::Acquire) };
    }

    unsafe extern "C" fn cancel(source: Source) {
        // SAFETY: the source's fake reference is still held.
        unsafe { &*source.cast::<Fake>() }
            .status
            .store(CANCELLED, Ordering::Release);
    }

    unsafe extern "C" fn release(source: Source) {
        // SAFETY: the host returns its unique source reference, and the fake owns the ctx reference.
        unsafe {
            let fake = Box::from_raw(source.cast::<Fake>());
            (fake.released)(fake.ctx);
        }
    }

    const API: Api = Api {
        size: size_of::<Api>() as u32,
        version: VERSION,
        create: Some(create),
        wait_open: Some(wait_open),
        track: Some(track),
        read: Some(read),
        seek: Some(seek),
        state: Some(state),
        interrupt_read: Some(ignore_interrupt),
        cancel: Some(cancel),
        retain: Some(ignore),
        release: Some(release),
        free_packet: Some(ignore),
        reserved: [0; 2],
    };

    #[test]
    fn ctx_is_released_on_success_and_on_failed_create() {
        let create = |start| PacketSource::create(API, "list", "server", vec![], start, 0);
        assert_eq!(create(-1).err(), Some(INTERNAL));
        HOST.with(|host| assert_eq!(host.borrow().strong_count(), 0));
        let source = create(0).unwrap();
        HOST.with(|host| assert_eq!(host.borrow().strong_count(), 2));
        drop(source);
        HOST.with(|host| assert_eq!(host.borrow().strong_count(), 0));
    }

    #[test]
    fn final_status_survives_external_cancellation() {
        let source = PacketSource::create(API, "list", "server", vec![], 0, 0).unwrap();
        // SAFETY: source keeps the fake reference alive.
        let fake = unsafe { &*source.pointer().cast::<Fake>() };
        fake.status.store(END, Ordering::Release);
        assert_eq!(source.stats().progressive.completed, 1);
        // SAFETY: the source holds a reference during cancel.
        unsafe { cancel(source.pointer()) };
        assert_eq!(source.stats().status, END);
        source.close();
        assert_eq!(source.stats().progressive.faulted, 0);
    }

    #[test]
    #[cfg(target_pointer_width = "64")]
    fn descriptors_match_the_x64_interface() {
        use std::mem::offset_of;
        assert_eq!(
            (
                size_of::<NetRequest>(),
                offset_of!(NetRequest, uri),
                offset_of!(NetRequest, sequence)
            ),
            (56, 8, 32)
        );
        assert_eq!(
            (
                size_of::<Net>(),
                offset_of!(Net, ctx),
                offset_of!(Net, released)
            ),
            (80, 8, 56)
        );
        assert_eq!(
            (
                size_of::<Config>(),
                offset_of!(Config, start_us),
                offset_of!(Config, queue_bytes)
            ),
            (48, 8, 24)
        );
        assert_eq!(
            (
                size_of::<LibraryInfo>(),
                offset_of!(LibraryInfo, landed_us),
                offset_of!(LibraryInfo, duration_us)
            ),
            (64, 16, 32)
        );
        assert_eq!(
            (
                size_of::<State>(),
                offset_of!(State, net_error),
                offset_of!(State, queued_us)
            ),
            (56, 16, 32)
        );
        assert_eq!(
            (
                size_of::<Api>(),
                offset_of!(Api, create),
                offset_of!(Api, free_packet)
            ),
            (112, 8, 88)
        );
        assert_eq!((size_of::<Info>(), offset_of!(Info, landed_us)), (32, 8));
        assert_eq!(
            (
                size_of::<Stats>(),
                offset_of!(Stats, status),
                offset_of!(Stats, net_error)
            ),
            (96, 72, 80)
        );
    }
}
