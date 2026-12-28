//! The picture's format in Windows' own terms, for the debug server (`bale_app::film_measures::media_type`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bale_app::film_measures::media_type::{Format, Value};
use windows::Foundation::{IPropertyValue, PropertyType, TypedEventHandler};
use windows::Media::Core::{
    MediaStreamSource, MediaStreamSourceSampleRequestedEventArgs, VideoStreamDescriptor,
};
use windows::Media::MediaProperties::VideoEncodingProperties;
use windows_core::{Array, GUID, IInspectable, Interface, Ref, Result};

use super::parts::{FilmParts, refused};
use super::shared::{Shared, lock};

fn read(format: &VideoEncodingProperties) -> Result<Format> {
    let mut properties = Vec::new();
    for property in format.Properties()? {
        properties.push((guid(property.Key()?), value(&property.Value()?)?));
    }
    Ok(Format {
        subtype: format.Subtype()?.to_string_lossy(),
        width: format.Width()?,
        height: format.Height()?,
        properties,
    })
}

fn guid(guid: GUID) -> String {
    format!("{guid:?}").to_ascii_lowercase()
}

fn value(value: &IInspectable) -> Result<Value> {
    let value: IPropertyValue = value.cast()?;
    Ok(match value.Type()? {
        PropertyType::UInt32 => Value::Uint32(value.GetUInt32()?),
        PropertyType::UInt64 => Value::Uint64(value.GetUInt64()?),
        PropertyType::Double => Value::Double(value.GetDouble()?),
        PropertyType::Guid => Value::Guid(guid(value.GetGuid()?)),
        PropertyType::String => Value::Text(value.GetString()?.to_string_lossy()),
        PropertyType::UInt8Array => {
            let mut bytes = Array::new();
            value.GetUInt8Array(&mut bytes)?;
            Value::Blob(bytes.to_vec())
        }
        other => Value::Other(other.0),
    })
}

/// Waits for the first request for a picture: only that names the format the source really has. It leaves the sample alone.
pub struct FormatWatch {
    source: MediaStreamSource,
    requested: i64,
    is_done: Arc<AtomicBool>,
}

impl FormatWatch {
    fn new(film: &Arc<Shared>, source: &MediaStreamSource) -> Result<Self> {
        let is_done = Arc::new(AtomicBool::new(false));
        let (film, done) = (Arc::downgrade(film), Arc::clone(&is_done));
        let requested =
            move |_: Ref<MediaStreamSource>,
                  args: Ref<MediaStreamSourceSampleRequestedEventArgs>| {
                if done.load(Ordering::Acquire) {
                    return Ok(());
                }
                let descriptor = args.ok()?.Request()?.StreamDescriptor()?;
                let Ok(video) = descriptor.cast::<VideoStreamDescriptor>() else {
                    return Ok(());
                };
                done.store(true, Ordering::Release);
                let format = video.EncodingProperties().and_then(|format| read(&format));
                if let (Ok(format), Some(film)) = (format, film.upgrade()) {
                    lock(&film.found).probes.sample_format = Some(format);
                }
                Ok(())
            };
        Ok(Self {
            requested: source.SampleRequested(&TypedEventHandler::new(requested))?,
            source: source.clone(),
            is_done,
        })
    }

    pub fn is_done(&self) -> bool {
        self.is_done.load(Ordering::Acquire)
    }
}

impl Drop for FormatWatch {
    fn drop(&mut self) {
        let _ = self.source.RemoveSampleRequested(self.requested);
    }
}

impl FilmParts {
    /// Before the engine opens, which asks for the first sample.
    pub fn watch_format(&mut self) {
        let Some(samples) = &self.samples else { return };
        match FormatWatch::new(&self.film, samples) {
            Ok(watch) => self.format_watch = Some(watch),
            Err(error) => {
                let code = refused(error).hresult();
                self.film.log(&format!(
                    "player: video media type route=ffmpeg source=mss unavailable (0x{code:08X})"
                ));
            }
        }
    }

    /// The format of the item's own picture track, which the engine doesn't play.
    pub fn read_track_format(&self) {
        let track = || -> Result<Option<Format>> {
            let Some(item) = &self.item else {
                return Ok(None);
            };
            let tracks = item.VideoTracks()?;
            let index = tracks.SelectedIndex()?;
            match u32::try_from(index) {
                Ok(index) if index < tracks.Size()? => {
                    let format = tracks.GetAt(index)?.GetEncodingProperties()?;
                    read(&format).map(Some)
                }
                _ => Ok(None),
            }
        };
        if let Ok(Some(format)) = track() {
            lock(&self.film.found).probes.track_format = Some(format);
        }
    }
}
