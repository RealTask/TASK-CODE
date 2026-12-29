//! Terminal UI: state, key handling, themes and animated widgets.

pub mod anim;
pub mod app;
pub mod events;
pub mod theme;
pub mod ui;

pub use app::{App, EntryKind, StatusInfo};
pub use events::{map_key, Event, UiAction};
pub use theme::ThemeKind;
pub use ui::draw;
