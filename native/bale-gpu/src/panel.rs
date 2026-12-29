//! The interface through which a subtitle overlay hands over its swap chain (windows.ui.xaml.media.dxinterop.h); the
//! `windows` crate no longer ships it. bale-native's film picture implements it. Call it on the UI thread.
#![allow(non_snake_case)]
use windows_core::{HRESULT, IUnknown, IUnknown_Vtbl, interface};

#[interface("F92F19D2-3ADE-45A6-A20C-F6F1EA90554B")]
pub unsafe trait ISwapChainPanelNative: IUnknown {
    pub unsafe fn SetSwapChain(&self, swap_chain: *mut core::ffi::c_void) -> HRESULT;
}
