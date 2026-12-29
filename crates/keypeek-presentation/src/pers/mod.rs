//! KeyPeek-Pers additions. Kept in their own module so upstream files change as little as possible.

#[cfg(not(target_arch = "wasm32"))]
pub mod hotkey;
#[cfg(not(target_arch = "wasm32"))]
pub mod ime;
#[cfg(not(target_arch = "wasm32"))]
pub mod indicators;
#[cfg(not(target_arch = "wasm32"))]
pub mod modifiers;
#[cfg(not(target_arch = "wasm32"))]
pub mod notice;
#[cfg(not(target_arch = "wasm32"))]
pub mod placement;
#[cfg(not(target_arch = "wasm32"))]
pub mod runtime;
#[cfg(not(target_arch = "wasm32"))]
pub mod settings;
#[cfg(not(target_arch = "wasm32"))]
pub mod settings_panel;
#[cfg(not(target_arch = "wasm32"))]
pub mod startup;
#[cfg(not(target_arch = "wasm32"))]
pub mod status;
#[cfg(not(target_arch = "wasm32"))]
pub mod virtual_panel;
#[cfg(not(target_arch = "wasm32"))]
pub mod visibility;
