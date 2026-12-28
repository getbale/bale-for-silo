//! The window that all of Bale is in, as far as it can be told without Windows: what it asks the host for ([`host`]), who has
//! the focus and the keys ([`focus`], [`keys`]), and the gradient behind the pages ([`gradient`]).
//! native/bale-native/src/app_abi/window.rs has its places and draws them.

pub mod focus;
pub mod gradient;
pub mod host;
pub mod keys;
