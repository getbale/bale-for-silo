//! A film's settings (bale-core's `film_opening`) in FFmpegInteropX's own words.

use bale_core::ffmpeginteropx_bindings::{HdrSupport, MediaSourceConfig, VideoDecoderMode};
use bale_core::film_opening::{DecoderMode, MediaOptions, Settings};
use windows::Foundation::{PropertyValue, TimeSpan};
use windows_core::{HSTRING, Result};

/// `options`: the settings' own and what only the mount knew.
pub fn of(settings: &Settings, options: &MediaOptions) -> Result<MediaSourceConfig> {
    let config = MediaSourceConfig::new()?;
    config
        .Audio()?
        .SetSystemDecoderAAC(settings.windows_decodes_aac)?;
    config.Audio()?.SetSystemDecoderMP3(true)?;
    config.Subtitles()?.SetAutoSelectForcedSubtitles(false)?;
    set_video(&config, settings)?;
    set_reading(&config, settings)?;
    let names = config.FFmpegOptions()?;
    for (name, value) in options.iter() {
        let value = PropertyValue::CreateString(&HSTRING::from(value))?;
        names.Insert(&HSTRING::from(name), &value)?;
    }
    Ok(config)
}

fn set_video(config: &MediaSourceConfig, settings: &Settings) -> Result<()> {
    let video = config.Video()?;
    video.SetVideoDecoderMode(match settings.decoder {
        DecoderMode::Automatic => VideoDecoderMode::Automatic,
        DecoderMode::System => VideoDecoderMode::ForceSystemDecoder,
        DecoderMode::Software => VideoDecoderMode::ForceFFmpegSoftwareDecoder,
    })?;
    if let Some(is_on) = settings.hdr {
        video.SetHdrSupport(if is_on {
            HdrSupport::Enabled
        } else {
            HdrSupport::Disabled
        })?;
    }
    if let Some(threads) = settings.decoder_threads {
        video.SetMaxDecoderThreads(threads)?;
    }
    Ok(())
}

fn set_reading(config: &MediaSourceConfig, settings: &Settings) -> Result<()> {
    const SECOND: i64 = 10_000_000;
    let general = config.General()?;
    general.SetFastSeek(settings.fast_seek)?;
    if !settings.auto_extend_duration {
        general.SetAutoExtendDuration(false)?;
    }
    if let Some(ahead) = settings.read_ahead {
        general.SetReadAheadBufferEnabled(ahead.enabled)?;
        if ahead.enabled {
            general.SetReadAheadBufferSize(ahead.bytes)?;
            general.SetReadAheadBufferDuration(TimeSpan {
                Duration: ahead.seconds * SECOND,
            })?;
        }
    }
    if let Some(size) = settings.read_size {
        general.SetFileStreamReadSize(size)?;
    }
    Ok(())
}
