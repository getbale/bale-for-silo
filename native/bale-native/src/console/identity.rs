//! What this console and the app are to a server.

use bale_core::client_identity::ClientIdentity;

use super::Console;

impl Console {
    /// Read anew each time: the owner can give the console another name. Err: Windows' or the store's code.
    pub fn identity(&self) -> Result<ClientIdentity, i32> {
        let facts = self.system.device()?;
        let id = self.system.device_id()?;
        // Only test builds have the debug server, and nobody gets one from the Store.
        Ok(ClientIdentity::of(
            &facts,
            id,
            cfg!(feature = "debug-probes"),
        ))
    }
}
