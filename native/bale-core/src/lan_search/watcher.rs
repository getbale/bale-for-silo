//! Browses with Windows' list of announced services. `DnssdServiceWatcher`, made for this, isn't supported on the Xbox.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher,
    DeviceWatcherStatus,
};
use windows::Foundation::{IPropertyValue, PropertyType, TypedEventHandler};
use windows_collections::IIterable;
use windows_core::{Array, HSTRING, Interface, Ref, Result};

use super::{Browse, Device, Hear, Heard};
use crate::windows_threads;

/// DNS-SD's own number, and the service of a Silo server.
const SERVICES: &str = r#"System.Devices.AepService.ProtocolId:={4526e8c1-8aac-4153-9b16-55e86ada0e54} AND System.Devices.Dnssd.Domain:="local" AND System.Devices.Dnssd.ServiceName:="_silo._tcp""#;

// Names and types: Microsoft's reference of the properties PKEY_Devices_Dnssd_*.
const ADDRESSES: &str = "System.Devices.IpAddress";
const PORT: &str = "System.Devices.Dnssd.PortNumber";
const TEXT: &str = "System.Devices.Dnssd.TextAttributes";

#[derive(Default)]
pub struct Watcher {
    watcher: Option<DeviceWatcher>,
}

impl Browse for Watcher {
    fn start(&mut self, hear: Hear) -> std::result::Result<(), String> {
        let watcher = browse(hear.into()).map_err(|error| reason(&error))?;
        // Kept also when it doesn't start: it is stopped before the next one either way.
        let started = self.watcher.insert(watcher).Start();
        started.map_err(|error| reason(&error))
    }

    fn stop(&mut self) -> std::result::Result<(), String> {
        let Some(watcher) = self.watcher.take() else {
            return Ok(());
        };
        let stop = || match watcher.Status()? {
            DeviceWatcherStatus::Started | DeviceWatcherStatus::EnumerationCompleted => {
                watcher.Stop()
            }
            _ => Ok(()),
        };
        stop().map_err(|error| reason(&error))
    }
}

/// Only the code: Windows' own text can name a device.
fn reason(error: &windows_core::Error) -> String {
    format!("hr=0x{:08X}", error.code().0)
}

/// What Windows reported so far: an update says only what changed.
type Known = Arc<Mutex<HashMap<String, DeviceInformation>>>;

fn browse(hear: Arc<dyn Fn(Heard) + Send + Sync>) -> Result<DeviceWatcher> {
    windows_threads::join()?;
    let wanted = [ADDRESSES, PORT, TEXT].map(HSTRING::from).to_vec();
    let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::from(SERVICES),
        &IIterable::from(wanted),
        DeviceInformationKind::AssociationEndpointService,
    )?;
    let known = Known::default();

    let (devices, tell) = (known.clone(), hear.clone());
    let added = move |_: Ref<DeviceWatcher>, info: Ref<DeviceInformation>| {
        let info = info.ok()?;
        lock(&devices).insert(info.Id()?.to_string_lossy(), info.clone());
        tell(Heard::Device(device(info)?));
        Ok(())
    };
    watcher.Added(&TypedEventHandler::new(added))?;

    let (devices, tell) = (known.clone(), hear.clone());
    let updated = move |_: Ref<DeviceWatcher>, update: Ref<DeviceInformationUpdate>| {
        let update = update.ok()?;
        let id = update.Id()?.to_string_lossy();
        let Some(info) = lock(&devices).get(&id).cloned() else {
            return Ok(());
        };
        info.Update(update)?;
        tell(Heard::Device(device(&info)?));
        Ok(())
    };
    watcher.Updated(&TypedEventHandler::new(updated))?;

    let (devices, tell) = (known, hear.clone());
    let removed = move |_: Ref<DeviceWatcher>, update: Ref<DeviceInformationUpdate>| {
        let id = update.ok()?.Id()?.to_string_lossy();
        lock(&devices).remove(&id);
        tell(Heard::Gone(id));
        Ok(())
    };
    watcher.Removed(&TypedEventHandler::new(removed))?;

    let tell = hear.clone();
    watcher.EnumerationCompleted(&TypedEventHandler::new(move |_, _| {
        tell(Heard::Enumerated);
        Ok(())
    }))?;

    // Also after `stop`, when nobody listens to this browse any more.
    let stopped = move |watcher: Ref<DeviceWatcher>, _: Ref<_>| {
        if watcher.ok()?.Status()? == DeviceWatcherStatus::Aborted {
            hear(Heard::Failed);
        }
        Ok(())
    };
    watcher.Stopped(&TypedEventHandler::new(stopped))?;
    Ok(watcher)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn device(info: &DeviceInformation) -> Result<Device> {
    // A property that isn't there fails, or is empty.
    let property = |name: &str| -> Option<IPropertyValue> {
        let value = info.Properties().ok()?.Lookup(&HSTRING::from(name)).ok()?;
        value.cast().ok()
    };
    Ok(Device {
        key: info.Id()?.to_string_lossy(),
        name: info.Name()?.to_string_lossy(),
        text: property(TEXT).and_then(|value| texts(&value)),
        addresses: property(ADDRESSES).and_then(|value| texts(&value)),
        port: property(PORT)
            .filter(|value| value.Type() == Ok(PropertyType::UInt16))
            .and_then(|value| value.GetUInt16().ok()),
    })
}

fn texts(value: &IPropertyValue) -> Option<Vec<String>> {
    if value.Type().ok()? != PropertyType::StringArray {
        return None;
    }
    let mut texts = Array::<HSTRING>::new();
    value.GetStringArray(&mut texts).ok()?;
    Some(texts.iter().map(HSTRING::to_string_lossy).collect())
}
