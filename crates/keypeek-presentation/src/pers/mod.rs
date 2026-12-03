//! KeyPeek-Pers additions. Kept in their own module so upstream files change as little as possible.

#[cfg(not(target_arch = "wasm32"))]
pub mod startup;
#[cfg(not(target_arch = "wasm32"))]
pub mod virtual_panel;
