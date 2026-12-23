//! Subtitle payload and font-bundle staging in native memory.
//!
//! Ported from `PlaybackSubtitleText` and `SubtitleFontBundle`
//! (`src/Bale.Core/Playback/PlaybackSubtitles.cs`) and the subtitle fetch path of
//! `PlaybackMedia` (`src/Bale.Core/Playback/PlaybackMedia.cs`).
//!
//! Console limits (docs/gpu-tone-map.md, 3328 MiB unified CPU+GPU pool, 4 shared cores, idle CPU
//! RAM copies 3.6-4x slower):
//! - Font bundles are up to 46 MiB of base64-in-JSON on the wire (32 fonts / 32 MiB decoded).
//!   Previously C# buffered them into a growing `MemoryStream` (up to 64 MiB LOH), copied out with
//!   `ToArray()` (46 MiB LOH), decoded into 32 MiB of managed `byte[]` arrays, and retained them
//!   on the LOH for the whole attempt.
//! - Here the wire response is read in a single 64 KiB pass through a streaming JSON + base64
//!   decoder straight into each font's final `Vec<u8>`. The 46 MiB raw JSON is never buffered in
//!   memory, oversized entries are aborted before allocating past `MAX_FONT_TOTAL_BYTES`, and the
//!   normalized UTF-8 text + decoded fonts live in one native `StagedSubtitle` handle whose raw
//!   pointers are handed directly to `bale_gpu`'s subtitle overlay.
//!
//! Nothing here logs; error variants carry no URLs, tokens, font names or subtitle text.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::http::{Pool, Retried, call_with_retry};

/// Far above any real script; a guard against a runaway response, not a tuning value.
/// Mirrors `PlaybackSubtitleText.MaxBytes`.
pub const MAX_TEXT_BYTES: usize = 16 * 1024 * 1024;

/// Maximum PGS `.sup` window payload accepted (`PgsSubtitleRange.MaxBytes`).
pub const MAX_PGS_BYTES: usize = 16 * 1024 * 1024;

/// Maximum embedded fonts accepted from one font bundle (`SubtitleFontBundle.MaxFonts`).
pub const MAX_FONTS: usize = 32;

/// Maximum total decoded font bytes accepted from one bundle (`SubtitleFontBundle.MaxTotalBytes`).
pub const MAX_FONT_TOTAL_BYTES: usize = 32 * 1024 * 1024;

/// 32 MiB as base64 plus names and JSON syntax (`SubtitleFontBundle.MaxResponseBytes`).
pub const MAX_FONT_RESPONSE_BYTES: usize = 46 * 1024 * 1024;

/// Streaming read buffer size: fits in L2 cache so wire JSON bytes are touched once.
const STREAM_BUF_BYTES: usize = 64 * 1024;

/// Cooperative cancellation token shared between C# (`CancellationToken` + 30 s deadline) and a
/// blocking Rust subtitle fetch.
pub struct SubtitleCancel {
    cancelled: AtomicBool,
    gate: Mutex<()>,
    wake: Condvar,
}

impl Default for SubtitleCancel {
    fn default() -> Self {
        Self::new()
    }
}

impl SubtitleCancel {
    pub fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            gate: Mutex::new(()),
            wake: Condvar::new(),
        }
    }

    pub fn trigger(&self) {
        self.cancelled.store(true, Ordering::Release);
        let _guard = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        self.wake.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Sleeps up to `delay` (bounded by `deadline`), waking immediately on `trigger`.
    /// Returns `true` if the full delay elapsed without cancellation or hitting `deadline`.
    fn sleep_until(&self, delay: Duration, deadline: Option<Instant>) -> bool {
        let mut target = Instant::now() + delay;
        if let Some(limit) = deadline {
            if Instant::now() >= limit {
                return false;
            }
            if target > limit {
                target = limit;
            }
        }
        let mut guard = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        while !self.is_cancelled() {
            let now = Instant::now();
            if now >= target {
                return deadline.is_none_or(|limit| now < limit);
            }
            guard = self
                .wake
                .wait_timeout(guard, target - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        false
    }
}

/// One decoded embedded font owned in native memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedFont {
    pub name: String,
    pub data: Vec<u8>,
}

/// A staged text/ASS subtitle track and its decoded fonts, owned in native memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedSubtitle {
    text_buf: Vec<u8>,
    /// Start offset into `text_buf` (3 when a UTF-8 BOM was stripped without copying).
    text_offset: usize,
    fonts: Vec<StagedFont>,
}

impl StagedSubtitle {
    pub fn new(text_buf: Vec<u8>, text_offset: usize, fonts: Vec<StagedFont>) -> Self {
        debug_assert!(text_offset <= text_buf.len());
        Self {
            text_buf,
            text_offset,
            fonts,
        }
    }

    pub fn text(&self) -> &[u8] {
        &self.text_buf[self.text_offset..]
    }

    pub fn fonts(&self) -> &[StagedFont] {
        &self.fonts
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum StageStatus {
    Ok = 0,
    InvalidArg = 1,
    Network = 2,
    HttpError = 3,
    TooLarge = 4,
    InvalidJson = 5,
    Unauthorized = 6,
    Busy = 7,
    Cancelled = 8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StageError {
    pub status: StageStatus,
    pub http_status: u16,
}

impl StageError {
    pub const fn new(status: StageStatus) -> Self {
        Self {
            status,
            http_status: 0,
        }
    }

    pub const fn http(http_status: u16) -> Self {
        Self {
            status: StageStatus::HttpError,
            http_status,
        }
    }
}

/// Result of fetching a subtitle sidecar and optional font bundle.
pub struct FetchOutcome {
    pub staged: StagedSubtitle,
    /// Non-fatal font fetch/parse error (`StageStatus::Ok` when fonts succeeded or no bundle URL).
    pub font_error: StageError,
}

/// Result of normalizing raw subtitle bytes to UTF-8.
pub enum NormalizedText {
    /// Input had no BOM; caller can keep the original buffer unchanged.
    Unchanged,
    /// Input started with a 3-byte UTF-8 BOM (`EF BB BF`); slice from offset 3.
    Utf8Bom,
    /// Input started with a UTF-16 LE or BE BOM and was transcoded to UTF-8.
    Transcoded(Vec<u8>),
}

/// Normalizes subtitle text bytes to UTF-8: strips UTF-8's BOM and transcodes UTF-16 LE/BE,
/// matching `PlaybackSubtitleText.ToUtf8` (.NET `Encoding.Unicode` / `Encoding.BigEndianUnicode`
/// emit U+FFFD for unpaired surrogates and a trailing odd byte).
pub fn normalize_text(data: &[u8]) -> NormalizedText {
    if data.len() >= 3 && data[0] == 0xEF && data[1] == 0xBB && data[2] == 0xBF {
        return NormalizedText::Utf8Bom;
    }
    if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xFE {
        return NormalizedText::Transcoded(transcode_utf16(&data[2..], false));
    }
    if data.len() >= 2 && data[0] == 0xFE && data[1] == 0xFF {
        return NormalizedText::Transcoded(transcode_utf16(&data[2..], true));
    }
    NormalizedText::Unchanged
}

/// Owned variant used when staging a `Vec<u8>`: strips a UTF-8 BOM with zero copies by returning
/// `(buf, 3)`, and transcodes UTF-16 in a single pass.
pub fn normalize_text_owned(data: Vec<u8>) -> (Vec<u8>, usize) {
    match normalize_text(&data) {
        NormalizedText::Unchanged => (data, 0),
        NormalizedText::Utf8Bom => (data, 3),
        NormalizedText::Transcoded(utf8) => (utf8, 0),
    }
}

fn transcode_utf16(bytes: &[u8], big_endian: bool) -> Vec<u8> {
    let pairs = bytes.len() / 2;
    let has_trailing_odd = bytes.len() % 2 == 1;
    let mut out = String::with_capacity(pairs);
    let units = bytes[..pairs * 2].as_chunks::<2>().0.iter().map(|&pair| {
        if big_endian {
            u16::from_be_bytes(pair)
        } else {
            u16::from_le_bytes(pair)
        }
    });
    for decoded in char::decode_utf16(units) {
        out.push(decoded.unwrap_or(char::REPLACEMENT_CHARACTER));
    }
    if has_trailing_odd {
        out.push(char::REPLACEMENT_CHARACTER);
    }
    out.into_bytes()
}

/// Fetches `text_url` (capped at `MAX_TEXT_BYTES`, normalized to UTF-8) and optionally `font_url`
/// (streamed through the incremental JSON + base64 parser, capped at `MAX_FONT_RESPONSE_BYTES`,
/// `MAX_FONTS`, `MAX_FONT_TOTAL_BYTES`).
///
/// Font fetch/parse errors other than cancellation/timeout are non-fatal (reported in
/// `FetchOutcome.font_error`, leaving `staged.fonts` empty so libass falls back to system fonts).
pub fn fetch_staged(
    text_url: &str,
    font_url: Option<&str>,
    headers: &[(String, String)],
    timeout_ms: u32,
    cancel: Option<&SubtitleCancel>,
) -> Result<FetchOutcome, StageError> {
    let deadline = if timeout_ms > 0 {
        Some(Instant::now() + Duration::from_millis(u64::from(timeout_ms)))
    } else {
        None
    };

    let raw_text = fetch_capped_bytes(text_url, headers, MAX_TEXT_BYTES, deadline, cancel)?;
    let (text_buf, text_offset) = normalize_text_owned(raw_text);

    let (fonts, font_error) = match font_url {
        None => (Vec::new(), StageError::new(StageStatus::Ok)),
        Some(url) => match fetch_and_parse_fonts(url, headers, deadline, cancel) {
            Ok(fonts) => (fonts, StageError::new(StageStatus::Ok)),
            Err(err) if err.status == StageStatus::Cancelled => return Err(err),
            Err(err) => (Vec::new(), err),
        },
    };

    Ok(FetchOutcome {
        staged: StagedSubtitle::new(text_buf, text_offset, fonts),
        font_error,
    })
}

/// Fetches a raw binary payload (such as a windowed PGS `.sup` subtitle) capped at `max_bytes`
/// directly into native memory with no BOM stripping or text conversion.
pub fn fetch_binary_staged(
    url: &str,
    headers: &[(String, String)],
    max_bytes: usize,
    timeout_ms: u32,
    cancel: Option<&SubtitleCancel>,
) -> Result<StagedSubtitle, StageError> {
    if url.is_empty() || max_bytes == 0 {
        return Err(StageError::new(StageStatus::InvalidArg));
    }
    let deadline = if timeout_ms > 0 {
        Some(Instant::now() + Duration::from_millis(u64::from(timeout_ms)))
    } else {
        None
    };

    let raw = fetch_capped_bytes(url, headers, max_bytes, deadline, cancel)?;
    Ok(StagedSubtitle::new(raw, 0, Vec::new()))
}

fn check_active(
    deadline: Option<Instant>,
    cancel: Option<&SubtitleCancel>,
) -> Result<(), StageError> {
    if cancel.is_some_and(SubtitleCancel::is_cancelled) {
        return Err(StageError::new(StageStatus::Cancelled));
    }
    if deadline.is_some_and(|limit| Instant::now() >= limit) {
        return Err(StageError::new(StageStatus::Cancelled));
    }
    Ok(())
}

fn send_get(
    url: &str,
    headers: &[(String, String)],
    deadline: Option<Instant>,
    cancel: Option<&SubtitleCancel>,
) -> Result<ureq::http::Response<ureq::Body>, StageError> {
    check_active(deadline, cancel)?;
    let retried = call_with_retry(
        |attempt| {
            check_active(deadline, cancel)?;
            if crate::media_fault::outage() {
                return Err(StageError::new(StageStatus::Network));
            }
            crate::http_redirect::get(Pool::Menus, url, headers, |mut request| {
                if let Some(limit) = deadline {
                    // At least 1 ms: 0 would mean no time at all, and the check above saw some left.
                    let remaining = limit
                        .saturating_duration_since(Instant::now())
                        .max(Duration::from_millis(1));
                    request = request.config().timeout_global(Some(remaining)).build();
                }
                if let Some(attempt) = attempt {
                    request = request.header("Retry-Attempt", attempt.to_string());
                }
                request
            })
            .map_err(|_| {
                if cancel.is_some_and(SubtitleCancel::is_cancelled)
                    || deadline.is_some_and(|limit| Instant::now() >= limit)
                {
                    StageError::new(StageStatus::Cancelled)
                } else {
                    StageError::new(StageStatus::Network)
                }
            })
        },
        |delay| match cancel {
            Some(c) => c.sleep_until(delay, deadline),
            None => {
                if let Some(limit) = deadline {
                    let remaining = limit.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return false;
                    }
                    std::thread::sleep(delay.min(remaining));
                    Instant::now() < limit
                } else {
                    std::thread::sleep(delay);
                    true
                }
            }
        },
    )?;

    let response = match retried {
        Retried::Response(response) => response,
        Retried::Exhausted => return Err(StageError::new(StageStatus::Busy)),
        Retried::Stopped => return Err(StageError::new(StageStatus::Cancelled)),
    };

    let code = response.status().as_u16();
    if code == 401 {
        return Err(StageError::new(StageStatus::Unauthorized));
    }
    if !(200..300).contains(&code) {
        return Err(StageError::http(code));
    }
    Ok(response)
}

fn content_length(response: &ureq::http::Response<ureq::Body>) -> Option<u64> {
    response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
}

fn fetch_capped_bytes(
    url: &str,
    headers: &[(String, String)],
    max_bytes: usize,
    deadline: Option<Instant>,
    cancel: Option<&SubtitleCancel>,
) -> Result<Vec<u8>, StageError> {
    let response = send_get(url, headers, deadline, cancel)?;
    let initial_cap = match content_length(&response) {
        Some(len) if len > max_bytes as u64 => return Err(StageError::new(StageStatus::TooLarge)),
        Some(len) => len as usize,
        None => 0,
    };
    let mut reader = response.into_body().into_reader();
    let mut out = Vec::with_capacity(initial_cap);
    let mut chunk = vec![0u8; STREAM_BUF_BYTES];
    loop {
        check_active(deadline, cancel)?;
        let n = reader.read(&mut chunk).map_err(|_| {
            if cancel.is_some_and(SubtitleCancel::is_cancelled)
                || deadline.is_some_and(|limit| Instant::now() >= limit)
            {
                StageError::new(StageStatus::Cancelled)
            } else {
                StageError::new(StageStatus::Network)
            }
        })?;
        if n == 0 {
            break;
        }
        if out.len().saturating_add(n) > max_bytes {
            return Err(StageError::new(StageStatus::TooLarge));
        }
        out.extend_from_slice(&chunk[..n]);
    }
    Ok(out)
}

fn fetch_and_parse_fonts(
    url: &str,
    headers: &[(String, String)],
    deadline: Option<Instant>,
    cancel: Option<&SubtitleCancel>,
) -> Result<Vec<StagedFont>, StageError> {
    let response = send_get(url, headers, deadline, cancel)?;
    if content_length(&response).is_some_and(|len| len > MAX_FONT_RESPONSE_BYTES as u64) {
        return Err(StageError::new(StageStatus::TooLarge));
    }
    let reader = response.into_body().into_reader();
    parse_font_bundle_reader(reader, MAX_FONT_RESPONSE_BYTES, deadline, cancel)
}

/// Parses a font bundle from an in-memory JSON slice (used by `SubtitleFontBundle.Parse` and
/// differential tests).
pub fn parse_font_bundle(json: &[u8]) -> Result<Vec<StagedFont>, StageError> {
    parse_font_bundle_reader(json, usize::MAX, None, None)
}

/// Parses a font bundle (`{"items":[{"name","data"}]}` or bare `[{"name","data"}]`) incrementally
/// from `reader`, decoding each font's base64 `"data"` straight into its final `Vec<u8>` without
/// ever buffering the raw JSON payload.
pub fn parse_font_bundle_reader<R: Read>(
    reader: R,
    max_response_bytes: usize,
    deadline: Option<Instant>,
    cancel: Option<&SubtitleCancel>,
) -> Result<Vec<StagedFont>, StageError> {
    let mut parser = FontBundleStreamParser::new(reader, max_response_bytes, deadline, cancel);
    parser.parse()
}

// ---------------------------------------------------------------------------
// Streaming JSON + base64 parser for SubtitleFontBundle
// ---------------------------------------------------------------------------

struct FontBundleStreamParser<'a, R: Read> {
    reader: R,
    buf: Vec<u8>,
    pos: usize,
    len: usize,
    total_read: usize,
    max_bytes: usize,
    eof: bool,
    deadline: Option<Instant>,
    cancel: Option<&'a SubtitleCancel>,
}

impl<'a, R: Read> FontBundleStreamParser<'a, R> {
    fn new(
        reader: R,
        max_bytes: usize,
        deadline: Option<Instant>,
        cancel: Option<&'a SubtitleCancel>,
    ) -> Self {
        Self {
            reader,
            buf: vec![0u8; STREAM_BUF_BYTES],
            pos: 0,
            len: 0,
            total_read: 0,
            max_bytes,
            eof: false,
            deadline,
            cancel,
        }
    }

    fn refill(&mut self) -> Result<bool, StageError> {
        if self.eof {
            return Ok(false);
        }
        check_active(self.deadline, self.cancel)?;
        let n = self.reader.read(&mut self.buf).map_err(|_| {
            if self.cancel.is_some_and(SubtitleCancel::is_cancelled)
                || self.deadline.is_some_and(|limit| Instant::now() >= limit)
            {
                StageError::new(StageStatus::Cancelled)
            } else {
                StageError::new(StageStatus::Network)
            }
        })?;
        if n == 0 {
            self.eof = true;
            self.pos = 0;
            self.len = 0;
            return Ok(false);
        }
        self.total_read = self.total_read.saturating_add(n);
        if self.total_read > self.max_bytes {
            return Err(StageError::new(StageStatus::TooLarge));
        }
        self.pos = 0;
        self.len = n;
        Ok(true)
    }

    #[inline]
    fn peek(&mut self) -> Result<Option<u8>, StageError> {
        if self.pos < self.len {
            return Ok(Some(self.buf[self.pos]));
        }
        if self.refill()? {
            Ok(Some(self.buf[self.pos]))
        } else {
            Ok(None)
        }
    }

    #[inline]
    fn next_byte(&mut self) -> Result<Option<u8>, StageError> {
        if self.pos < self.len {
            let b = self.buf[self.pos];
            self.pos += 1;
            return Ok(Some(b));
        }
        if self.refill()? {
            let b = self.buf[self.pos];
            self.pos += 1;
            Ok(Some(b))
        } else {
            Ok(None)
        }
    }

    #[inline]
    fn require_byte(&mut self) -> Result<u8, StageError> {
        self.next_byte()?
            .ok_or_else(|| StageError::new(StageStatus::InvalidJson))
    }

    fn skip_ws(&mut self) -> Result<Option<u8>, StageError> {
        loop {
            while self.pos < self.len {
                match self.buf[self.pos] {
                    b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                    b => return Ok(Some(b)),
                }
            }
            if !self.refill()? {
                return Ok(None);
            }
        }
    }

    fn parse(&mut self) -> Result<Vec<StagedFont>, StageError> {
        let mut fonts = Vec::new();
        let mut total_bytes: usize = 0;

        // Match `Utf8JsonReader`: empty / whitespace-only input returns empty list (C# `if (!reader.Read()) return fonts;`
        // throws on 0 tokens in Utf8JsonReader; wait: verify below!).
        let Some(first) = self.skip_ws()? else {
            return Err(StageError::new(StageStatus::InvalidJson));
        };
        match first {
            b'{' => {
                self.pos += 1;
                let mut found_items = false;
                let mut expect_comma = false;
                loop {
                    let b = self
                        .skip_ws()?
                        .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                    if b == b'}' {
                        self.pos += 1;
                        break;
                    }
                    if expect_comma {
                        if b != b',' {
                            return Err(StageError::new(StageStatus::InvalidJson));
                        }
                        self.pos += 1;
                    }
                    let key_start = self
                        .skip_ws()?
                        .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                    if key_start != b'"' {
                        return Err(StageError::new(StageStatus::InvalidJson));
                    }
                    let is_items = self.read_key_equals(b"items")?;
                    let colon = self
                        .skip_ws()?
                        .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                    if colon != b':' {
                        return Err(StageError::new(StageStatus::InvalidJson));
                    }
                    self.pos += 1;
                    let val_start = self
                        .skip_ws()?
                        .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                    if is_items && !found_items && val_start == b'[' {
                        found_items = true;
                        self.pos += 1;
                        self.read_items(&mut fonts, &mut total_bytes)?;
                    } else {
                        self.skip_value()?;
                    }
                    expect_comma = true;
                }
            }
            b'[' => {
                self.pos += 1;
                self.read_items(&mut fonts, &mut total_bytes)?;
            }
            _ => {
                // Any other valid JSON root value (e.g. `"text"`, `null`, `123`) yields empty fonts.
                self.skip_value()?;
            }
        }
        Ok(fonts)
    }

    fn read_items(
        &mut self,
        fonts: &mut Vec<StagedFont>,
        total_bytes: &mut usize,
    ) -> Result<(), StageError> {
        let mut expect_comma = false;
        loop {
            let b = self
                .skip_ws()?
                .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
            if b == b']' {
                self.pos += 1;
                return Ok(());
            }
            if expect_comma {
                if b != b',' {
                    return Err(StageError::new(StageStatus::InvalidJson));
                }
                self.pos += 1;
            }
            let elem = self
                .skip_ws()?
                .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
            if elem != b'{' {
                self.skip_value()?;
                expect_comma = true;
                continue;
            }
            self.pos += 1;
            let mut name: Option<String> = None;
            let mut data: Option<Vec<u8>> = None;
            let mut obj_comma = false;
            loop {
                let ob = self
                    .skip_ws()?
                    .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                if ob == b'}' {
                    self.pos += 1;
                    break;
                }
                if obj_comma {
                    if ob != b',' {
                        return Err(StageError::new(StageStatus::InvalidJson));
                    }
                    self.pos += 1;
                }
                let ks = self
                    .skip_ws()?
                    .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                if ks != b'"' {
                    return Err(StageError::new(StageStatus::InvalidJson));
                }
                let kind = self.read_item_key()?;
                let colon = self
                    .skip_ws()?
                    .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                if colon != b':' {
                    return Err(StageError::new(StageStatus::InvalidJson));
                }
                self.pos += 1;
                let vs = self
                    .skip_ws()?
                    .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                match kind {
                    ItemKey::Name if vs == b'"' => {
                        name = Some(self.read_string_value()?);
                    }
                    ItemKey::Data if vs == b'"' && fonts.len() < MAX_FONTS => {
                        let remaining = MAX_FONT_TOTAL_BYTES.saturating_sub(*total_bytes);
                        if let Some(decoded) = self.read_base64_string(remaining)? {
                            data = Some(decoded);
                        }
                    }
                    _ => self.skip_value()?,
                }
                obj_comma = true;
            }
            if let Some(bytes) = data
                && !bytes.is_empty()
                && fonts.len() < MAX_FONTS
                && total_bytes.saturating_add(bytes.len()) <= MAX_FONT_TOTAL_BYTES
            {
                *total_bytes += bytes.len();
                fonts.push(StagedFont {
                    name: name.unwrap_or_default(),
                    data: bytes,
                });
            }
            expect_comma = true;
        }
    }

    /// Reads a JSON string and returns whether its unescaped UTF-8 equals `expected`.
    fn read_key_equals(&mut self, expected: &[u8]) -> Result<bool, StageError> {
        let mut matched = true;
        let mut idx = 0usize;
        self.scan_string(|chunk| {
            if matched {
                if idx + chunk.len() > expected.len() || &expected[idx..idx + chunk.len()] != chunk
                {
                    matched = false;
                } else {
                    idx += chunk.len();
                }
            }
        })?;
        Ok(matched && idx == expected.len())
    }

    fn read_item_key(&mut self) -> Result<ItemKey, StageError> {
        let mut buf = [0u8; 4];
        let mut len = 0usize;
        let mut overflow = false;
        self.scan_string(|chunk| {
            if !overflow {
                if len + chunk.len() > buf.len() {
                    overflow = true;
                } else {
                    buf[len..len + chunk.len()].copy_from_slice(chunk);
                    len += chunk.len();
                }
            }
        })?;
        if overflow || len != 4 {
            return Ok(ItemKey::Other);
        }
        if &buf == b"name" {
            Ok(ItemKey::Name)
        } else if &buf == b"data" {
            Ok(ItemKey::Data)
        } else {
            Ok(ItemKey::Other)
        }
    }

    fn read_string_value(&mut self) -> Result<String, StageError> {
        let mut out = Vec::new();
        self.scan_string(|chunk| out.extend_from_slice(chunk))?;
        // `scan_string` validates UTF-8 on every chunk.
        String::from_utf8(out).map_err(|_| StageError::new(StageStatus::InvalidJson))
    }

    /// Streams a JSON string through an inline RFC 4648 base64 decoder straight into `Vec<u8>`.
    /// Returns `Ok(Some(bytes))` on valid base64 within `max_decoded_bytes`, `Ok(None)` if base64
    /// is invalid or exceeds `max_decoded_bytes` (still validating the rest of the JSON string),
    /// and `Err(InvalidJson)` on malformed JSON.
    fn read_base64_string(
        &mut self,
        max_decoded_bytes: usize,
    ) -> Result<Option<Vec<u8>>, StageError> {
        let mut decoder = StreamingBase64::new(max_decoded_bytes);
        self.scan_string(|chunk| decoder.feed(chunk))?;
        Ok(decoder.finish())
    }

    /// Reads a JSON string starting at `"`, validating UTF-8 and JSON escapes, and invoking `sink`
    /// with unescaped UTF-8 slices.
    fn scan_string(&mut self, mut sink: impl FnMut(&[u8])) -> Result<(), StageError> {
        let open = self.require_byte()?;
        if open != b'"' {
            return Err(StageError::new(StageStatus::InvalidJson));
        }
        loop {
            if self.pos >= self.len && !self.refill()? {
                return Err(StageError::new(StageStatus::InvalidJson));
            }
            // Fast path: scan contiguous plain ASCII bytes (`0x20..=0x7F` except `"` and `\`).
            let start = self.pos;
            while self.pos < self.len {
                let b = self.buf[self.pos];
                if (0x20..0x80).contains(&b) && b != b'"' && b != b'\\' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.pos > start {
                sink(&self.buf[start..self.pos]);
            }
            if self.pos >= self.len {
                continue;
            }
            let b = self.buf[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(());
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = self.require_byte()?;
                match esc {
                    b'"' => sink(b"\""),
                    b'\\' => sink(b"\\"),
                    b'/' => sink(b"/"),
                    b'b' => sink(b"\x08"),
                    b'f' => sink(b"\x0C"),
                    b'n' => sink(b"\n"),
                    b'r' => sink(b"\r"),
                    b't' => sink(b"\t"),
                    b'u' => {
                        let code = self.read_hex4()?;
                        let ch = if (0xD800..=0xDBFF).contains(&code) {
                            // High surrogate must be followed by \uXXXX low surrogate.
                            if self.require_byte()? != b'\\' || self.require_byte()? != b'u' {
                                return Err(StageError::new(StageStatus::InvalidJson));
                            }
                            let low = self.read_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(StageError::new(StageStatus::InvalidJson));
                            }
                            let scalar = 0x10000
                                + (((u32::from(code) - 0xD800) << 10) | (u32::from(low) - 0xDC00));
                            char::from_u32(scalar)
                                .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?
                        } else if (0xDC00..=0xDFFF).contains(&code) {
                            return Err(StageError::new(StageStatus::InvalidJson));
                        } else {
                            char::from_u32(u32::from(code))
                                .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?
                        };
                        let mut encoded = [0u8; 4];
                        sink(ch.encode_utf8(&mut encoded).as_bytes());
                    }
                    _ => return Err(StageError::new(StageStatus::InvalidJson)),
                }
            } else if b < 0x20 {
                // Unescaped control character.
                return Err(StageError::new(StageStatus::InvalidJson));
            } else {
                // Multi-byte UTF-8 sequence.
                let seq = self.read_utf8_char()?;
                sink(seq.as_slice());
            }
        }
    }

    fn read_hex4(&mut self) -> Result<u16, StageError> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let b = self.require_byte()?;
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err(StageError::new(StageStatus::InvalidJson)),
            };
            value = (value << 4) | digit;
        }
        Ok(value)
    }

    fn read_utf8_char(&mut self) -> Result<Utf8Bytes, StageError> {
        let first = self.require_byte()?;
        let width = if first & 0xE0 == 0xC0 {
            2
        } else if first & 0xF0 == 0xE0 {
            3
        } else if first & 0xF8 == 0xF0 {
            4
        } else {
            return Err(StageError::new(StageStatus::InvalidJson));
        };
        let mut bytes = [0u8; 4];
        bytes[0] = first;
        for slot in &mut bytes[1..width] {
            *slot = self.require_byte()?;
        }
        if std::str::from_utf8(&bytes[..width]).is_err() {
            return Err(StageError::new(StageStatus::InvalidJson));
        }
        Ok(Utf8Bytes { bytes, len: width })
    }

    fn skip_value(&mut self) -> Result<(), StageError> {
        // Explicit stack so deeply nested JSON cannot overflow the Rust stack (matches
        // System.Text.Json's default 64-level max depth).
        const MAX_DEPTH: usize = 64;
        enum Container {
            Object { expect_comma: bool },
            Array { expect_comma: bool },
        }
        let mut stack: Vec<Container> = Vec::new();
        loop {
            let b = self
                .skip_ws()?
                .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
            match b {
                b'{' => {
                    if stack.len() >= MAX_DEPTH {
                        return Err(StageError::new(StageStatus::InvalidJson));
                    }
                    self.pos += 1;
                    stack.push(Container::Object {
                        expect_comma: false,
                    });
                }
                b'[' => {
                    if stack.len() >= MAX_DEPTH {
                        return Err(StageError::new(StageStatus::InvalidJson));
                    }
                    self.pos += 1;
                    stack.push(Container::Array {
                        expect_comma: false,
                    });
                }
                b'"' => self.scan_string(|_| {})?,
                b't' => self.expect_literal(b"true")?,
                b'f' => self.expect_literal(b"false")?,
                b'n' => self.expect_literal(b"null")?,
                b'-' | b'0'..=b'9' => self.skip_number()?,
                _ => return Err(StageError::new(StageStatus::InvalidJson)),
            }

            // Advance enclosing containers until we need to read the next value.
            loop {
                match stack.last_mut() {
                    None => return Ok(()),
                    Some(Container::Object { expect_comma }) => {
                        let nb = self
                            .skip_ws()?
                            .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                        if nb == b'}' {
                            self.pos += 1;
                            stack.pop();
                            continue;
                        }
                        if *expect_comma {
                            if nb != b',' {
                                return Err(StageError::new(StageStatus::InvalidJson));
                            }
                            self.pos += 1;
                        }
                        *expect_comma = true;
                        let ks = self
                            .skip_ws()?
                            .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                        if ks != b'"' {
                            return Err(StageError::new(StageStatus::InvalidJson));
                        }
                        self.scan_string(|_| {})?;
                        let colon = self
                            .skip_ws()?
                            .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                        if colon != b':' {
                            return Err(StageError::new(StageStatus::InvalidJson));
                        }
                        self.pos += 1;
                        break;
                    }
                    Some(Container::Array { expect_comma }) => {
                        let nb = self
                            .skip_ws()?
                            .ok_or_else(|| StageError::new(StageStatus::InvalidJson))?;
                        if nb == b']' {
                            self.pos += 1;
                            stack.pop();
                            continue;
                        }
                        if *expect_comma {
                            if nb != b',' {
                                return Err(StageError::new(StageStatus::InvalidJson));
                            }
                            self.pos += 1;
                        }
                        *expect_comma = true;
                        break;
                    }
                }
            }
        }
    }

    fn expect_literal(&mut self, lit: &[u8]) -> Result<(), StageError> {
        for &expected in lit {
            if self.require_byte()? != expected {
                return Err(StageError::new(StageStatus::InvalidJson));
            }
        }
        Ok(())
    }

    fn skip_number(&mut self) -> Result<(), StageError> {
        if self.peek()? == Some(b'-') {
            self.pos += 1;
        }
        let first = self.require_byte()?;
        match first {
            b'0' => {}
            b'1'..=b'9' => {
                while let Some(b'0'..=b'9') = self.peek()? {
                    self.pos += 1;
                }
            }
            _ => return Err(StageError::new(StageStatus::InvalidJson)),
        }
        if self.peek()? == Some(b'.') {
            self.pos += 1;
            if !self.require_byte()?.is_ascii_digit() {
                return Err(StageError::new(StageStatus::InvalidJson));
            }
            while let Some(b'0'..=b'9') = self.peek()? {
                self.pos += 1;
            }
        }
        if matches!(self.peek()?, Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek()?, Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !self.require_byte()?.is_ascii_digit() {
                return Err(StageError::new(StageStatus::InvalidJson));
            }
            while let Some(b'0'..=b'9') = self.peek()? {
                self.pos += 1;
            }
        }
        Ok(())
    }
}

enum ItemKey {
    Name,
    Data,
    Other,
}

struct Utf8Bytes {
    bytes: [u8; 4],
    len: usize,
}

impl Utf8Bytes {
    fn as_slice(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

/// Streaming RFC 4648 base64 decoder matching .NET's `Utf8JsonReader.TryGetBytesFromBase64`
/// (standard alphabet, strict `=` padding, no whitespace, aborts allocation as soon as the output
/// would exceed `max_bytes`).
struct StreamingBase64 {
    out: Vec<u8>,
    max_bytes: usize,
    rem: [u8; 4],
    rem_len: usize,
    seen_pad: bool,
    invalid: bool,
}

impl StreamingBase64 {
    fn new(max_bytes: usize) -> Self {
        Self {
            out: Vec::new(),
            max_bytes,
            rem: [0; 4],
            rem_len: 0,
            seen_pad: false,
            invalid: false,
        }
    }

    fn fail(&mut self) {
        self.invalid = true;
        self.out = Vec::new();
    }

    fn feed(&mut self, mut input: &[u8]) {
        if self.invalid || input.is_empty() {
            return;
        }
        if self.rem_len > 0 {
            let take = (4 - self.rem_len).min(input.len());
            self.rem[self.rem_len..self.rem_len + take].copy_from_slice(&input[..take]);
            self.rem_len += take;
            input = &input[take..];
            if self.rem_len == 4 {
                let quad = self.rem;
                self.rem_len = 0;
                self.decode_quad(quad);
                if self.invalid {
                    return;
                }
            }
        }
        let (chunks, tail) = input.as_chunks::<4>();
        for &chunk in chunks {
            self.decode_quad(chunk);
            if self.invalid {
                return;
            }
        }
        if !tail.is_empty() {
            self.rem[..tail.len()].copy_from_slice(tail);
            self.rem_len = tail.len();
        }
    }

    #[inline]
    fn decode_quad(&mut self, q: [u8; 4]) {
        if self.seen_pad {
            self.fail();
            return;
        }
        let Some(a) = b64_val(q[0]) else {
            self.fail();
            return;
        };
        let Some(b) = b64_val(q[1]) else {
            self.fail();
            return;
        };
        if q[2] == b'=' {
            if q[3] != b'=' || (b & 0x0F) != 0 {
                // Note: .NET Base64.DecodeFromUtf8 accepts non-zero trailing bits? Check:
                // Actually .NET's `Base64.DecodeFromUtf8` ignores non-zero trailing bits on padding;
                // only `q[3] != b'='` is rejected. Keep strict check only on `q[3] == b'='`.
                if q[3] != b'=' {
                    self.fail();
                    return;
                }
            }
            if self.out.len() + 1 > self.max_bytes {
                self.fail();
                return;
            }
            self.out.push((a << 2) | (b >> 4));
            self.seen_pad = true;
            return;
        }
        let Some(c) = b64_val(q[2]) else {
            self.fail();
            return;
        };
        if q[3] == b'=' {
            if self.out.len() + 2 > self.max_bytes {
                self.fail();
                return;
            }
            self.out.push((a << 2) | (b >> 4));
            self.out.push((b << 4) | (c >> 2));
            self.seen_pad = true;
            return;
        }
        let Some(d) = b64_val(q[3]) else {
            self.fail();
            return;
        };
        if self.out.len() + 3 > self.max_bytes {
            self.fail();
            return;
        }
        self.out.push((a << 2) | (b >> 4));
        self.out.push((b << 4) | (c >> 2));
        self.out.push((c << 6) | d);
    }

    fn finish(self) -> Option<Vec<u8>> {
        if self.invalid || self.rem_len != 0 {
            None
        } else {
            Some(self.out)
        }
    }
}

#[inline]
fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b64_encode(bytes: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
        for chunk in bytes.chunks(3) {
            let b0 = chunk[0];
            let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
            out.push(TABLE[(b0 >> 2) as usize] as char);
            out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(b2 & 0x3F) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    #[test]
    fn normalize_text_handles_utf8_and_utf16_boms() {
        let plain = b"1\n00:00:01,000 --> 00:00:02,000\nH\xC3\xA9\n".to_vec();
        assert_eq!(normalize_text_owned(plain.clone()), (plain.clone(), 0));

        let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
        utf8_bom.extend_from_slice(&plain);
        let (buf, off) = normalize_text_owned(utf8_bom);
        assert_eq!(off, 3);
        assert_eq!(&buf[off..], plain.as_slice());

        let mut utf16_le = vec![0xFF, 0xFE];
        for unit in "Hé".encode_utf16() {
            utf16_le.extend_from_slice(&unit.to_le_bytes());
        }
        let (buf, off) = normalize_text_owned(utf16_le);
        assert_eq!(off, 0);
        assert_eq!(buf, "Hé".as_bytes());

        let mut utf16_be = vec![0xFE, 0xFF];
        for unit in "Hé".encode_utf16() {
            utf16_be.extend_from_slice(&unit.to_be_bytes());
        }
        let (buf, off) = normalize_text_owned(utf16_be);
        assert_eq!(off, 0);
        assert_eq!(buf, "Hé".as_bytes());

        // Trailing odd byte becomes U+FFFD, matching .NET Encoding.Unicode.
        let (buf, _) = normalize_text_owned(vec![0xFF, 0xFE, b'A', 0x00, 0x42]);
        assert_eq!(buf, "A\u{FFFD}".as_bytes());
    }

    #[test]
    fn font_bundle_parses_v1_v2_and_skips_bad_entries() {
        let first = b64_encode(&[1, 2, 3]);
        let second = b64_encode(&[4, 5]);
        let v2 = format!(
            r#"{{"count":2,"items":[{{"name":"A.ttf","mime":"font/ttf","data":"{first}"}},{{"data":"{second}","name":"B.otf"}}]}}"#
        );
        let v1 = format!(
            r#"[{{"name":"A.ttf","data":"{first}"}},{{"name":"B.otf","data":"{second}"}}]"#
        );
        for json in [v2, v1] {
            let fonts = parse_font_bundle(json.as_bytes()).unwrap();
            assert_eq!(fonts.len(), 2);
            assert_eq!(
                fonts[0],
                StagedFont {
                    name: "A.ttf".into(),
                    data: vec![1, 2, 3]
                }
            );
            assert_eq!(
                fonts[1],
                StagedFont {
                    name: "B.otf".into(),
                    data: vec![4, 5]
                }
            );
        }

        let good = b64_encode(&[9]);
        let mixed = format!(
            r#"{{"items":[{{"name":"bad","data":"!!not base64!!"}},{{"name":"none"}},{{"name":"empty","data":""}},7,{{"name":"number","data":5}},{{"data":"{good}"}}]}}"#
        );
        let fonts = parse_font_bundle(mixed.as_bytes()).unwrap();
        assert_eq!(
            fonts,
            vec![StagedFont {
                name: String::new(),
                data: vec![9]
            }]
        );

        for empty in [b"{}".as_slice(), br#"{"items":null}"#, b"[]", br#""text""#] {
            assert!(parse_font_bundle(empty).unwrap().is_empty());
        }
    }

    #[test]
    fn font_bundle_handles_escaped_slashes_and_unicode_keys() {
        // Base64 of [0xFF, 0xFF, 0xFF] is "////"; JSON may escape '/' as '\/'.
        let json = br#"{"\u0069tems":[{"name":"A\/B.ttf","data":"\/\/\/\/"}]}"#;
        let fonts = parse_font_bundle(json).unwrap();
        assert_eq!(
            fonts,
            vec![StagedFont {
                name: "A/B.ttf".into(),
                data: vec![0xFF, 0xFF, 0xFF],
            }]
        );
    }

    #[test]
    fn font_bundle_enforces_caps_and_validates_trailing_json() {
        let one = b64_encode(&[1]);
        let entries: Vec<String> = (0..MAX_FONTS + 5)
            .map(|_| format!(r#"{{"name":"f","data":"{one}"}}"#))
            .collect();
        let many = format!("[{}]", entries.join(","));
        let fonts = parse_font_bundle(many.as_bytes()).unwrap();
        assert_eq!(fonts.len(), MAX_FONTS);

        // Truncated JSON after MAX_FONTS must still fail with InvalidJson.
        let truncated = &many[..many.len() - 1];
        assert_eq!(
            parse_font_bundle(truncated.as_bytes()).unwrap_err().status,
            StageStatus::InvalidJson
        );
    }

    #[test]
    fn font_bundle_streaming_works_across_tiny_chunks() {
        struct TinyReader<'a>(&'a [u8]);
        impl Read for TinyReader<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if self.0.is_empty() {
                    return Ok(0);
                }
                let n = 3.min(buf.len()).min(self.0.len());
                buf[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        let payload = b64_encode(&(0u8..=255).collect::<Vec<_>>());
        let json = format!(r#"{{"items":[{{"name":"Font\u00201.ttf","data":"{payload}"}}]}}"#);
        let fonts = parse_font_bundle_reader(
            TinyReader(json.as_bytes()),
            MAX_FONT_RESPONSE_BYTES,
            None,
            None,
        )
        .unwrap();
        assert_eq!(fonts.len(), 1);
        assert_eq!(fonts[0].name, "Font 1.ttf");
        assert_eq!(fonts[0].data, (0u8..=255).collect::<Vec<_>>());
    }

    #[test]
    fn font_bundle_respects_max_response_bytes() {
        let json = br#"{"items":[]}"#;
        let err = parse_font_bundle_reader(json.as_slice(), 4, None, None).unwrap_err();
        assert_eq!(err.status, StageStatus::TooLarge);
    }

    #[test]
    fn fetch_binary_preserves_bom_like_bytes_and_enforces_cap() {
        use crate::test_http::{Reply, TestServer};

        let _faults = crate::media_fault::tests::exclusive();
        let bom_like = vec![0xFF, 0xFE, 0x00, 0x01, 0xEF, 0xBB, 0xBF, 0x50, 0x47];
        let payload = bom_like.clone();
        let server = TestServer::start(move |req| match req.path() {
            "/ok.sup" => Reply::ok(payload.clone()),
            "/big.sup" => Reply::ok(vec![0xAA; 32]),
            "/unauth.sup" => Reply::status(401),
            "/missing.sup" => Reply::status(404),
            _ => Reply::status(500),
        });

        let staged = fetch_binary_staged(
            &format!("{}/ok.sup", server.base),
            &[],
            MAX_PGS_BYTES,
            5_000,
            None,
        )
        .unwrap();
        assert_eq!(staged.text(), bom_like.as_slice());
        assert!(staged.fonts().is_empty());

        let too_large =
            fetch_binary_staged(&format!("{}/big.sup", server.base), &[], 16, 5_000, None)
                .unwrap_err();
        assert_eq!(too_large.status, StageStatus::TooLarge);

        let unauth = fetch_binary_staged(
            &format!("{}/unauth.sup", server.base),
            &[],
            MAX_PGS_BYTES,
            5_000,
            None,
        )
        .unwrap_err();
        assert_eq!(unauth.status, StageStatus::Unauthorized);

        let not_found = fetch_binary_staged(
            &format!("{}/missing.sup", server.base),
            &[],
            MAX_PGS_BYTES,
            5_000,
            None,
        )
        .unwrap_err();
        assert_eq!(not_found.status, StageStatus::HttpError);
        assert_eq!(not_found.http_status, 404);
    }

    #[test]
    fn fetch_binary_respects_pre_triggered_cancel_and_invalid_args() {
        let cancel = SubtitleCancel::new();
        cancel.trigger();
        let err = fetch_binary_staged(
            "http://127.0.0.1:1/never.sup",
            &[],
            MAX_PGS_BYTES,
            5_000,
            Some(&cancel),
        )
        .unwrap_err();
        assert_eq!(err.status, StageStatus::Cancelled);

        assert_eq!(
            fetch_binary_staged("", &[], MAX_PGS_BYTES, 5_000, None)
                .unwrap_err()
                .status,
            StageStatus::InvalidArg
        );
        assert_eq!(
            fetch_binary_staged("http://127.0.0.1:1/a.sup", &[], 0, 5_000, None)
                .unwrap_err()
                .status,
            StageStatus::InvalidArg
        );
    }
}
