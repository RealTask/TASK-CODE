//! Terminal UI: state, key handling, themes, Markdown rendering and widgets.

pub mod anim;
pub mod app;
pub mod events;
pub mod markdown;
pub mod provider;
pub mod theme;
pub mod ui;

pub use app::{App, ChatEntry, CommandItem, EntryKind, Overlay, StatusInfo, ToolStatus};
pub use events::{map_key, Event, UiAction};
pub use provider::{
    ProviderEntry, ProviderFormData, ProviderManager, ProviderScreen, ProviderTestState,
};
pub use theme::ThemeKind;
pub use ui::draw;
