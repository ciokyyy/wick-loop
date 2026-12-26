#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
pub mod archive;
pub mod archive_db;
mod blocks;
pub mod coalesce;
pub mod data_root;
pub mod event_log;
pub mod plugin_secrets;
pub mod projects;
pub mod sessions;
pub mod tool_keys;

pub use archive::{ArchivalConfig, ArchivalError, ArchivalSweeper, SweepReport};
pub use coalesce::{CoalescedWriter, EventCoalescer};
pub use data_root::DataRoot;
pub use event_log::{session_event_lines, session_has_event_lines, EventLog};
pub use plugin_secrets::PluginSecretsStore;
pub use projects::{
    valid_tool_name, Project, ProjectKind, ProjectTool, ProjectToolKind, ProjectsStore, ToolPolicy,
    MAX_TOOLS,
};
pub use sessions::{SessionMeta, SessionState, SessionsStore};
