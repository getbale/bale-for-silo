//! A playlist's packets from HuitzilAV, for FFmpegInteropX. HuitzilAV asks for the playlist and its segments through Bale's
//! own network code (`packet_source_net`).

use std::ffi::{CString, c_void};
use std::ptr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub(crate) use huitzil_packet_source::types::{ARG, EMPTY, END, INTERNAL, OK};
use huitzil_packet_source::types::{Api, CANCELLED, Config, Info, State};
use huitzil_packet_source::types::{DATA, UNSUPPORTED};

use crate::auth_client::AuthClient;
use crate::media_fault;
use crate::outage_budget::Policy;
use crate::packet_source_net::Host;
use crate::progressive_stream::ProgressiveStats;

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// HuitzilAV's functions, for as long as the program lives.
pub fn api() -> &'static Api {
    // SAFETY: a table that never changes.
    unsafe { &*huitzil_packet_source::api() }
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
        if status == EMPTY && !self.counted_empty {
            media_fault::count(&media_fault::HLS_NO_MEDIA);
            self.counted_empty = true;
        }
        self.terminal = Some((status, net_error));
    }
}

pub struct PacketSource {
    api: &'static Api,
    source: *mut c_void,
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
    matches!(status, UNSUPPORTED | DATA | INTERNAL)
}

impl PacketSource {
    pub(crate) fn create(
        api: &'static Api,
        url: &str,
        server: &str,
        headers: Vec<(String, String)>,
        start_us: i64,
        tolerance_us: u64,
    ) -> Result<Self, i32> {
        let uri = CString::new(url).map_err(|_| ARG)?;
        if url.is_empty() || server.is_empty() {
            return Err(ARG);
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
            start_us,
            tolerance_us,
            ..Config::new()
        };
        let mut source = ptr::null_mut();
        // SAFETY: descriptors live through create, which copies them. The host reference is transferred on success.
        let status = unsafe { (api.create)(uri.as_ptr(), &net, &config, &mut source) };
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
        *out = Info::new();
        // SAFETY: we hold the reference returned by create throughout the call.
        let status = unsafe { (self.api.wait_open)(self.source, out) };
        if status == OK {
            self.host.opened();
        } else if status == EMPTY {
            lock(&self.lifecycle).record_terminal(EMPTY, 0);
        }
        status
    }

    pub(crate) fn pointer(&self) -> *mut c_void {
        self.source
    }

    pub(crate) fn client(&self) -> &AuthClient {
        &self.host.client
    }

    fn state(&self, lifecycle: &mut Lifecycle) -> State {
        let mut state = State::new();
        // SAFETY: state is writable and we hold a source reference.
        unsafe { (self.api.state)(self.source, &mut state) };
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
        let completed = matches!(state.status, END | EMPTY);
        Stats {
            progressive: ProgressiveStats {
                buffered_bytes: state.queued_bytes,
                faulted: u64::from(state.status != OK && !completed),
                completed: u64::from(completed),
                no_media: u64::from(state.status == EMPTY),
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
        unsafe { (self.api.cancel)(self.source) };
        self.host.close();
    }
}

impl Drop for PacketSource {
    fn drop(&mut self) {
        self.close();
        // SAFETY: destroy runs after other calls return; this is the reference from create.
        unsafe { (self.api.release)(self.source) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::c_char;
    use std::sync::Weak;
    use std::sync::atomic::{AtomicI32, Ordering};

    use huitzil_packet_source::types::{Net, Packet, Track, Window};

    thread_local! {
        static HOST: RefCell<Weak<Host>> = const { RefCell::new(Weak::new()) };
    }

    struct Fake {
        ctx: *mut c_void,
        released: Option<unsafe extern "C" fn(*mut c_void)>,
        status: AtomicI32,
    }

    unsafe extern "C" fn create(
        _: *const c_char,
        net: *const Net,
        config: *const Config,
        out: *mut *mut c_void,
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

    unsafe extern "C" fn wait_open(_: *mut c_void, _: *mut Info) -> i32 {
        OK
    }
    unsafe extern "C" fn window(_: *mut c_void, _: *mut Window) -> i32 {
        UNSUPPORTED
    }
    unsafe extern "C" fn track(_: *mut c_void, _: u32, _: *mut Track) -> i32 {
        OK
    }
    unsafe extern "C" fn read(_: *mut c_void, _: *mut Packet) -> i32 {
        END
    }
    unsafe extern "C" fn seek(_: *mut c_void, _: i64, _: u64, _: *mut i64) -> i32 {
        OK
    }
    unsafe extern "C" fn ignore_interrupt(_: *mut c_void, _: i32) {}
    unsafe extern "C" fn ignore(_: *mut c_void) {}

    unsafe extern "C" fn state(source: *mut c_void, state: *mut State) {
        // SAFETY: the host holds the fake reference and provides writable state.
        unsafe { (*state).status = (*source.cast::<Fake>()).status.load(Ordering::Acquire) };
    }

    unsafe extern "C" fn cancel(source: *mut c_void) {
        // SAFETY: the source's fake reference is still held.
        unsafe { &*source.cast::<Fake>() }
            .status
            .store(CANCELLED, Ordering::Release);
    }

    unsafe extern "C" fn release(source: *mut c_void) {
        // SAFETY: the host returns its unique source reference, and the fake owns the ctx reference.
        unsafe {
            let fake = Box::from_raw(source.cast::<Fake>());
            fake.released.unwrap()(fake.ctx);
        }
    }

    static API: Api = Api {
        struct_size: size_of::<Api>() as u32,
        version: 2,
        create,
        wait_open,
        track,
        read,
        seek,
        state,
        interrupt_read: ignore_interrupt,
        cancel,
        retain: ignore,
        release,
        free_packet: ignore,
        reserved: [0; 2],
        window,
    };

    #[test]
    fn ctx_is_released_on_success_and_on_failed_create() {
        let create = |start| PacketSource::create(&API, "list", "server", vec![], start, 0);
        assert_eq!(create(-1).err(), Some(INTERNAL));
        HOST.with(|host| assert_eq!(host.borrow().strong_count(), 0));
        let source = create(0).unwrap();
        HOST.with(|host| assert_eq!(host.borrow().strong_count(), 2));
        drop(source);
        HOST.with(|host| assert_eq!(host.borrow().strong_count(), 0));
    }

    #[test]
    fn final_status_survives_external_cancellation() {
        let source = PacketSource::create(&API, "list", "server", vec![], 0, 0).unwrap();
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
}
