use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use crate::http_request::{self, Failure, Request, Response};

pub struct HttpExchange {
    cancel: AtomicBool,
    answer: OnceLock<Result<Answer, Failure>>,
}

struct Answer {
    response: Response,
    /// The response's headers as C# reads them.
    headers: Vec<u8>,
}

#[repr(C)]
pub struct HttpResponseView {
    status: u16,
    version: u16,
    failure: u32,
    truncated: u32,
    headers: *const u8,
    headers_len: usize,
    body: *const u8,
    body_len: usize,
}

type Done = extern "C" fn(*mut c_void);

/// # Safety
/// Input ranges must be readable during this call, and out writable. The callback and context
/// must remain valid until called, including when the caller frees the exchange early.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_http_start(
    json: *const u8,
    json_len: usize,
    body: *const u8,
    body_len: usize,
    done: Option<Done>,
    context: *mut c_void,
    out: *mut *const HttpExchange,
) -> i32 {
    fn bytes(ptr: *const u8, len: usize) -> Option<Vec<u8>> {
        if len == 0 {
            return Some(Vec::new());
        }
        if ptr.is_null() || len > isize::MAX as usize {
            return None;
        }
        // SAFETY: the ABI caller guarantees the input lies in readable storage.
        Some(unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec())
    }
    catch_unwind(AssertUnwindSafe(|| {
        let (Some(done), Some(json), Some(body)) =
            (done, bytes(json, json_len), bytes(body, body_len))
        else {
            return -1;
        };
        if out.is_null() {
            return -1;
        }
        let context = context as usize;
        let exchange = Arc::new(HttpExchange {
            cancel: AtomicBool::new(false),
            answer: OnceLock::new(),
        });
        let worker = Arc::clone(&exchange);
        if std::thread::Builder::new()
            .name("bale-http-request".into())
            .spawn(move || {
                let answer = catch_unwind(AssertUnwindSafe(|| {
                    let request: Request =
                        serde_json::from_slice(&json).map_err(|_| Failure::Other)?;
                    let response = http_request::execute(request, &body, &worker.cancel)?;
                    let headers =
                        serde_json::to_vec(&response.headers).map_err(|_| Failure::Other)?;
                    Ok(Answer { response, headers })
                }))
                .unwrap_or(Err(Failure::Other));
                let _ = worker.answer.set(answer);
                done(context as *mut c_void);
            })
            .is_err()
        {
            return -1;
        }
        // SAFETY: out is writable by the ABI contract. The caller now owns one reference.
        unsafe { out.write(Arc::into_raw(exchange)) };
        0
    }))
    .unwrap_or(-1)
}

/// # Safety
/// A non-null exchange must remain live throughout the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_http_cancel(exchange: *const HttpExchange) {
    // SAFETY: a non-null exchange is live by the ABI contract.
    if let Some(exchange) = unsafe { exchange.as_ref() } {
        exchange.cancel.store(true, Ordering::Release);
    }
}

/// # Safety
/// The exchange must be live, and out must be writable. The view is borrowed until free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_http_response(
    exchange: *const HttpExchange,
    out: *mut HttpResponseView,
) -> i32 {
    // SAFETY: a non-null exchange is live by the ABI contract.
    let Some(answer) = (unsafe { exchange.as_ref() }).and_then(|e| e.answer.get()) else {
        return -1;
    };
    if out.is_null() {
        return -1;
    }
    let view = match answer {
        Ok(Answer { response, headers }) => HttpResponseView {
            status: response.status,
            version: response.version,
            failure: 0,
            truncated: u32::from(response.truncated),
            headers: headers.as_ptr(),
            headers_len: headers.len(),
            body: response.body.as_ptr(),
            body_len: response.body.len(),
        },
        Err(failure) => HttpResponseView {
            status: 0,
            version: 0,
            failure: *failure as u32,
            truncated: 0,
            headers: std::ptr::null(),
            headers_len: 0,
            body: std::ptr::null(),
            body_len: 0,
        },
    };
    // SAFETY: out is writable by the ABI contract.
    unsafe { out.write(view) };
    0
}

/// # Safety
/// A non-null pointer must be an exchange returned by start, freed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bale_core_http_free(exchange: *const HttpExchange) {
    if !exchange.is_null() {
        // SAFETY: start transfers one reference to this caller.
        drop(unsafe { Arc::from_raw(exchange) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::{Reply, TestServer};
    use std::sync::mpsc;
    use std::time::Duration;

    extern "C" fn notify(context: *mut c_void) {
        // SAFETY: the test transfers one boxed sender to the one-shot callback.
        let sender = unsafe { Box::from_raw(context.cast::<mpsc::Sender<()>>()) };
        let _ = sender.send(());
    }

    #[test]
    fn completion_publishes_a_borrowed_response_view() {
        let server = TestServer::start(|_| Reply::Full {
            status: 302,
            headers: vec![("Location".into(), "/other".into())],
            body: Vec::from(b"answer"),
        });
        let json = serde_json::to_vec(&serde_json::json!({
            "method": "GET", "url": server.base, "headers": [],
            "timeout_ms": 2000, "max_body": 1024, "truncate": false,
        }))
        .unwrap();
        let (sender, receiver) = mpsc::channel::<()>();
        let context = Box::into_raw(Box::new(sender)).cast();
        let mut exchange = std::ptr::null();
        // SAFETY: JSON and output storage live for the call; the callback owns context.
        let status = unsafe {
            bale_core_http_start(
                json.as_ptr(),
                json.len(),
                std::ptr::null(),
                0,
                Some(notify),
                context,
                &mut exchange,
            )
        };
        assert_eq!(status, 0);
        receiver.recv_timeout(Duration::from_secs(3)).unwrap();
        let mut view = std::mem::MaybeUninit::uninit();
        // SAFETY: the callback completed and this test still holds the caller reference.
        let status = unsafe { bale_core_http_response(exchange, view.as_mut_ptr()) };
        assert_eq!(status, 0);
        // SAFETY: a successful response call initializes the view.
        let view = unsafe { view.assume_init() };
        assert_eq!(view.status, 302);
        assert_eq!(view.version, 11);
        assert_eq!(view.failure, 0);
        // SAFETY: the successful response published the body range owned by the live exchange.
        let body = unsafe { std::slice::from_raw_parts(view.body, view.body_len) };
        assert_eq!(body, b"answer");
        // SAFETY: this releases the sole caller reference from start.
        unsafe { bale_core_http_free(exchange) };
        assert_eq!(server.requests().len(), 1);
    }
}
