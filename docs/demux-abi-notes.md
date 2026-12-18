# bale_demux C ABI: notes for another engine's C interface

Prose notes on how Bale's Rust demuxer (the `bale_demux_*` exports of the native GPU library, ABI version 1)
talks to its C++ caller, the wrapper in Bale's FFmpegInteropX fork. Written for a team designing a new media
engine's C interface under a clean-room rule: this file describes behaviour and contracts only. It contains no
code, no excerpts and no struct layouts.

Background in two lines: the demuxer covers Matroska/WebM and MPEG-TS/M2TS, and the wrapper uses it in place of
libavformat's open, read and seek. libavcodec still decodes. Today the wrapper plays only Matroska from it, and
only from seekable sources. MPEG-TS runs in a shadow comparison mode and does not play from it yet.

## 1. C ABI conventions

**Versioning.**
- One export returns the ABI version (1). The wrapper resolves every export by name when the library loads. If
  any required export is missing or the version is not 1, it falls back to libavformat for the whole process.
- Every input and output struct, with one exception (the allocator struct, see section 6), starts with a 32-bit
  `struct_size`. The caller sets it to at least the ABI 1 size of that struct, or the call fails with the
  argument error.
- The library reads and writes only the ABI 1 bytes. If the caller's struct is larger, the extra bytes are left
  untouched, and the caller's `struct_size` value is written back unchanged.
- The rule for growth is to append fields only. Every struct ends in reserved words that must be zero. Offsets
  are fixed for x64: the same under the Windows MSVC ABI and the System V ABI used by the Linux tests. The
  wrapper checks the sizes and a couple of offsets at compile time.
- In practice ABI 1 has also grown by adding exports. The audio parameters export arrived after ABI 1 shipped,
  without a version bump. The wrapper treats it as optional (if it is missing, the open falls back) by checking
  whether it resolves.

**Handle lifetime.**
- Open returns an opaque handle through an out pointer. If open fails, nothing stays allocated, and the caller
  rewinds its stream and opens libavformat instead.
- Open copies the I/O and allocator descriptors, so the caller's structs may be temporaries. The opaque
  pointers inside them must stay valid until destroy.
- Destroy accepts NULL and also works on a poisoned handle. It hands every packet buffer the library still holds
  back to the caller's release callback.
- Reset (after an I/O error or an abort) and destroy return nothing. All other calls return a status code.

**Error codes.** These are small signed integers. Zero and positive mean success.
- 0 means OK. 1 means end of stream, and only the packet read returns it.
- The negative codes are: argument (null pointer, struct too small, index out of range), data (malformed input),
  I/O (the read callback failed), unsupported (valid but not handled, for example content encryption), out of
  memory (the allocator returned NULL), limit (a size above a configured bound), seek (needs a backward read on
  a forward-only source, or no place to land) and aborted (the abort callback said stop).
- Several codes behave differently depending on the call:
  - At open, data, unsupported and limit all mean "fall back to the other demuxer".
  - In the packet read, data and limit skip the bad element. The next call resynchronises.
  - I/O on a seekable source can be recovered with seek or reset. On a forward-only source it becomes permanent:
    every later read returns the seek error.
- Outputs are written only on success. On any error the output struct is left untouched.
- The wrapper maps the codes to FFmpeg error values: data and limit become invalid data, I/O becomes an I/O
  error, out of memory stays out of memory, aborted becomes "exit", and end of stream stays end of stream.

**Panics.** Every export runs its body under unwind catching. A caught panic returns the data error and marks the
handle poisoned. From then on every call except destroy returns the data error. The caller cannot tell a panic
from malformed data by the code alone.

**Strings and arrays.**
- Strings are UTF-8 and NUL-terminated.
- Format and codec names are static. Titles, attachment file names and MIME types belong to the handle and stay
  valid until destroy.
- The language is a fixed inline 4-byte field (ISO 639-2 plus NUL). It is empty for "und".
- Track extradata and the Dolby Vision configuration record belong to the handle until destroy. The wrapper
  copies both into its own allocations at once, because its context frees whatever it finds.
- Per-packet side data (new extradata, Matroska BlockAdditional) belongs to the handle. It stays valid only
  until the next read, seek, reset or destroy.
- Packet payloads are the exception: they belong to the caller (section 2).
- Absent pointers are NULL with size 0.
- Unknown timestamps are the minimum 64-bit integer. Unknown source size is the maximum 64-bit unsigned integer.

**Logging.** The library never logs. One export returns fixed counters (reads, bytes, bytes read straight into
packet memory, non-contiguous reads, resyncs, dropped packets). The caller writes its own fixed-format log lines
from them.

## 2. Allocator and AVBufferRef

- The caller passes an allocator descriptor with three parts:
  - an opaque pointer;
  - an alloc callback: it takes the opaque pointer and a payload size, and returns a writable data pointer plus
    a caller-defined token through an out parameter, or NULL on failure;
  - a release callback: it takes the opaque pointer and a token.
- **Padding.** The alloc callback must return at least the payload size plus 64 bytes. 64 is the library's
  padding constant and equals libavcodec's input padding. The library writes the payload and zeroes the padding.
- **Handing out.** A packet carries both the data pointer and the token. From that moment the caller owns them,
  and the library never touches that memory again.
- **Release.** The library calls release only for memory it allocated but never handed out: a read error part
  way through a block, a seek in the middle of a laced block, packets still queued at destroy, and queued
  packets of a track that was then discarded.
- **The wrapper's implementation.** Alloc creates an AVBufferRef of payload size plus the FFmpeg padding, and
  returns the buffer's data pointer with the buffer reference itself as the token. Release unreferences the
  buffer. When a packet comes out, the wrapper puts the token straight in as the AVPacket's buffer and points
  the packet's data at the returned pointer. Nothing is copied between demuxer and decoder.
- **Empty packets.** A packet of size 0 comes with a NULL data pointer and token. The wrapper then allocates a
  padding-only zeroed buffer itself, because the decoder treats an empty packet with no data as end of stream.
- **Size.** The wrapper's alloc refuses sizes that would overflow a 32-bit int after padding. The read path
  refuses packets above that size.
- **Alignment.** The ABI says nothing about it. The library writes bytes only and does not appear to rely on
  alignment. In practice the memory has whatever alignment FFmpeg's buffer allocator gives. A new interface
  should state an alignment requirement explicitly.
- **Copies.**
  - Matroska: header-sized pieces go through one internal buffer (64 KiB by default). A payload of half that
    buffer or more is read straight into packet memory. Smaller payloads are copied once out of the buffer.
    zlib-compressed frames are inflated into a temporary buffer first.
  - MPEG-TS: the transport-stream layer assembles PES/access units in its own buffers, then copies them once
    into caller memory.
- All allocator calls happen on the thread that is demuxing.

## 3. What the wrapper needs per track and per packet

**Per track** (one call per index; attachments come after the real tracks, as FFmpeg numbers streams):
- kind (video, audio, data, subtitle, attachment);
- codec: a numeric id plus FFmpeg's codec name as a string. Video ids come from the separate codec-parameter
  module's numbering; audio, subtitle and attachment ids come from the demuxer's own numbering. The two ranges
  do not overlap. Zero means "not in the list", and the name string still says what it is;
- time base as a numerator and denominator. Matroska uses 1/1000 for every track (derived from the
  TimestampScale). MPEG-TS uses 1/90000;
- start time and duration in the track's time base. These follow FFmpeg's "after find stream info" rules,
  measured black-box, so getting them requires reading a probe window ahead (see below);
- disposition bits (with FFmpeg's numeric values), language, title;
- extradata in FFmpeg's form:
  - Matroska H.264/HEVC: the CodecPrivate exactly as stored (avcC/hvcC configuration records), and the packets
    are length-prefixed. MPEG-TS H.264/HEVC: Annex B parameter sets taken from the first access unit that has
    them, and the packets are Annex B. The extradata does not say which form it is in. The wrapper learns that
    from the codec-parameter module's NAL length size output (0 means Annex B);
  - VFW video: the CodecPrivate minus its 40-byte bitmap header. ACM audio: only the extra bytes. FLAC: the
    34-byte stream info. ALAC: with its atom header. VP8/VP9: none;
  - MPEG-1/2/4 video without CodecPrivate: the headers in front of the first picture of the first packet;
  - DVB subtitles and teletext in MPEG-TS: built from their descriptors;
- fourcc tag, bit rate, sample rate, channels, a channel mask (FFmpeg's channel bits, 0 means "by count"), bits
  per coded sample, block align, frame size, initial padding (from CodecDelay), seek preroll, width, height,
  rotation in degrees, and flags (attached picture, content encoding undone per packet);
- for attachments: file name, MIME type and size. The bytes are read on demand through a separate export and
  never during open.

**Video, more detail (two extra exports):**
- A container export returns what the track header states: pixel and display size, default duration, the colour
  elements, mastering metadata, field order and interlacing, and the Dolby Vision configuration record as raw
  bytes.
- A video-parameters export runs the codec-parameter parser on those container values, the extradata and the
  track's first keyframe. The library reads ahead to find that keyframe and keeps it queued for the normal
  read. It returns:
  - profile and level, size, aspect ratio, frame rate, colour, chroma location, field order, bit depth and
    chroma format, reorder depth and NAL length size;
  - HDR10 static metadata: mastering display and content light level;
  - the parsed Dolby Vision configuration: version, profile, level, the RPU/EL/BL present flags, and the base
    layer compatibility id;
  - a validity bitmask saying which of these are settled.
- From those values the wrapper builds the stream's coded side data itself (mastering display, content light
  level, Dolby Vision configuration, display matrix for rotation) and works out the pixel format.
- One Dolby Vision field, the metadata compression bits, is not in the parsed output. The wrapper reads it from a
  raw byte of the container record.

**Audio, more detail (export added later):**
- Returns codec, profile, sample rate, channels, channel mask, raw and coded bit depth, bit rate and frame size,
  as FFmpeg would report them after probing, with a validity bitmask. Nothing is decoded.
- Values the headers cannot settle are left with their bit clear, never guessed. The main case is AAC with
  implicit SBR.
- The wrapper falls back to libavformat in a few cases: an unsettled sample rate for AAC, a Matroska AAC track
  without a config, a missing sample rate or channel count, or a codec it can't map. It also works out the
  sample format itself, because its audio path needs one before the decoder has seen a packet.

**Per packet:**
- track index, pts, dts, duration, byte position (-1 when unknown) and flags;
- flag values equal FFmpeg's packet flag values: key, corrupt (set after an MPEG-TS continuity-counter gap) and
  discard (reserved for MP4 priming, not used yet);
- timestamps:
  - Matroska video has no dts (unknown), except VFW video, where the block time is the dts and the pts is unknown;
  - Matroska audio and subtitles: dts equals pts;
  - MPEG-TS: pts and dts as the stream carries them, signed, so a start close to the 33-bit wrap can be negative;
- duration: 0 means unknown;
- laced Matroska frames come out one per call, with timestamps interpolated across the block;
- skip samples (on the first packet: CodecDelay) and discard padding (from DiscardPadding). The wrapper turns
  them into FFmpeg's skip-samples side data;
- Matroska BlockAdditional: only the first BlockMore, with its BlockAddID.
  - ID 4 (ITU-T T.35): the wrapper checks for the HDR10+ header and converts it to dynamic HDR10+ side data.
  - Any other ID: passed on as raw Matroska block-additional side data.
  - The ABI carries neither the track's BlockAdditionMapping nor the DocType, so the ID is used as it is. That
    is a known gap.
- new extradata: reserved for MP4 sample description changes, not produced yet. MPEG-TS parameter-set changes
  stay in-band.
- Dolby Vision RPUs and in-band HDR SEI stay inside the bitstream. The demuxer does not extract them as side data.

**Discard.** Track discard is a separate call (deliver or drop). Dropped Matroska payloads are skipped without
being allocated or read. MPEG-TS still reads and parses dropped streams but never copies them. The wrapper
compares each stream's discard setting before every read and seek and passes any change on.

**Lazy read-ahead.** The first format or track query reads the probe window ahead: until every audio and video
track has 8 packets, bounded by FFmpeg's default probe size and duration and by packet counts. The first
video-parameters or audio-parameters call reads ahead to the needed packet. Those packets stay queued and
`read_packet` hands them out in file order, so nothing is read twice. A read error during that read-ahead is
held back and returned by the `read_packet` call after the queued packets.

## 4. I/O

**The read callback.**
- The caller passes an I/O descriptor: struct size, flags, total size (or "unknown"), an opaque pointer, a
  positional read callback and an optional abort callback.
- The read callback takes the opaque pointer, an absolute byte offset, a destination buffer and a size. It
  returns the number of bytes read:
  - the full size, or fewer only at the end of the source;
  - 0 at or past the end;
  - negative on error. The library then returns the I/O error and keeps no partial packet.
- The callback may block, for example on the network. It is never called concurrently for one handle.
- So the caller must loop internally until the request is filled. The wrapper's version seeks a COM stream to
  the offset, then reads in a loop until the request is filled or the source ends.

**Seekable and size.**
- One flag marks the source seekable. Without it the source is forward-only: the library never asks for an
  offset below the end of its last read.
- A forward gap (skipped payload) shows up as a higher offset in the next read. The callee has to read and drop
  the bytes in between.
- The total size is optional. On MPEG-TS it is needed to read the file's tail for durations and to seek. A
  seekable MPEG-TS source of unknown size cannot seek.

**Probe.** A pure probe export takes the first bytes (the wrapper passes 4096) and the total size, and returns
one format bit. The wrapper reads those bytes through its own read callback, probes, then opens on the same
stream. When open or building the context fails, it seeks the stream back to 0 and opens libavformat instead.

**What open reads.**
- Matroska: the headers through one chunk (64 KiB by default; every real sample had all its headers inside it),
  plus the Cues and Tags targets that the SeekHead points to. The Cues index is loaded on the first seek by
  default, or at open when a config flag asks for it. Attachments are not read at open.
- MPEG-TS: about five seconds of packets, plus one tail read for the duration.

**Forward-only and reopen today.**
- The ABI supports forward-only sources. A seek on one returns the seek error ("the app remounts instead").
- In practice the wrapper uses `bale_demux` only for seekable random-access streams. Forward-only sources still
  go through libavformat: progressive remux input over a forward-only input stream, HLS through FFmpeg, URI
  sources.
- So any forward-only reopen is driven above the demuxer, by Bale's player:
  - A seek in a progressive remux asks the server for a new stream starting at a keyframe origin at or before
    the target (at most one GOP early).
  - The player mounts a new media source on it, which creates a new demuxer instance from scratch.
  - HLS inside the server's seek window is also remounted locally.
  - No demuxer state carries over between the old and the new mount. The player keeps the timeline offset itself.
- On seekable sources the player's random-access stream runs every read on the system thread pool, straight
  into the caller's buffer, over a shared range reader with a block cache (1 MiB blocks). A second view (a
  stream clone) shares that reader and cache but keeps its own position. Only the shadow comparison mode uses
  a second view. The playing mode reads the primary stream directly.

## 5. Threading

- A handle is used by one thread at a time. Different handles are independent. The library starts no threads of
  its own.
- All callbacks (read, abort, alloc, release) run on the thread that is inside a library call, and only during
  open, packet read, seek, attachment read and destroy.
- In the wrapper, open (and building the FFmpeg-shaped context, including attachment reads) happens on the
  thread that opens the media source. After that, read and seek happen under the wrapper's demux mutex, on
  whichever thread is pulling samples.
- Close can come from any thread. It takes the same lock, so it waits for any read or seek that is running, then
  destroys the handle. Calls after close fail at once without touching the library.
- **Cancel.**
  - There is no cross-thread cancel call. The only interrupt is the abort callback. The library polls it before
    every read callback and between Matroska clusters. When it returns non-zero, the current call returns the
    aborted error.
  - In the wrapper the callback checks an atomic flag set by the owner, and also FFmpeg's interrupt callback (the
    source's "shutting down" state), so it behaves the same as libavformat's interrupt.
  - A read callback that is already blocked has to return on its own first. Nothing inside the library can break
    it. Cancelling a slow network read therefore depends on the stream layer underneath.
- After an abort or I/O error the caller can call reset. Reset drops partial state and queued packets.
  - Seekable Matroska resumes at the next cluster after the last complete block.
  - MPEG-TS retries the transport packet it failed on.
  - A forward-only source fails from then on.
- **Uncertain:** whether the wrapper ever calls reset in the playing path. The packet reader shown here does not.
  An I/O error simply ends reading, as libavformat's end-of-file does.

## 6. What we would change if starting fresh (opinion)

Judgement from reading the ABI, its header and the wrapper. These are not decisions.

- **Decouple from FFmpeg's semantics.**
  - ABI 1 is shaped to rebuild FFmpeg's data model packet for packet, with "as FFmpeg 9.1 does" throughout:
    FFmpeg's codec name strings, disposition, channel, profile and packet-flag values, the start-time rules after
    find-stream-info, and the direction logic of avformat_seek_file.
  - That was right for a drop-in replacement validated by A/B comparison. For a new engine it brings in many
    accidental rules. Examples: a frame after one of unknown length gets no timestamp; Matroska video has no dts
    while MPEG-TS video has one; a forward seek is chosen by comparing the unsigned distances between the
    target and the two bounds.
  - Define the engine's own semantics and keep any FFmpeg mapping in an adapter.
- **One set of units and "unknown" markers.** Format times are in microseconds, chapters in nanoseconds and
  tracks in their own time base. An unknown packet duration is 0, while an unknown track duration is the
  minimum 64-bit integer. Pick one convention.
- **One codec namespace.** Video ids come from another module's numbering and audio and subtitle ids from the
  demuxer's own. Each also comes with a name string that callers end up comparing. A single registry with
  stable ids would be cleaner.
- **Say the bitstream form explicitly.** Extradata and packets carry no marker for avcC/hvcC
  (length-prefixed) versus Annex B. The caller learns it from a second module's NAL length size output, and it
  differs by container (Matroska length-prefixed, MPEG-TS Annex B). Put the packaging form in the track
  description, or offer a normalised output form.
- **Give the allocator a header.** The allocator descriptor is the only struct without a size field and reserved
  space, so it cannot grow. It also has no alignment argument, and the padding is a fixed library constant.
  Give it a size field, an alignment and padding the caller can state, and say plainly which side frees memory
  in which case.
- **Make the read-ahead an explicit step.** The format and track getters look like pure queries but can read
  megabytes over the network on first use. Errors during that read-ahead are held back to a later packet read.
  The video- and audio-parameter calls also read ahead, each with its own bound, and the audio call has to be
  made before the first packet read. A clear "probe" or "find stream info" step with its own status and limits
  would be easier to reason about and to cancel.
- **Expose all side data, generically.** Only the first BlockMore is exposed, without the track's
  BlockAdditionMapping or the DocType, so the caller can't apply the spec's ID mapping. One Dolby Vision field
  has to be read from a raw byte of the container record. A list of typed side-data entries per packet and per
  track, each with its source container's mapping, would remove those workarounds.
- **Version additions properly.** The audio-parameters export arrived inside ABI 1, and callers detect it by
  whether the symbol resolves. A minor version number or a capability query would make that explicit.
- **Keep panics and data errors apart.** Panics surface as the data error, and the handle is poisoned without
  saying so. A separate "internal" code (or a poisoned state the caller can query) would help diagnostics.
- **Allow cancelling a blocked read.** Abort is polled only between reads. A slow network read blocks close
  until it returns, so close latency depends on the stream layer. A cancel export callable from another thread,
  passed through to the I/O layer, or a timeout contract on the read callback, would make close times
  predictable.
- **Settle the copy path per container.** Matroska reads large payloads straight into caller memory, but MPEG-TS
  assembles into internal buffers and copies once. That is inherent to TS reassembly, but the ABI promises "one
  copy per payload byte" only in the Matroska section.
- **Pick one width for values.** Track bit rate is 32-bit while the audio-parameter bit rate is 64-bit. Sizes are
  64-bit in the ABI, but the wrapper refuses anything above a 32-bit int.
- **Treat forward-only as a first-class case, or drop it.** The ABI handles forward-only sources carefully: gap
  skipping by the callee, I/O errors that become permanent, seek errors. But the only caller never uses that
  path, and remounting for seeks happens two layers up. Either design the reopen into the engine (open at a
  byte offset or keyframe origin with a known timeline offset) or leave it out of the demuxer interface.
- **Reset and destroy return nothing.** That is fine for destroy. Reset could say whether resuming is possible
  (seekable) or not (forward-only) instead of leaving the answer for the next read.

## Things the code does not settle

- Alignment of packet memory: unspecified (see section 2).
- Whether reset is ever used in the playing path (see section 5).
- How MPEG-TS will be wired for playback. It runs only in the shadow comparison today, and the design note says
  it will follow Matroska's steps.
- How MP4 and fragmented MP4 over forward-only sources will look. The format bits and the "new extradata" and
  "discard" packet fields are reserved for them, but nothing produces them yet.
- The demuxer-sourced video parameters in the shadow comparison: the design note lists them as not yet
  compared against FFmpeg, though they are in use in the playing mode.
