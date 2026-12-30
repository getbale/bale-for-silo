//! What a file is that plays without a server, for the debug server's `play-url`: FFmpeg looks into it through the film's own reader,
//! before the film opens. FFmpeg never gets an address, and no name, tag or title of the file comes out of here.
//!
//! The structures are read by the offsets of FFmpeg 9's public headers (libavformat/avformat.h, libavcodec/codec_par.h,
//! libavutil/pixdesc.h), so its three libraries have to say that they are that version first.

use std::cell::Cell;
use std::ffi::{CStr, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{null, null_mut};

use bale_app::player_host::debug_file::{FileFacts, SoundFacts};

use crate::gpu_layer::{Export, functions};

type Pointer = *mut c_void;
type Text = *const c_char;
type Reads = unsafe extern "C" fn(Pointer, *mut u8, i32) -> i32;
type Seeks = unsafe extern "C" fn(Pointer, i64, i32) -> i64;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Fraction {
    above: i32,
    below: i32,
}

impl Fraction {
    fn value(self) -> Option<f64> {
        (self.above > 0 && self.below > 0).then(|| f64::from(self.above) / f64::from(self.below))
    }
}

functions! {
    /// Of avformat, avcodec and avutil.
    FFmpeg {
        avformat_version: fn() -> u32;
        avformat_alloc_context: fn() -> Pointer;
        avformat_open_input: fn(*mut Pointer, Text, Pointer, *mut Pointer) -> i32;
        avformat_find_stream_info: fn(Pointer, *mut Pointer) -> i32;
        avformat_close_input: fn(*mut Pointer);
        avio_alloc_context: fn(Pointer, i32, i32, Pointer, Reads, Pointer, Seeks) -> Pointer;
        avio_context_free: fn(*mut Pointer);
        av_guess_frame_rate: fn(Pointer, Pointer, Pointer) -> Fraction;
        av_find_best_stream: fn(Pointer, i32, i32, i32, Pointer, i32) -> i32;
        avcodec_version: fn() -> u32;
        avcodec_get_name: fn(i32) -> Text;
        avcodec_profile_name: fn(i32, i32) -> Text;
        av_packet_side_data_get: fn(Pointer, i32, i32) -> Pointer;
        avutil_version: fn() -> u32;
        av_malloc: fn(usize) -> Pointer;
        av_free: fn(Pointer);
        av_dict_set: fn(*mut Pointer, Text, Text, i32) -> i32;
        av_dict_free: fn(*mut Pointer);
        av_pix_fmt_desc_get: fn(i32) -> Pointer;
        av_get_pix_fmt_name: fn(i32) -> Text;
        av_color_transfer_name: fn(i32) -> Text;
        av_color_primaries_name: fn(i32) -> Text;
        av_color_space_name: fn(i32) -> Text;
        av_color_range_name: fn(i32) -> Text;
    }
}

/// Where the fields lie, in bytes.
mod at {
    /// `AVFormatContext`
    pub const INPUT_FORMAT: usize = 8;
    pub const IO: usize = 32;
    pub const STREAM_COUNT: usize = 44;
    pub const STREAMS: usize = 48;
    pub const DURATION: usize = 104;
    /// `AVIOContext`
    pub const IO_BUFFER: usize = 8;
    /// `AVStream`
    pub const PARAMETERS: usize = 16;
    pub const DISPOSITION: usize = 64;
    pub const AVERAGE_RATE: usize = 88;
    /// `AVCodecParameters`
    pub const TYPE: usize = 0;
    pub const CODEC: usize = 4;
    pub const SIDE_DATA: usize = 32;
    pub const SIDE_DATA_COUNT: usize = 40;
    pub const PIXEL_FORMAT: usize = 44;
    pub const RAW_DEPTH: usize = 60;
    pub const PROFILE: usize = 64;
    pub const WIDTH: usize = 72;
    pub const HEIGHT: usize = 76;
    pub const RATE: usize = 88;
    pub const RANGE: usize = 100;
    pub const PRIMARIES: usize = 104;
    pub const TRANSFER: usize = 108;
    pub const MATRIX: usize = 112;
    /// In its `AVChannelLayout`.
    pub const CHANNELS: usize = 132;
    /// `AVPixFmtDescriptor`
    pub const COMPONENT_DEPTH: usize = 40;
}

const VIDEO: i32 = 0;
const AUDIO: i32 = 1;
const ATTACHED_PICTURE: i32 = 1 << 10;
const DOLBY_VISION: i32 = 29;
const MOST_STREAMS: u32 = 32;
const BUFFER: usize = 32 * 1024;
const END_OF_FILE: i32 = -541_478_725;
const IO_ERROR: i32 = -5;
const ASKS_LENGTH: i32 = 0x1_0000;
const FORCED: i32 = 0x2_0000;

/// The file, from any place of it.
pub trait Bytes {
    fn length(&self) -> u64;
    /// How many bytes it put there; 0: the file ends here. None: it couldn't, or nobody wants to know any more.
    fn read(&self, position: u64, buffer: &mut [u8]) -> Option<usize>;
}

impl FFmpeg {
    fn is_ours(&self) -> bool {
        // SAFETY: three functions without arguments, of every version.
        let versions = unsafe {
            [
                (self.avformat_version)(),
                (self.avcodec_version)(),
                (self.avutil_version)(),
            ]
        };
        size_of::<Pointer>() == 8 && versions.map(|version| version >> 16) == [63, 63, 61]
    }
}

/// What the file is, or why it can't be played, in words without anything of the file's.
pub fn look(ffmpeg: Option<FFmpeg>, bytes: &dyn Bytes) -> Result<FileFacts, String> {
    let Some(ffmpeg) = ffmpeg.filter(FFmpeg::is_ours) else {
        return Err("Debug file probe requires the packaged FFmpeg 9 ABI.".to_owned());
    };
    let input = Input {
        bytes,
        position: Cell::new(0),
    };
    let mut look = Look {
        ffmpeg,
        io: null_mut(),
        context: null_mut(),
        options: null_mut(),
    };
    // SAFETY: the libraries are the version whose functions and structures these are, and `input` lives longer than `look`.
    unsafe {
        look.open(&input)?;
        look.facts()
    }
}

struct Input<'a> {
    bytes: &'a dyn Bytes,
    position: Cell<u64>,
}

/// FFmpeg asks for the next bytes.
unsafe extern "C" fn reads(input: Pointer, buffer: *mut u8, room: i32) -> i32 {
    let read = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: what `open` gave, and FFmpeg's own buffer with that much room, which it may not have written to yet.
        let (input, buffer) = unsafe {
            let room = usize::try_from(room).ok()?;
            buffer.write_bytes(0, room);
            let buffer = std::slice::from_raw_parts_mut(buffer, room);
            (&*input.cast::<Input<'_>>(), buffer)
        };
        let count = input.bytes.read(input.position.get(), buffer)?;
        input.position.set(input.position.get() + count as u64);
        Some(if count == 0 {
            END_OF_FILE
        } else {
            count as i32
        })
    }));
    read.ok().flatten().unwrap_or(IO_ERROR)
}

/// FFmpeg goes elsewhere in the file, or asks how long it is.
unsafe extern "C" fn seeks(input: Pointer, offset: i64, whence: i32) -> i64 {
    // SAFETY: what `open` gave.
    let input = unsafe { &*input.cast::<Input<'_>>() };
    let length = catch_unwind(AssertUnwindSafe(|| input.bytes.length()));
    let Some(length) = length.ok().and_then(|length| i64::try_from(length).ok()) else {
        return IO_ERROR.into();
    };
    let from = match whence & !FORCED {
        ASKS_LENGTH => return length,
        0 => 0,
        1 => input.position.get().cast_signed(),
        2 => length,
        _ => return IO_ERROR.into(),
    };
    match from.checked_add(offset).map(u64::try_from) {
        Some(Ok(position)) => {
            input.position.set(position);
            position.cast_signed()
        }
        _ => IO_ERROR.into(),
    }
}

/// What FFmpeg holds while it looks. It gives all of it back.
struct Look {
    ffmpeg: FFmpeg,
    io: Pointer,
    context: Pointer,
    options: Pointer,
}

impl Drop for Look {
    fn drop(&mut self) {
        // SAFETY: each is null or this one's own, and nothing uses them after this.
        unsafe {
            (self.ffmpeg.av_dict_free)(&mut self.options);
            if !self.context.is_null() {
                (self.ffmpeg.avformat_close_input)(&mut self.context);
            }
            if !self.io.is_null() {
                // `avio_context_free` leaves the buffer, which FFmpeg may have replaced.
                (self.ffmpeg.av_free)(field(self.io, at::IO_BUFFER));
                (self.ffmpeg.avio_context_free)(&mut self.io);
            }
        }
    }
}

/// # Safety
/// `structure` has a `T` there.
unsafe fn field<T: Copy>(structure: Pointer, offset: usize) -> T {
    // SAFETY: the caller's promise.
    unsafe { structure.cast::<u8>().add(offset).cast::<T>().read() }
}

/// # Safety
/// `text` is null or ends in a zero byte.
unsafe fn words(text: Text) -> Option<String> {
    // SAFETY: the caller's promise.
    let text = (!text.is_null()).then(|| unsafe { CStr::from_ptr(text) });
    text.map(|text| text.to_string_lossy().into_owned())
}

fn worked(answer: i32) -> Result<(), String> {
    if answer < 0 {
        return Err(format!("Debug file probe failed (FFmpeg {answer})."));
    }
    Ok(())
}

/// All of these: the library is the version whose structures `at` describes.
impl Look {
    /// # Safety
    /// `input` outlives this.
    unsafe fn open(&mut self, input: &Input<'_>) -> Result<(), String> {
        let no_memory = || "Debug file probe has no memory.".to_owned();
        let ffmpeg = self.ffmpeg;
        // SAFETY: FFmpeg's own ways to make each, and `io` has the buffer from then on.
        unsafe {
            let buffer = (ffmpeg.av_malloc)(BUFFER);
            if buffer.is_null() {
                return Err(no_memory());
            }
            let input = std::ptr::from_ref(input).cast_mut().cast();
            self.io = (ffmpeg.avio_alloc_context)(
                buffer,
                BUFFER as i32,
                0,
                input,
                reads,
                null_mut(),
                seeks,
            );
            if self.io.is_null() {
                (ffmpeg.av_free)(buffer);
                return Err(no_memory());
            }
            self.context = (ffmpeg.avformat_alloc_context)();
            if self.context.is_null() {
                return Err(no_memory());
            }
            let io = self.context.cast::<u8>().add(at::IO).cast::<Pointer>();
            io.write(self.io);
        }
        // Plain files that need no other. No playlist and no address in the file is followed, whatever it says it is.
        for (name, value) in [
            (
                c"format_whitelist",
                c"mov,matroska,avi,mpegts,mpeg,ogg,asf,flv,ivf",
            ),
            (c"protocol_whitelist", c""),
            (c"probesize", c"5000000"),
            (c"analyzeduration", c"5000000"),
            (c"max_streams", c"32"),
        ] {
            // SAFETY: two texts that end in a zero byte, which FFmpeg copies.
            let set = unsafe {
                (ffmpeg.av_dict_set)(&mut self.options, name.as_ptr(), value.as_ptr(), 0)
            };
            worked(set)?;
        }
        // SAFETY: a context with its own reader, so that it opens nothing. It sets it to null if it fails.
        worked(unsafe {
            (ffmpeg.avformat_open_input)(&mut self.context, null(), null_mut(), &mut self.options)
        })?;
        self.read_streams()
    }

    /// It may decode a picture for what the container doesn't say, on one thread: the pages and the player share four cores.
    fn read_streams(&self) -> Result<(), String> {
        let ffmpeg = self.ffmpeg;
        let count = self.stream_count();
        if !(1..=MOST_STREAMS).contains(&count) {
            return Err("Debug file stream inventory is unsupported.".to_owned());
        }
        let mut options = vec![null_mut::<c_void>(); count as usize];
        // SAFETY: an open context, and options for each of its streams, which are given back.
        unsafe {
            for options in &mut options {
                (ffmpeg.av_dict_set)(options, c"threads".as_ptr(), c"1".as_ptr(), 0);
            }
            let read = (ffmpeg.avformat_find_stream_info)(self.context, options.as_mut_ptr());
            for options in &mut options {
                (ffmpeg.av_dict_free)(options);
            }
            worked(read)
        }
    }

    fn stream_count(&self) -> u32 {
        // SAFETY: an open context.
        unsafe { field(self.context, at::STREAM_COUNT) }
    }

    /// A stream and its parameters.
    ///
    /// # Safety
    /// There is a stream of that number.
    unsafe fn stream(&self, index: usize) -> (Pointer, Pointer) {
        // SAFETY: an open context, and the caller's promise.
        unsafe {
            let streams: *mut Pointer = field(self.context, at::STREAMS);
            let stream = streams.add(index).read();
            (stream, field(stream, at::PARAMETERS))
        }
    }

    /// # Safety
    /// The context is open and its streams were read.
    unsafe fn facts(&self) -> Result<FileFacts, String> {
        let ffmpeg = self.ffmpeg;
        // SAFETY: an open context, its streams, and FFmpeg's names of what they hold.
        unsafe {
            let mut videos = (0..self.stream_count() as usize)
                .map(|index| self.stream(index))
                .filter(|(stream, parameters)| {
                    let disposition: i32 = field(*stream, at::DISPOSITION);
                    field::<i32>(*parameters, at::TYPE) == VIDEO
                        && disposition & ATTACHED_PICTURE == 0
                });
            let (Some((video, parameters)), None) = (videos.next(), videos.next()) else {
                return Err("Debug file playback requires exactly one video stream.".to_owned());
            };
            let number = |offset| field::<i32>(parameters, offset);
            let side_data: Pointer = field(parameters, at::SIDE_DATA);
            let side_data_count = number(at::SIDE_DATA_COUNT);
            // It doesn't show whether what lies below it can be played alone.
            if !(ffmpeg.av_packet_side_data_get)(side_data, side_data_count, DOLBY_VISION).is_null()
            {
                let why =
                    "Debug file probe does not support Dolby Vision; use a plain base-layer clip.";
                return Err(why.to_owned());
            }
            let pixels = (ffmpeg.av_pix_fmt_desc_get)(number(at::PIXEL_FORMAT));
            let depth = if pixels.is_null() {
                number(at::RAW_DEPTH)
            } else {
                field(pixels, at::COMPONENT_DEPTH)
            };
            let (width, height) = (number(at::WIDTH), number(at::HEIGHT));
            if width <= 0 || height <= 0 || !(1..=16).contains(&depth) {
                let why = "Debug file probe could not determine video dimensions or depth.";
                return Err(why.to_owned());
            }
            let rates = [
                (ffmpeg.av_guess_frame_rate)(self.context, video, null_mut()),
                field(video, at::AVERAGE_RATE),
                field(parameters, at::RATE),
            ];
            let codec = number(at::CODEC);
            let duration: i64 = field(self.context, at::DURATION);
            Ok(FileFacts {
                container: self.container()?,
                codec: words((ffmpeg.avcodec_get_name)(codec)),
                width: width.into(),
                height: height.into(),
                bit_depth: depth.into(),
                pixel_format: words((ffmpeg.av_get_pix_fmt_name)(number(at::PIXEL_FORMAT))),
                profile: words((ffmpeg.avcodec_profile_name)(codec, number(at::PROFILE))),
                color_transfer: words((ffmpeg.av_color_transfer_name)(number(at::TRANSFER))),
                color_primaries: words((ffmpeg.av_color_primaries_name)(number(at::PRIMARIES))),
                color_space: words((ffmpeg.av_color_space_name)(number(at::MATRIX))),
                color_range: words((ffmpeg.av_color_range_name)(number(at::RANGE))),
                audio_codec: self.audio_codec(),
                sounds: self.sounds(),
                frame_rate: rates.into_iter().find_map(Fraction::value),
                duration_seconds: (duration > 0).then(|| duration as f64 / 1_000_000.0),
            })
        }
    }

    /// # Safety
    /// The context is open.
    unsafe fn container(&self) -> Result<String, String> {
        // SAFETY: an open context has a format, whose first field is its name.
        let names = unsafe {
            let format: Pointer = field(self.context, at::INPUT_FORMAT);
            words(field(format, 0))
        };
        let names = names.unwrap_or_default();
        let container = match names.split(',').next().unwrap_or_default() {
            "mov" => "mp4",
            name @ ("matroska" | "mpegts" | "avi" | "mpeg" | "ogg" | "asf" | "flv" | "ivf") => name,
            _ => return Err("Debug file container is unsupported.".to_owned()),
        };
        Ok(container.to_owned())
    }

    /// # Safety
    /// The context is open and its streams were read.
    unsafe fn audio_codec(&self) -> Option<String> {
        let ffmpeg = self.ffmpeg;
        // SAFETY: an open context, and the number of one of its streams.
        unsafe {
            let best = (ffmpeg.av_find_best_stream)(self.context, AUDIO, -1, -1, null_mut(), 0);
            let (_, parameters) = self.stream(usize::try_from(best).ok()?);
            words((ffmpeg.avcodec_get_name)(field(parameters, at::CODEC)))
        }
    }

    /// Every audio stream, in the file's order.
    ///
    /// # Safety
    /// The context is open and its streams were read.
    unsafe fn sounds(&self) -> Vec<SoundFacts> {
        let ffmpeg = self.ffmpeg;
        // SAFETY: an open context, its streams, and FFmpeg's names of what they hold.
        unsafe {
            (0..self.stream_count() as usize)
                .map(|index| self.stream(index).1)
                .filter(|parameters| field::<i32>(*parameters, at::TYPE) == AUDIO)
                .map(|parameters| {
                    let channels: i32 = field(parameters, at::CHANNELS);
                    SoundFacts {
                        codec: words((ffmpeg.avcodec_get_name)(field(parameters, at::CODEC))),
                        channels: (channels > 0).then_some(channels.into()),
                    }
                })
                .collect()
        }
    }
}

/// The package's own.
#[cfg(windows)]
pub fn packaged() -> Option<FFmpeg> {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::LibraryLoader::LoadPackagedLibrary;
    use windows_core::w;

    let names = [
        w!("avformat-63.dll"),
        w!("avcodec-63.dll"),
        w!("avutil-61.dll"),
    ];
    // SAFETY: libraries of this package, which stay loaded until the process ends.
    let loaded = names.map(|name| unsafe { LoadPackagedLibrary(name, None) }.ok());
    let [Some(format), Some(codec), Some(util)] = loaded else {
        return None;
    };
    let libraries: [HMODULE; 3] = [format, codec, util];
    let export = |name: &CStr| -> Option<Export> {
        let mut libraries = libraries.into_iter();
        libraries.find_map(|library| crate::gpu_library::export(library, name))
    };
    // SAFETY: FFmpeg's functions of those names. Their version is asked before any other is called.
    unsafe { FFmpeg::find(export) }
}

#[cfg(test)]
#[path = "file_probe_tests.rs"]
mod tests;
