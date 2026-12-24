use crate::toolset;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_TOOLS: usize = 128;

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum ProjectToolKind {
    #[default]
    Mcp,
    Builtin,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectTool {
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "is_mcp")]
    pub kind: ProjectToolKind,
}

fn enabled_by_default() -> bool {
    true
}

fn is_mcp(kind: &ProjectToolKind) -> bool {
    *kind == ProjectToolKind::Mcp
}

pub fn valid_tool_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((head, body)) = bytes.split_first() else {
        return false;
    };
    bytes.len() <= 64
        && (head.is_ascii_lowercase() || head.is_ascii_digit())
        && body.iter().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
        && !name.contains("..")
        && !name.ends_with('.')
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolPolicy {
    mcp: BTreeMap<String, bool>,
    builtins_off: BTreeSet<String>,
}

impl ToolPolicy {
    pub fn new(tools: &[ProjectTool]) -> Self {
        let mut policy = Self::default();
        for tool in tools {
            match tool.kind {
                ProjectToolKind::Mcp => {
                    policy.mcp.insert(tool.name.clone(), tool.enabled);
                }
                ProjectToolKind::Builtin if !tool.enabled => {
                    policy.builtins_off.insert(tool.name.clone());
                }
                ProjectToolKind::Builtin => {}
            }
        }
        policy
    }

    pub fn from_names<S: AsRef<str>>(
        mcp_on: impl IntoIterator<Item = S>,
        mcp_off: impl IntoIterator<Item = S>,
        builtins_off: impl IntoIterator<Item = S>,
    ) -> Self {
        let own = |name: S| name.as_ref().to_string();
        let mut mcp: BTreeMap<String, bool> = mcp_on.into_iter().map(|n| (own(n), true)).collect();
        mcp.extend(mcp_off.into_iter().map(|n| (own(n), false)));
        Self {
            mcp,
            builtins_off: builtins_off.into_iter().map(own).collect(),
        }
    }

    pub fn is_mcp_enabled(&self, name: &str, gated: bool) -> bool {
        self.mcp.get(name).copied().unwrap_or(!gated)
    }

    pub fn disable_mcp(&mut self, name: &str) {
        self.mcp.insert(name.to_string(), false);
    }

    pub fn is_builtin_enabled(&self, name: &str) -> bool {
        !self.builtins_off.contains(name)
    }

    pub fn enabled_mcp(&self) -> impl Iterator<Item = &str> + '_ {
        self.mcp
            .iter()
            .filter(|(_, on)| **on)
            .map(|(n, _)| n.as_str())
    }

    pub fn disabled_mcp(&self) -> impl Iterator<Item = &str> + '_ {
        self.mcp
            .iter()
            .filter(|(_, on)| !**on)
            .map(|(n, _)| n.as_str())
    }

    pub fn disabled_builtins(&self) -> impl Iterator<Item = &str> + '_ {
        self.builtins_off.iter().map(String::as_str)
    }

    pub fn blocks_builtin(&self, name: &str) -> bool {
        toolset::get(name).is_some_and(toolset::is_toggleable) && !self.is_builtin_enabled(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str, enabled: bool, kind: ProjectToolKind) -> ProjectTool {
        ProjectTool {
            name: name.into(),
            url: String::new(),
            enabled,
            kind,
        }
    }

    #[test]
    fn defaults_keep_global_mcp_and_builtins_on_and_gated_mcp_off() {
        let policy = ToolPolicy::default();
        assert!(policy.is_mcp_enabled("box", false));
        assert!(!policy.is_mcp_enabled("photocraft", true));
        assert!(policy.is_builtin_enabled("bash"));
    }

    #[test]
    fn listed_entries_override_the_defaults() {
        let policy = ToolPolicy::new(&[
            tool("box", false, ProjectToolKind::Mcp),
            tool("photocraft", true, ProjectToolKind::Mcp),
            tool("bash", false, ProjectToolKind::Builtin),
            tool("read", true, ProjectToolKind::Builtin),
        ]);
        assert!(!policy.is_mcp_enabled("box", false));
        assert!(policy.is_mcp_enabled("photocraft", true));
        assert!(!policy.is_builtin_enabled("bash"));
        assert!(policy.blocks_builtin("bash"));
        assert!(!policy.blocks_builtin("read"));
        assert_eq!(policy.enabled_mcp().collect::<Vec<_>>(), ["photocraft"]);
        assert_eq!(policy.disabled_mcp().collect::<Vec<_>>(), ["box"]);
        assert_eq!(policy.disabled_builtins().collect::<Vec<_>>(), ["bash"]);
    }

    #[test]
    fn a_non_toggleable_name_is_never_blocked() {
        let policy = ToolPolicy::from_names([], [], ["execute", "build", "compress"]);
        assert!(!policy.blocks_builtin("execute"));
        assert!(!policy.blocks_builtin("build"));
        assert!(!policy.blocks_builtin("compress"));
    }

    #[test]
    fn from_names_round_trips_the_child_argv_lists() {
        let policy = ToolPolicy::from_names(["a"], ["b"], ["bash"]);
        assert!(policy.is_mcp_enabled("a", true));
        assert!(!policy.is_mcp_enabled("b", false));
        assert!(policy.blocks_builtin("bash"));
    }

    #[test]
    fn disable_mcp_turns_a_server_off() {
        let mut policy = ToolPolicy::from_names(["figcraft"], [], []);
        assert!(policy.is_mcp_enabled("figcraft", true));
        policy.disable_mcp("figcraft");
        assert!(!policy.is_mcp_enabled("figcraft", true));
        assert_eq!(policy.enabled_mcp().count(), 0);
        assert_eq!(policy.disabled_mcp().collect::<Vec<_>>(), ["figcraft"]);
    }

    #[test]
    fn tool_names_follow_the_dotted_grammar() {
        for ok in ["plugin.saved-posts", "skill_search", "a", "0x", "a.b.c"] {
            assert!(valid_tool_name(ok), "{ok}");
        }
        for bad in ["", "-a", "_a", ".a", "a..b", "a.", "A", "a b", "a/b"] {
            assert!(!valid_tool_name(bad), "{bad}");
        }
        assert!(valid_tool_name(&"a".repeat(64)));
        assert!(!valid_tool_name(&"a".repeat(65)));
        assert_eq!(MAX_TOOLS, 128);
    }

    #[test]
    fn an_entry_without_kind_is_mcp_and_mcp_does_not_write_kind() {
        let old: ProjectTool = serde_json::from_str(r#"{"name":"box"}"#).unwrap();
        assert_eq!(old.kind, ProjectToolKind::Mcp);
        assert!(old.enabled);
        assert_eq!(
            serde_json::to_string(&old).unwrap(),
            r#"{"name":"box","url":"","enabled":true}"#
        );
        let builtin: ProjectTool =
            serde_json::from_str(r#"{"name":"bash","enabled":false,"kind":"builtin"}"#).unwrap();
        assert_eq!(builtin.kind, ProjectToolKind::Builtin);
    }
}
