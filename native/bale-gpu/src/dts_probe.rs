//! Debug DTS decoder probe (DEBUG_SERVER `GET /dts-probe`): does the console's own Media Foundation have an
//! audio decoder MFT for DTS, and does it turn DTS core frames into PCM?
//!
//! `bale_gpu_dts_probe` (Windows, `debug-probes` only) writes a plain-text report:
//! a. `MFTEnumEx(MFT_CATEGORY_AUDIO_DECODER, MFT_ENUM_FLAG_ALL)` filtered on each DTS input subtype;
//! b. every audio decoder MFT with its flags and registered input subtypes;
//! c. for each DTS decoder found: input type (DTS 5.1 48 kHz, then without a channel count), its output types,
//!    and the caller's DTS core frames pushed through `ProcessInput`/`ProcessOutput`.
//!
//! Every failing call is a report line; nothing panics across the ABI. The frame splitting, subtype names and
//! flag text below are platform-neutral and tested on Linux.

/// The DTS core sync word (big-endian 14-bit-packed streams are not handled: Matroska/MP4 carry 16-bit BE).
pub const DTS_SYNC: [u8; 4] = [0x7F, 0xFE, 0x80, 0x01];

/// At most this many frames are pushed through a decoder (20 s of 512-sample frames at 48 kHz is 1875).
pub const MAX_FRAMES: usize = 4000;

/// The core frame size from a frame header (FSIZE + 1, bits 46..59), when the header is long enough.
pub fn core_frame_size(frame: &[u8]) -> Option<usize> {
    if frame.len() < 10 || frame[..4] != DTS_SYNC {
        return None;
    }
    let fsize = ((usize::from(frame[5]) & 0x03) << 12)
        | (usize::from(frame[6]) << 4)
        | (usize::from(frame[7]) >> 4);
    Some(fsize + 1)
}

/// Splits a raw DTS stream into frames on the sync word: each frame runs from one sync word to the next. The
/// header's frame size is trusted when another sync word (or the end) follows it, which keeps a sync pattern
/// inside the payload from cutting a frame. Bytes before the first sync word are skipped.
pub fn split_frames(data: &[u8]) -> Vec<&[u8]> {
    let find = |from: usize| -> Option<usize> {
        data.get(from..)?
            .windows(4)
            .position(|w| w == DTS_SYNC)
            .map(|p| p + from)
    };
    let mut frames = Vec::new();
    let mut start = match find(0) {
        Some(start) => start,
        None => return frames,
    };
    while start < data.len() {
        let by_header = core_frame_size(&data[start..])
            .map(|size| start + size)
            .filter(|&end| {
                end > start + 4
                    && (end == data.len() || data.get(end..end + 4) == Some(&DTS_SYNC[..]))
            });
        let end = by_header.or_else(|| find(start + 4)).unwrap_or(data.len());
        frames.push(&data[start..end]);
        start = end;
    }
    frames
}

/// A subtype GUID's name, as 128-bit value, for the subtypes an audio decoder plausibly registers.
pub fn subtype_name(guid: u128) -> Option<&'static str> {
    SUBTYPE_NAMES
        .iter()
        .find(|(value, _)| *value == guid)
        .map(|(_, name)| *name)
}

/// Output subtypes that are decoded audio (PCM or float); anything else is still a bitstream.
pub const DECODED_SUBTYPES: &[u128] = &[
    0x00000001_0000_0010_8000_00aa00389b71,
    0x00000003_0000_0010_8000_00aa00389b71,
    0xfa39cd94_bc64_4ab1_9b71_dcd09d5a7e7a,
];

/// The probe's verdict from the output subtype that was set and the bytes the decoder produced.
pub fn decode_verdict(output_subtype: u128, bytes: u64) -> String {
    if bytes == 0 {
        "no PCM produced".to_owned()
    } else if DECODED_SUBTYPES.contains(&output_subtype) {
        "PCM produced".to_owned()
    } else {
        format!(
            "no PCM (output is {}: an IEC 61937 bitstream for passthrough, not decoded audio)",
            subtype_text(output_subtype)
        )
    }
}

/// Audio subtypes (mfapi.h and ksmedia.h IEC 61937, as in the windows crate 0.62). MFAudioFormat_DTS and
/// MFAudioFormat_Dolby_AC3_SPDIF share their GUIDs with KSDATAFORMAT_SUBTYPE_IEC61937_DTS / _DOLBY_DIGITAL.
pub const SUBTYPE_NAMES: &[(u128, &str)] = &[
    (0x00000008_0000_0010_8000_00aa00389b71, "MFAudioFormat_DTS"),
    (
        0xe06d8033_db46_11cf_b4d1_00805f6cbbea,
        "MFAudioFormat_DTS_RAW",
    ),
    (
        0xa2e58eb7_0fa9_48bb_a40c_fa0e156d0645,
        "MFAudioFormat_DTS_HD",
    ),
    (
        0x45b37c1b_8c70_4e59_a7be_a1e42c81c80d,
        "MFAudioFormat_DTS_XLL",
    ),
    (
        0xc2fe6f0a_4e3c_4df1_9b60_50863091e4b9,
        "MFAudioFormat_DTS_LBR",
    ),
    (
        0x87020117_ace3_42de_b73e_c656706263f8,
        "MFAudioFormat_DTS_UHD",
    ),
    (
        0x9b9cca00_91b9_4ccc_883a_8f787ac3cc86,
        "MFAudioFormat_DTS_UHDY",
    ),
    (0x00000001_0000_0010_8000_00aa00389b71, "MFAudioFormat_PCM"),
    (
        0x00000003_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_Float",
    ),
    (
        0xfa39cd94_bc64_4ab1_9b71_dcd09d5a7e7a,
        "MFAudioFormat_Float_SpatialObjects",
    ),
    (0x00001610_0000_0010_8000_00aa00389b71, "MFAudioFormat_AAC"),
    (0x00001600_0000_0010_8000_00aa00389b71, "MFAudioFormat_ADTS"),
    (0x00006c61_0000_0010_8000_00aa00389b71, "MFAudioFormat_ALAC"),
    (
        0x00007361_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_AMR_NB",
    ),
    (
        0x00007362_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_AMR_WB",
    ),
    (
        0x00007363_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_AMR_WP",
    ),
    (
        0xe06d802c_db46_11cf_b4d1_00805f6cbbea,
        "MFAudioFormat_Dolby_AC3",
    ),
    (
        0x00002000_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_Dolby_AC3 (WAVE_FORMAT_DOLBY_AC3)",
    ),
    (
        0x00000092_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_Dolby_AC3_SPDIF",
    ),
    (
        0xa7fb87af_2d02_42fb_a4d4_05cd93843bdd,
        "MFAudioFormat_Dolby_DDPlus",
    ),
    (
        0x0000ac40_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_Dolby_AC4",
    ),
    (
        0x36b7927c_3d87_4a2a_9196_a21ad9e935e6,
        "MFAudioFormat_Dolby_AC4_V1",
    ),
    (
        0x7998b2a0_17dd_49b6_8dfa_9b278552a2ac,
        "MFAudioFormat_Dolby_AC4_V2",
    ),
    (
        0x9d8dccc6_d156_4fb8_979c_a85be7d21dfa,
        "MFAudioFormat_Dolby_AC4_V1_ES",
    ),
    (
        0x7e58c9f9_b070_45f4_8ccd_a99a0417c1ac,
        "MFAudioFormat_Dolby_AC4_V2_ES",
    ),
    (0xe06d8032_db46_11cf_b4d1_00805f6cbbea, "MFAudioFormat_LPCM"),
    (0x0000f1ac_0000_0010_8000_00aa00389b71, "MFAudioFormat_FLAC"),
    (0x00000055_0000_0010_8000_00aa00389b71, "MFAudioFormat_MP3"),
    (0x00000050_0000_0010_8000_00aa00389b71, "MFAudioFormat_MPEG"),
    (0x0000000a_0000_0010_8000_00aa00389b71, "MFAudioFormat_MSP1"),
    (0x0000704f_0000_0010_8000_00aa00389b71, "MFAudioFormat_Opus"),
    (
        0x8d2fd10b_5841_4a6b_8905_588fec1aded9,
        "MFAudioFormat_Vorbis",
    ),
    (
        0x00000161_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_WMAudioV8",
    ),
    (
        0x00000162_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_WMAudioV9",
    ),
    (
        0x00000163_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_WMAudio_Lossless",
    ),
    (
        0x00000164_0000_0010_8000_00aa00389b71,
        "MFAudioFormat_WMASPDIF",
    ),
    (
        0x00000011_0000_0010_8000_00aa00389b71,
        "WAVE_FORMAT_IMA_ADPCM",
    ),
    (
        0x00000006_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_AAC",
    ),
    (
        0x00000008_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_ATRAC",
    ),
    (
        0x0000000a_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_DIGITAL_PLUS",
    ),
    (
        0x0000010a_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_DIGITAL_PLUS_ATMOS",
    ),
    (
        0x0000010c_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_MAT20",
    ),
    (
        0x0000030c_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_MAT21",
    ),
    (
        0x0000000c_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_DOLBY_MLP",
    ),
    (
        0x0000000d_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_DST",
    ),
    (
        0x0000000b_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_DTS_HD",
    ),
    (
        0x0000010b_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_DTSX_E1",
    ),
    (
        0x0000030b_0cea_0010_8000_00aa00389b71,
        "KSDATAFORMAT_SUBTYPE_IEC61937_DTSX_E2",
    ),
    (0x00000002_0000_0010_8000_00aa00389b71, "WAVE_FORMAT_ADPCM"),
    (0x00000006_0000_0010_8000_00aa00389b71, "WAVE_FORMAT_ALAW"),
    (0x00000007_0000_0010_8000_00aa00389b71, "WAVE_FORMAT_MULAW"),
    (0x00000031_0000_0010_8000_00aa00389b71, "WAVE_FORMAT_GSM610"),
];

/// A 128-bit GUID value in registry form.
pub fn guid_text(guid: u128) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}",
        (guid >> 96) as u32,
        (guid >> 80) as u16,
        (guid >> 64) as u16,
        (guid >> 48) as u16,
        guid & 0xFFFF_FFFF_FFFF
    )
}

/// The name, else the GUID text.
pub fn subtype_text(guid: u128) -> String {
    subtype_name(guid).map_or_else(|| guid_text(guid), str::to_owned)
}

/// `MFT_ENUM_FLAG` bits as a decoder's `MF_TRANSFORM_FLAGS_Attribute` reports them.
pub fn mft_flags_text(flags: u32) -> String {
    const NAMES: [(u32, &str); 7] = [
        (0x01, "SYNCMFT"),
        (0x02, "ASYNCMFT"),
        (0x04, "HARDWARE"),
        (0x08, "FIELDOFUSE"),
        (0x10, "LOCALMFT"),
        (0x20, "TRANSCODE_ONLY"),
        (0x40, "SORTANDFILTER"),
    ];
    let mut parts: Vec<String> = NAMES
        .iter()
        .filter(|(bit, _)| flags & bit != 0)
        .map(|(_, n)| (*n).to_owned())
        .collect();
    let rest = flags & !NAMES.iter().fold(0, |all, (bit, _)| all | bit);
    if rest != 0 {
        parts.push(format!("0x{rest:X}"));
    }
    if parts.is_empty() {
        parts.push("none".to_owned());
    }
    format!("0x{flags:X} ({})", parts.join("|"))
}

/// The largest absolute sample of interleaved output, as a fraction of full scale (bits 16 or 32 float).
pub fn peak(bytes: &[u8], float: bool, bits: u32) -> Option<f64> {
    match (float, bits) {
        (true, 32) => Some(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f64::from(f32::from_le_bytes(*c).abs()))
                .fold(0.0, f64::max),
        ),
        (false, 16) => Some(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| f64::from(i16::from_le_bytes(*c)).abs() / 32768.0)
                .fold(0.0, f64::max),
        ),
        (false, 24) => Some(
            bytes
                .as_chunks::<3>()
                .0
                .iter()
                .map(|c| {
                    f64::from(i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8).abs() / 8_388_608.0
                })
                .fold(0.0, f64::max),
        ),
        (false, 32) => Some(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f64::from(i32::from_le_bytes(*c)).abs() / 2_147_483_648.0)
                .fold(0.0, f64::max),
        ),
        _ => None,
    }
}

#[cfg(all(windows, feature = "debug-probes"))]
pub use mf::bale_gpu_dts_probe;

#[cfg(all(windows, feature = "debug-probes"))]
mod mf {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use windows::Win32::Media::MediaFoundation::{
        IMFActivate, IMFAttributes, IMFMediaType, IMFSample, IMFTransform,
        MF_E_TRANSFORM_NEED_MORE_INPUT, MF_E_TRANSFORM_STREAM_CHANGE,
        MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT,
        MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
        MF_TRANSFORM_FLAGS_Attribute, MF_VERSION, MFAudioFormat_DTS, MFAudioFormat_DTS_HD,
        MFAudioFormat_DTS_LBR, MFAudioFormat_DTS_RAW, MFAudioFormat_DTS_UHD,
        MFAudioFormat_DTS_UHDY, MFAudioFormat_DTS_XLL, MFAudioFormat_Float, MFCreateMediaType,
        MFCreateMemoryBuffer, MFCreateSample, MFMediaType_Audio, MFSTARTUP_FULL, MFShutdown,
        MFStartup, MFT_CATEGORY_AUDIO_DECODER, MFT_ENUM_FLAG_ALL, MFT_FRIENDLY_NAME_Attribute,
        MFT_INPUT_TYPES_Attributes, MFT_MESSAGE_COMMAND_DRAIN, MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
        MFT_MESSAGE_NOTIFY_END_OF_STREAM, MFT_MESSAGE_NOTIFY_START_OF_STREAM,
        MFT_OUTPUT_DATA_BUFFER, MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES,
        MFT_OUTPUT_STREAM_PROVIDES_SAMPLES, MFT_REGISTER_TYPE_INFO, MFTEnumEx,
    };
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::core::{GUID, PWSTR};

    use super::{MAX_FRAMES, decode_verdict, mft_flags_text, peak, split_frames, subtype_text};
    use crate::audio_probe::hresult_text;
    use crate::audio_probe::wasapi::{Failed, Mta};

    /// The DTS subtypes asked for, in order.
    const DTS_SUBTYPES: [(GUID, &str); 7] = [
        (MFAudioFormat_DTS, "MFAudioFormat_DTS"),
        (MFAudioFormat_DTS_RAW, "MFAudioFormat_DTS_RAW"),
        (MFAudioFormat_DTS_HD, "MFAudioFormat_DTS_HD"),
        (MFAudioFormat_DTS_XLL, "MFAudioFormat_DTS_XLL"),
        (MFAudioFormat_DTS_LBR, "MFAudioFormat_DTS_LBR"),
        (MFAudioFormat_DTS_UHD, "MFAudioFormat_DTS_UHD"),
        (MFAudioFormat_DTS_UHDY, "MFAudioFormat_DTS_UHDY"),
    ];

    /// Debug DTS decoder probe (DEBUG_SERVER `GET /dts-probe`): see the module documentation. Writes the
    /// plain-text report as UTF-8 into `report` and returns the bytes written (a longer report is cut at a
    /// character boundary). Blocks the calling thread, which must be an MTA thread and never the UI thread.
    ///
    /// `dts_core` is a raw DTS core stream (`len` bytes), or null/0 to skip the decode step.
    ///
    /// # Safety
    /// `dts_core` must be null or point to `len` readable bytes; `report` must point to `report_capacity`
    /// writable bytes.
    #[cfg(feature = "debug-probes")]
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn bale_gpu_dts_probe(
        dts_core: *const u8,
        len: u32,
        report: *mut u8,
        report_capacity: u32,
    ) -> u32 {
        if report.is_null() {
            return 0;
        }
        // SAFETY: the caller guarantees `len` readable bytes (or null).
        let data = unsafe { crate::borrowed_bytes(dts_core, len) };
        let text = catch_unwind(AssertUnwindSafe(|| run(data)))
            .unwrap_or_else(|_| "DTS probe: panicked\n".to_owned());
        // SAFETY: the caller guarantees `report_capacity` writable bytes.
        unsafe { crate::write_report(&text, report, report_capacity) }
    }

    fn hr_of(error: &windows::core::Error) -> String {
        hresult_text(error.code().0)
    }

    fn run(data: &[u8]) -> String {
        let mut out = String::from(
            "DTS probe: Media Foundation audio decoders (MFTEnumEx) and a DTS core decode\n",
        );
        let _mta = match Mta::join() {
            Ok(mta) => mta,
            Err(Failed(step, hr)) => {
                let _ = writeln!(out, "Error: {} at {step}", hresult_text(hr));
                return out;
            }
        };
        // SAFETY: balanced by MFShutdown below once every MF object of `probe` is released.
        if let Err(error) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) } {
            let _ = writeln!(out, "Error: {} at MFStartup", hr_of(&error));
            return out;
        }
        probe(&mut out, data);
        // SAFETY: balances the MFStartup above; `probe` released everything it created.
        if let Err(error) = unsafe { MFShutdown() } {
            let _ = writeln!(out, "MFShutdown: {}", hr_of(&error));
        }
        out
    }

    /// `MFTEnumEx` over audio decoders, optionally filtered on an input subtype.
    fn enumerate(input: Option<GUID>) -> windows::core::Result<Vec<IMFActivate>> {
        let filter = input.map(|subtype| MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Audio,
            guidSubtype: subtype,
        });
        let mut array: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        // SAFETY: out-pointers are valid; the array is taken and freed below.
        unsafe {
            MFTEnumEx(
                MFT_CATEGORY_AUDIO_DECODER,
                MFT_ENUM_FLAG_ALL,
                filter.as_ref().map(|f| f as *const _),
                None,
                &mut array,
                &mut count,
            )?;
        }
        let mut list = Vec::new();
        if !array.is_null() {
            for index in 0..count as usize {
                // SAFETY: MFTEnumEx returned `count` entries; each is read (moved out) exactly once.
                if let Some(activate) = unsafe { std::ptr::read(array.add(index)) } {
                    list.push(activate);
                }
            }
            // SAFETY: the array came from CoTaskMemAlloc; its entries were moved out above.
            unsafe { CoTaskMemFree(Some(array as *const _)) };
        }
        Ok(list)
    }

    fn friendly_name(attributes: &IMFAttributes) -> String {
        let mut text = PWSTR::null();
        let mut length = 0u32;
        // SAFETY: valid out-pointers; the string is freed below.
        match unsafe {
            attributes.GetAllocatedString(&MFT_FRIENDLY_NAME_Attribute, &mut text, &mut length)
        } {
            Ok(()) => {
                // SAFETY: GetAllocatedString returned a NUL-terminated string.
                let name =
                    unsafe { text.to_string() }.unwrap_or_else(|_| "(unreadable name)".to_owned());
                // SAFETY: allocated by GetAllocatedString with CoTaskMemAlloc.
                unsafe { CoTaskMemFree(Some(text.0 as *const _)) };
                name
            }
            Err(error) => format!("(no friendly name: {})", hr_of(&error)),
        }
    }

    fn flags(attributes: &IMFAttributes) -> String {
        // SAFETY: plain attribute read.
        match unsafe { attributes.GetUINT32(&MF_TRANSFORM_FLAGS_Attribute) } {
            Ok(value) => mft_flags_text(value),
            Err(error) => format!("(no flags: {})", hr_of(&error)),
        }
    }

    fn input_types(attributes: &IMFAttributes) -> Result<Vec<u128>, String> {
        // SAFETY: plain attribute reads into a buffer of the reported size.
        let size = unsafe { attributes.GetBlobSize(&MFT_INPUT_TYPES_Attributes) }
            .map_err(|e| hr_of(&e))?;
        let mut blob = vec![0u8; size as usize];
        // SAFETY: `blob` was sized from GetBlobSize just above, so GetBlob writes at most its length; `attributes` is a
        // live borrowed interface.
        unsafe { attributes.GetBlob(&MFT_INPUT_TYPES_Attributes, &mut blob, None) }
            .map_err(|e| hr_of(&e))?;
        // Each entry is MFT_REGISTER_TYPE_INFO: major type GUID, then subtype GUID (16 bytes each).
        Ok(blob
            .as_chunks::<32>()
            .0
            .iter()
            .map(|entry| guid_from_le(&entry[16..32]).to_u128())
            .collect())
    }

    fn guid_from_le(b: &[u8]) -> GUID {
        GUID::from_values(
            u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            u16::from_le_bytes([b[4], b[5]]),
            u16::from_le_bytes([b[6], b[7]]),
            [b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]],
        )
    }

    fn probe(out: &mut String, data: &[u8]) {
        // a. DTS-filtered enumeration.
        out.push_str("\n== a. MFTEnumEx(MFT_CATEGORY_AUDIO_DECODER, MFT_ENUM_FLAG_ALL) per DTS input subtype ==\n");
        out.push_str("(all DTS subtype GUIDs come from the windows crate 0.62 / mfapi.h; none defined locally)\n");
        let mut dts_decoders: Vec<(String, GUID, IMFActivate)> = Vec::new();
        for (subtype, name) in DTS_SUBTYPES {
            match enumerate(Some(subtype)) {
                Ok(list) => {
                    let _ = writeln!(out, "{name}: {} decoder(s)", list.len());
                    for activate in list {
                        let label = friendly_name(&activate);
                        let _ = writeln!(out, "  - {label}, flags {}", flags(&activate));
                        dts_decoders.push((label, subtype, activate));
                    }
                }
                Err(error) => {
                    let _ = writeln!(out, "{name}: MFTEnumEx failed {}", hr_of(&error));
                }
            }
        }

        // b. Every audio decoder.
        out.push_str("\n== b. All audio decoders (no filter) ==\n");
        match enumerate(None) {
            Ok(list) => {
                let _ = writeln!(out, "{} decoder(s)", list.len());
                for activate in &list {
                    let _ = writeln!(
                        out,
                        "- {}, flags {}",
                        friendly_name(activate),
                        flags(activate)
                    );
                    match input_types(activate) {
                        Ok(types) => {
                            let names: Vec<String> =
                                types.iter().map(|g| subtype_text(*g)).collect();
                            let _ = writeln!(
                                out,
                                "    inputs: {}",
                                if names.is_empty() {
                                    "(none)".to_owned()
                                } else {
                                    names.join(", ")
                                }
                            );
                        }
                        Err(hr) => {
                            let _ = writeln!(
                                out,
                                "    inputs: (MFT_INPUT_TYPES_Attributes unreadable: {hr})"
                            );
                        }
                    }
                }
            }
            Err(error) => {
                let _ = writeln!(out, "MFTEnumEx failed {}", hr_of(&error));
            }
        }

        // c. Decode through each DTS decoder found.
        out.push_str("\n== c. DTS decode ==\n");
        let frames = split_frames(data);
        let _ = writeln!(
            out,
            "input: {} bytes, {} DTS core frame(s) found by sync word",
            data.len(),
            frames.len()
        );
        if dts_decoders.is_empty() {
            out.push_str("no DTS decoder MFT registered: nothing to decode\n");
        }
        for (label, subtype, activate) in &dts_decoders {
            let _ = writeln!(
                out,
                "\n-- {label} (enumerated for {}) --",
                subtype_text(subtype.to_u128())
            );
            decode(out, activate, *subtype, &frames);
            // SAFETY: plain COM call; ends the object ActivateObject created.
            if let Err(error) = unsafe { activate.ShutdownObject() } {
                let _ = writeln!(out, "ShutdownObject: {}", hr_of(&error));
            }
        }
        out.push_str("\nSummary: ");
        if dts_decoders.is_empty() {
            out.push_str("no DTS decoder MFT\n");
        } else {
            let _ = writeln!(
                out,
                "{} DTS decoder registration(s); see the decode lines above",
                dts_decoders.len()
            );
        }
    }

    fn dts_input_type(subtype: GUID, with_channels: bool) -> windows::core::Result<IMFMediaType> {
        // SAFETY: plain MF calls on a new media type.
        unsafe {
            let media_type = MFCreateMediaType()?;
            media_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            media_type.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
            media_type.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
            if with_channels {
                media_type.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 6)?;
            }
            Ok(media_type)
        }
    }

    struct OutFormat {
        subtype: GUID,
        bits: u32,
        block: u32,
    }

    fn describe(media_type: &IMFMediaType) -> (String, OutFormat) {
        // SAFETY: plain attribute reads.
        unsafe {
            let subtype = media_type.GetGUID(&MF_MT_SUBTYPE).unwrap_or_default();
            let channels = media_type.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0);
            let rate = media_type
                .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
                .unwrap_or(0);
            let bits = media_type
                .GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)
                .unwrap_or(0);
            let block = media_type
                .GetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT)
                .unwrap_or(0);
            let bytes = media_type
                .GetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND)
                .unwrap_or(0);
            (
                format!(
                    "{} {channels} ch {rate} Hz {bits} bit, block {block}, {bytes} B/s",
                    subtype_text(subtype.to_u128())
                ),
                OutFormat {
                    subtype,
                    bits,
                    block,
                },
            )
        }
    }

    fn decode(out: &mut String, activate: &IMFActivate, subtype: GUID, frames: &[&[u8]]) {
        // SAFETY: plain COM activation.
        let transform: IMFTransform = match unsafe { activate.ActivateObject() } {
            Ok(transform) => {
                out.push_str("ActivateObject: S_OK\n");
                transform
            }
            Err(error) => {
                let _ = writeln!(out, "ActivateObject: {}", hr_of(&error));
                return;
            }
        };
        let mut accepted = false;
        for with_channels in [true, false] {
            let label = if with_channels {
                "DTS 6 ch 48 kHz"
            } else {
                "DTS 48 kHz (no channel count)"
            };
            let result = dts_input_type(subtype, with_channels)
                // SAFETY: plain COM call.
                .and_then(|media_type| unsafe { transform.SetInputType(0, &media_type, 0) });
            match result {
                Ok(()) => {
                    let _ = writeln!(out, "SetInputType {label}: S_OK");
                    accepted = true;
                    break;
                }
                Err(error) => {
                    let _ = writeln!(out, "SetInputType {label}: {}", hr_of(&error));
                }
            }
        }
        if !accepted {
            return;
        }
        let mut chosen: Option<(IMFMediaType, OutFormat)> = None;
        for index in 0..32 {
            // SAFETY: plain COM call.
            match unsafe { transform.GetOutputAvailableType(0, index) } {
                Ok(media_type) => {
                    let (text, format) = describe(&media_type);
                    let _ = writeln!(out, "output type {index}: {text}");
                    if chosen.is_none() {
                        chosen = Some((media_type, format));
                    }
                }
                Err(error) => {
                    let _ = writeln!(out, "GetOutputAvailableType {index}: {}", hr_of(&error));
                    break;
                }
            }
        }
        let Some((output_type, mut format)) = chosen else {
            return;
        };
        // SAFETY: plain COM call.
        match unsafe { transform.SetOutputType(0, &output_type, 0) } {
            Ok(()) => out.push_str("SetOutputType (type 0): S_OK\n"),
            Err(error) => {
                let _ = writeln!(out, "SetOutputType (type 0): {}", hr_of(&error));
                return;
            }
        }
        if frames.is_empty() {
            out.push_str("no DTS frames to push (no core file given or no sync word)\n");
            return;
        }
        for message in [
            MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
            MFT_MESSAGE_NOTIFY_START_OF_STREAM,
        ] {
            // SAFETY: plain COM call.
            if let Err(error) = unsafe { transform.ProcessMessage(message, 0) } {
                let _ = writeln!(out, "ProcessMessage {}: {}", message.0, hr_of(&error));
            }
        }
        // SAFETY: plain COM call.
        let info = match unsafe { transform.GetOutputStreamInfo(0) } {
            Ok(info) => {
                let _ = writeln!(
                    out,
                    "GetOutputStreamInfo: flags 0x{:X}, cbSize {}",
                    info.dwFlags, info.cbSize
                );
                info
            }
            Err(error) => {
                let _ = writeln!(out, "GetOutputStreamInfo: {}", hr_of(&error));
                return;
            }
        };
        let provides = info.dwFlags
            & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0)
                as u32
            != 0;
        let out_size = info.cbSize.max(256 * 1024);

        let mut stats = Stats::default();
        let frame_count = frames.len().min(MAX_FRAMES);
        for (index, frame) in frames.iter().take(frame_count).enumerate() {
            let input = match make_sample(frame, index as i64 * 106_667) {
                Ok(sample) => sample,
                Err(error) => {
                    let _ = writeln!(out, "frame {index}: sample creation {}", hr_of(&error));
                    return;
                }
            };
            // SAFETY: plain COM call.
            let hr = unsafe { transform.ProcessInput(0, &input, 0) };
            let hr_text = hr.as_ref().map_or_else(hr_of, |()| "S_OK".to_owned());
            *stats.input.entry(hr_text.clone()).or_default() += 1;
            if index < 5 {
                let _ = writeln!(
                    out,
                    "frame {index}: {} bytes, ProcessInput {hr_text}",
                    frame.len()
                );
            }
            drain(
                out,
                &transform,
                provides,
                out_size,
                &mut format,
                &mut stats,
                index < 5,
            );
        }
        // SAFETY: plain COM calls.
        unsafe {
            let _ = transform.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            let _ = transform.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0);
        }
        drain(
            out,
            &transform,
            provides,
            out_size,
            &mut format,
            &mut stats,
            true,
        );
        let _ = writeln!(out, "pushed {frame_count} frame(s) (of {})", frames.len());
        for (hr, count) in &stats.input {
            let _ = writeln!(out, "  ProcessInput {hr}: {count}");
        }
        for (hr, count) in &stats.output {
            let _ = writeln!(out, "  ProcessOutput {hr}: {count}");
        }
        let pcm_frames = if format.block > 0 {
            stats.bytes / u64::from(format.block)
        } else {
            0
        };
        let _ = writeln!(
            out,
            "output: {} sample(s), {} bytes, {pcm_frames} PCM frame(s), peak {}",
            stats.samples,
            stats.bytes,
            stats
                .peak
                .map_or_else(|| "n/a".to_owned(), |p| format!("{p:.4}"))
        );
        let _ = writeln!(
            out,
            "DECODE RESULT: {}",
            decode_verdict(format.subtype.to_u128(), stats.bytes)
        );
    }

    #[derive(Default)]
    struct Stats {
        input: BTreeMap<String, u32>,
        output: BTreeMap<String, u32>,
        samples: u64,
        bytes: u64,
        peak: Option<f64>,
    }

    fn make_sample(bytes: &[u8], time: i64) -> windows::core::Result<IMFSample> {
        // SAFETY: plain MF calls; the locked buffer holds at least `bytes.len()` bytes.
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
            let mut data = std::ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(106_667)?;
            Ok(sample)
        }
    }

    fn drain(
        out: &mut String,
        transform: &IMFTransform,
        provides: bool,
        out_size: u32,
        format: &mut OutFormat,
        stats: &mut Stats,
        verbose: bool,
    ) {
        for _ in 0..64 {
            let sample = if provides {
                None
            } else {
                // SAFETY: plain MF calls.
                match unsafe {
                    MFCreateMemoryBuffer(out_size)
                        .and_then(|b| MFCreateSample().and_then(|s| s.AddBuffer(&b).map(|()| s)))
                } {
                    Ok(sample) => Some(sample),
                    Err(error) => {
                        let _ = writeln!(out, "output sample creation {}", hr_of(&error));
                        return;
                    }
                }
            };
            let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
                dwStreamID: 0,
                pSample: std::mem::ManuallyDrop::new(sample),
                dwStatus: 0,
                pEvents: std::mem::ManuallyDrop::new(None),
            }];
            let mut status = 0u32;
            // SAFETY: one output buffer for stream 0; its sample and events are taken (and released) below.
            let result = unsafe { transform.ProcessOutput(0, &mut buffers, &mut status) };
            // SAFETY: each ManuallyDrop field is taken exactly once.
            let produced = unsafe { std::mem::ManuallyDrop::take(&mut buffers[0].pSample) };
            // SAFETY: pEvents was set to ManuallyDrop::new(None) above, ProcessOutput may replace it, and it is taken
            // exactly once here so its reference is released.
            drop(unsafe { std::mem::ManuallyDrop::take(&mut buffers[0].pEvents) });
            match result {
                Ok(()) => {
                    *stats.output.entry("S_OK".to_owned()).or_default() += 1;
                    if let Some(sample) = produced {
                        record(out, &sample, format, stats, verbose);
                    }
                }
                Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => {
                    *stats.output.entry(hr_of(&error)).or_default() += 1;
                    return;
                }
                Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    *stats.output.entry(hr_of(&error)).or_default() += 1;
                    // SAFETY: plain COM calls.
                    match unsafe { transform.GetOutputAvailableType(0, 0) } {
                        Ok(media_type) => {
                            let (text, new_format) = describe(&media_type);
                            // SAFETY: `media_type` is the live type GetOutputAvailableType just returned, and the
                            // transform is owned by this probe.
                            let set = unsafe { transform.SetOutputType(0, &media_type, 0) };
                            let _ = writeln!(
                                out,
                                "stream change: new output {text}, SetOutputType {}",
                                set.as_ref().map_or_else(hr_of, |()| "S_OK".to_owned())
                            );
                            *format = new_format;
                            if set.is_err() {
                                return;
                            }
                        }
                        Err(error) => {
                            let _ = writeln!(
                                out,
                                "stream change: GetOutputAvailableType {}",
                                hr_of(&error)
                            );
                            return;
                        }
                    }
                }
                Err(error) => {
                    let text = hr_of(&error);
                    let first = !stats.output.contains_key(&text);
                    *stats.output.entry(text.clone()).or_default() += 1;
                    if verbose || first {
                        let _ = writeln!(out, "ProcessOutput: {text}");
                    }
                    return;
                }
            }
        }
    }

    fn record(
        out: &mut String,
        sample: &IMFSample,
        format: &OutFormat,
        stats: &mut Stats,
        verbose: bool,
    ) {
        // SAFETY: plain MF calls; the locked range is `length` bytes.
        let bytes = unsafe {
            let Ok(buffer) = sample.ConvertToContiguousBuffer() else {
                return;
            };
            let mut data = std::ptr::null_mut();
            let mut length = 0u32;
            if buffer.Lock(&mut data, None, Some(&mut length)).is_err() {
                return;
            }
            let copy = std::slice::from_raw_parts(data, length as usize).to_vec();
            let _ = buffer.Unlock();
            copy
        };
        stats.samples += 1;
        stats.bytes += bytes.len() as u64;
        let float = format.subtype == MFAudioFormat_Float;
        if let Some(value) = peak(&bytes, float, format.bits) {
            stats.peak = Some(stats.peak.map_or(value, |p| p.max(value)));
        }
        if verbose {
            let _ = writeln!(out, "  ProcessOutput: sample {} bytes", bytes.len());
        }
    }
}

/// The export's C declaration (include/bale_dts_probe.h) matches the Rust signature.
#[cfg(all(windows, feature = "debug-probes"))]
const _: unsafe extern "C" fn(*const u8, u32, *mut u8, u32) -> u32 = bale_gpu_dts_probe;

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(size: usize) -> Vec<u8> {
        let mut f = vec![0u8; size];
        f[..4].copy_from_slice(&DTS_SYNC);
        let fsize = size - 1;
        f[5] = ((fsize >> 12) & 0x03) as u8;
        f[6] = ((fsize >> 4) & 0xFF) as u8;
        f[7] = ((fsize & 0x0F) << 4) as u8;
        f
    }

    #[test]
    fn splits_on_sync_and_header_size() {
        let mut stream = vec![1, 2, 3];
        let mut first = frame(2012);
        first[100..104].copy_from_slice(&DTS_SYNC); // a sync pattern in the payload is not a frame start
        stream.extend_from_slice(&first);
        stream.extend_from_slice(&frame(1006));
        let frames = split_frames(&stream);
        assert_eq!(
            frames.iter().map(|f| f.len()).collect::<Vec<_>>(),
            [2012, 1006]
        );
        assert_eq!(core_frame_size(frames[0]), Some(2012));
    }

    #[test]
    fn falls_back_to_scanning_and_handles_empty() {
        assert!(split_frames(&[0; 32]).is_empty());
        let mut stream = frame(64);
        stream[5..8].fill(0); // wrong size in the header
        stream.extend_from_slice(&frame(64));
        assert_eq!(split_frames(&stream).len(), 2);
    }

    #[test]
    fn names_and_flags() {
        assert_eq!(
            subtype_name(0x00000008_0000_0010_8000_00aa00389b71),
            Some("MFAudioFormat_DTS")
        );
        assert_eq!(
            guid_text(0x00000008_0000_0010_8000_00aa00389b71),
            "{00000008-0000-0010-8000-00AA00389B71}"
        );
        assert_eq!(mft_flags_text(0x11), "0x11 (SYNCMFT|LOCALMFT)");
        assert_eq!(mft_flags_text(0x100), "0x100 (0x100)");
    }

    #[test]
    fn verdict_follows_the_output_subtype() {
        assert_eq!(
            decode_verdict(0x00000001_0000_0010_8000_00aa00389b71, 10),
            "PCM produced"
        );
        assert_eq!(
            decode_verdict(0x00000003_0000_0010_8000_00aa00389b71, 10),
            "PCM produced"
        );
        assert_eq!(
            decode_verdict(0x0000000b_0cea_0010_8000_00aa00389b71, 10),
            "no PCM (output is KSDATAFORMAT_SUBTYPE_IEC61937_DTS_HD: an IEC 61937 bitstream for passthrough, \
             not decoded audio)"
        );
        assert!(
            decode_verdict(0x00000008_0000_0010_8000_00aa00389b71, 10)
                .starts_with("no PCM (output is MFAudioFormat_DTS")
        );
        assert_eq!(
            decode_verdict(0x00000001_0000_0010_8000_00aa00389b71, 0),
            "no PCM produced"
        );
    }

    #[test]
    fn peaks() {
        assert_eq!(peak(&i16::MIN.to_le_bytes(), false, 16), Some(1.0));
        assert_eq!(peak(&0.5f32.to_le_bytes(), true, 32), Some(0.5));
        assert_eq!(peak(&[0, 0, 0x40], false, 24), Some(0.5));
        assert_eq!(peak(&[], false, 8), None);
    }
}
