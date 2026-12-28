//! What Windows says of the network.

use bale_core::connection_speed::Link;
use windows::Networking::Connectivity::{
    NetworkCostType, NetworkInformation, NetworkStatusChangedEventHandler,
};

pub fn connectivity() -> windows_core::Result<Vec<i32>> {
    let profiles = NetworkInformation::GetConnectionProfiles()?;
    let levels = profiles.into_iter();
    levels
        .map(|profile| Ok(profile.GetNetworkConnectivityLevel()?.0))
        .collect()
}

pub fn link() -> windows_core::Result<Option<Link>> {
    let Some(profile) = there(NetworkInformation::GetInternetConnectionProfile())? else {
        return Ok(None);
    };
    let cost = profile.GetConnectionCost()?;
    let adapter = there(profile.NetworkAdapter())?;
    Ok(Some(Link {
        is_limited: matches!(
            cost.NetworkCostType()?,
            NetworkCostType::Fixed | NetworkCostType::Variable
        ),
        is_roaming: cost.Roaming()?,
        is_over_limit: cost.OverDataLimit()?,
        is_wifi: profile.IsWlanConnectionProfile()?,
        is_cellular: profile.IsWwanConnectionProfile()?,
        adapter: adapter.map(|it| it.IanaInterfaceType()).transpose()?,
    }))
}

pub fn watch(changed: Box<dyn Fn() + Send + Sync>) -> windows_core::Result<()> {
    let handler = NetworkStatusChangedEventHandler::new(move |_| {
        changed();
        Ok(())
    });
    // It is watched until the app ends.
    NetworkInformation::NetworkStatusChanged(&handler).map(drop)
}

/// Windows gives nothing, without an error, where there is none.
fn there<T>(given: windows_core::Result<T>) -> windows_core::Result<Option<T>> {
    match given {
        Ok(it) => Ok(Some(it)),
        Err(error) if error.code().is_ok() => Ok(None),
        Err(error) => Err(error),
    }
}
