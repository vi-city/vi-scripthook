//! RmlUi drawn over a window: documents written in RML and RCSS (RmlUi's HTML and CSS), laid out and drawn by
//! RmlUi on a DirectX 11 surface of this crate's own.
//!
//! [`Ui`] is RmlUi with its documents, drawing into memory or into a window made for it. [`InFrame`] is a `Ui`
//! laid over the frames its own process presents, as inside a game; [`Overlay`] is one shown in a window over
//! another program's.
#![cfg(windows)]

mod ffi;
mod in_frame;
mod overlay;
mod ui;
mod window;

pub use in_frame::{InFrame, InFrameError};
pub use overlay::{Overlay, OverlayError};
pub use ui::{Device, Document, Error, Size, Ui};
pub use window::WindowHandle;
