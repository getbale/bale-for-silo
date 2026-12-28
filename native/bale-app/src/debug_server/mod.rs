//! The debug server (docs/debug-tools.md, `scripts/bale-debug.sh`): what it is asked and what it says, without the sockets, the
//! window and the threads, which native/bale-native/src/debug_server has. Only in builds with the feature `debug-probes`.

pub mod history;
pub mod ids;
