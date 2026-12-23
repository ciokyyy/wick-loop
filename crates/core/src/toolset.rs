//! The one catalogue of tools: every name, schema, prompt id, caller roles and availability need in
//! a single table.
//!
//! `tools` renders the MCP declarations from it, `proxy` renders its four engine tools from it and
//! reads the allowlist and category from it, so a new tool is one row here plus its implementation.
//! The Google wire dialect (uppercase `"type"`) is a wire concern and stays in `crates/proxy`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Mcp,
    Bridge,
    Proxy,
    Internal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Role {
    Elephant = 0,
    Reviewer = 1,
    Scout = 2,
    Worker = 3,
    Goldfish = 4,
}

impl Role {
    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Session,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParamSpec {
    pub name: &'static str,
    pub required: bool,
    pub kw_only: bool,
    pub default: Option<&'static str>,
}

pub struct Entry {
    pub name: &'static str,
    pub surface: Surface,
    /// Prompt Store id; empty for `Surface::Internal`.
    pub prompt: &'static str,
    /// JSON Schema text; non-empty only for `Surface::Mcp` and `Surface::Proxy`.
    pub schema: &'static str,
    pub roles: u8,
    pub needs: &'static [Need],
    pub params: &'static [ParamSpec],
    pub returns: &'static str,
    pub data_fields: &'static [&'static str],
    pub summary: &'static str,
}

impl Entry {
    pub fn allows(&self, role: Role) -> bool {
        self.roles & role.bit() != 0
    }

    pub fn python_signature(&self) -> String {
        let mut out = format!("{}(", self.name);
        let mut kw_marker = false;
        for (i, param) in self.params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            if param.kw_only && !kw_marker {
                out.push_str("*, ");
                kw_marker = true;
            }
            out.push_str(param.name);
            if !param.required {
                out.push('=');
                out.push_str(param.default.unwrap_or("None"));
            }
        }
        out.push(')');
        out
    }
}

const ALL_ROLES: u8 = Role::Elephant.bit()
    | Role::Reviewer.bit()
    | Role::Scout.bit()
    | Role::Worker.bit()
    | Role::Goldfish.bit();
const ELEPHANT_ONLY: u8 = Role::Elephant.bit();
const SUBAGENTS: u8 = ALL_ROLES & !ELEPHANT_ONLY;
const NO_GOLDFISH: u8 = ALL_ROLES & !Role::Goldfish.bit();
const EDITORS: u8 = Role::Elephant.bit() | Role::Worker.bit();
const WRITERS: u8 = Role::Elephant.bit() | Role::Reviewer.bit() | Role::Worker.bit();
const NO_NEED: &[Need] = &[];
const SESSION: &[Need] = &[Need::Session];

const fn req(name: &'static str) -> ParamSpec {
    ParamSpec {
        name,
        required: true,
        kw_only: false,
        default: None,
    }
}

const fn opt(name: &'static str, default: &'static str) -> ParamSpec {
    ParamSpec {
        name,
        required: false,
        kw_only: false,
        default: Some(default),
    }
}

const fn kw_opt(name: &'static str, default: &'static str) -> ParamSpec {
    ParamSpec {
        name,
        required: false,
        kw_only: true,
        default: Some(default),
    }
}

const READ_PARAMS: &[ParamSpec] = &[
    req("path"),
    opt("offset", "None"),
    opt("limit", "None"),
    opt("plain", "False"),
];
const GREP_PARAMS: &[ParamSpec] = &[
    req("pattern"),
    opt("path", "None"),
    opt("glob", "None"),
    opt("case_insensitive", "False"),
    opt("context", "0"),
    opt("max_results", "None"),
    opt("output_mode", "\"content\""),
];
const EDIT_PARAMS: &[ParamSpec] = &[
    opt("input", "None"),
    kw_opt("path", "None"),
    kw_opt("ops", "None"),
    kw_opt("tag", "None"),
    kw_opt("edits", "None"),
];
const WRITE_PARAMS: &[ParamSpec] = &[req("path"), req("content")];
const DOC_CREATE_PARAMS: &[ParamSpec] = &[
    req("template"),
    req("slug"),
    opt("title", "None"),
    opt("spec", "None"),
    opt("local", "False"),
];
const BASH_PARAMS: &[ParamSpec] = &[
    req("command"),
    opt("timeout", "None"),
    opt("background", "False"),
    opt("raw", "False"),
];
const BACKGROUND_PARAMS: &[ParamSpec] = &[
    req("action"),
    opt("id", "None"),
    opt("offset", "None"),
    opt("timeout", "None"),
    opt("after_secs", "None"),
    opt("note", "None"),
];
const FIND_PARAMS: &[ParamSpec] = &[
    opt("query", "None"),
    opt("path", "None"),
    opt("mode", "\"search\""),
    opt("grep_keywords", "None"),
    opt("direction", "None"),
    opt("depth", "None"),
    opt("limit", "None"),
];
const WEBSEARCH_PARAMS: &[ParamSpec] = &[
    req("query"),
    opt("count", "None"),
    opt("freshness", "None"),
    opt("domains", "None"),
    opt("provider", "None"),
    opt("fresh", "False"),
];
const SKILL_SEARCH_PARAMS: &[ParamSpec] = &[req("query"), opt("limit", "None")];
const SPAWN_PARAMS: &[ParamSpec] = &[
    req("role"),
    opt("text", "None"),
    opt("title", "None"),
    opt("tier", "None"),
    opt("ticketPath", "None"),
    opt("startingPoint", "None"),
    opt("persona", "None"),
    opt("batch", "None"),
];
const STEER_PARAMS: &[ParamSpec] = &[
    req("id"),
    req("text"),
    opt("tier", "None"),
    opt("ticketPath", "None"),
    opt("startingPoint", "None"),
];
const STOP_PARAMS: &[ParamSpec] = &[req("id")];
const RESULT_PARAMS: &[ParamSpec] = &[req("id")];
const BUILD_PARAMS: &[ParamSpec] = &[opt("spec", "None"), opt("end", "False")];

/// Every tool the workspace knows, in declaration order: 2 MCP, 14 bridge, 4 proxy, `build`.
pub const ALL: [Entry; 21] = [
    Entry {
        name: "execute",
        surface: Surface::Mcp,
        prompt: "tool.execute.description",
        schema: r#"{"type":"object","properties":{"code":{"type":"string","description":"The Python code to run in the persistent REPL."},"timeout":{"type":"integer","description":"Seconds, default 120, max 600."},"background":{"type":"boolean"},"reset":{"type":"boolean","description":"Discard the persistent REPL state first; alone it returns [repl reset]."}}}"#,
        roles: ALL_ROLES,
        needs: NO_NEED,
        params: &[],
        returns: "",
        data_fields: &[],
        summary: "",
    },
    Entry {
        name: "submit",
        surface: Surface::Mcp,
        prompt: "tool.submit.description",
        schema: r#"{"type":"object","properties":{"status":{"type":"string","enum":["done","blocked"]},"report":{"type":"string"},"summary":{"type":"string"}},"required":["status"]}"#,
        roles: SUBAGENTS,
        needs: SESSION,
        params: &[],
        returns: "",
        data_fields: &[],
        summary: "",
    },
    Entry {
        name: "read",
        surface: Surface::Bridge,
        prompt: "tool.read.description",
        schema: "",
        roles: ALL_ROLES,
        needs: NO_NEED,
        params: READ_PARAMS,
        returns: "FileView",
        data_fields: &[
            "kind",
            "path",
            "tag",
            "content",
            "offset",
            "end_line",
            "total_lines",
            "truncated",
            "plain",
            "entries",
            "mime",
        ],
        summary: "Read files, directories, URLs, skills and docs.",
    },
    Entry {
        name: "grep",
        surface: Surface::Bridge,
        prompt: "tool.grep.description",
        schema: "",
        roles: ALL_ROLES,
        needs: NO_NEED,
        params: GREP_PARAMS,
        returns: "GrepResult",
        data_fields: &["matches", "files", "tags", "truncated"],
        summary: "Search file contents with regex matches.",
    },
    Entry {
        name: "edit",
        surface: Surface::Bridge,
        prompt: "tool.edit.description",
        schema: "",
        roles: EDITORS,
        needs: NO_NEED,
        params: EDIT_PARAMS,
        returns: "EditResult",
        data_fields: &["files", "tags"],
        summary: "Edit files using hashline DSL or structured edits.",
    },
    Entry {
        name: "write",
        surface: Surface::Bridge,
        prompt: "tool.write.description",
        schema: "",
        roles: WRITERS,
        needs: NO_NEED,
        params: WRITE_PARAMS,
        returns: "WriteResult",
        data_fields: &["path", "tag", "lines"],
        summary: "Write or overwrite a file.",
    },
    Entry {
        name: "doc_create",
        surface: Surface::Bridge,
        prompt: "tool.doc_create.description",
        schema: "",
        roles: WRITERS,
        needs: NO_NEED,
        params: DOC_CREATE_PARAMS,
        returns: "DocCreateResult",
        data_fields: &["path", "tag", "template", "local", "warnings"],
        summary: "Scaffold a Doc from a built-in template under .wick/docs/.",
    },
    Entry {
        name: "bash",
        surface: Surface::Bridge,
        prompt: "tool.bash.description",
        schema: "",
        roles: NO_GOLDFISH,
        needs: NO_NEED,
        params: BASH_PARAMS,
        returns: "BashResult",
        data_fields: &[
            "code",
            "ok",
            "timed_out",
            "signal",
            "stdout",
            "stderr",
            "stdout_truncated",
            "stderr_truncated",
            "bg_id",
        ],
        summary: "Run a shell command and capture output.",
    },
    Entry {
        name: "background",
        surface: Surface::Bridge,
        prompt: "tool.background.description",
        schema: "",
        roles: NO_GOLDFISH,
        needs: NO_NEED,
        params: BACKGROUND_PARAMS,
        returns: "BackgroundResult",
        data_fields: &[
            "action",
            "id",
            "status",
            "running",
            "done",
            "exit_code",
            "output",
            "next_offset",
            "jobs",
            "timers",
        ],
        summary: "List, read, wait for, stop or wake background jobs and timers.",
    },
    Entry {
        name: "find",
        surface: Surface::Bridge,
        prompt: "tool.find.description",
        schema: "",
        roles: ALL_ROLES,
        needs: NO_NEED,
        params: FIND_PARAMS,
        returns: "FindResult",
        data_fields: &["mode", "hits", "paths", "graph"],
        summary: "Search paths and symbols or trace architecture.",
    },
    Entry {
        name: "websearch",
        surface: Surface::Bridge,
        prompt: "tool.websearch.description",
        schema: "",
        roles: ALL_ROLES,
        needs: NO_NEED,
        params: WEBSEARCH_PARAMS,
        returns: "WebSearchResult",
        data_fields: &["items", "provider"],
        summary: "Search the web.",
    },
    Entry {
        name: "skill_search",
        surface: Surface::Bridge,
        prompt: "tool.skill_search.description",
        schema: "",
        roles: NO_GOLDFISH,
        needs: NO_NEED,
        params: SKILL_SEARCH_PARAMS,
        returns: "SkillSearchResult",
        data_fields: &["matches"],
        summary: "Search installed skills by query.",
    },
    Entry {
        name: "spawn",
        surface: Surface::Bridge,
        prompt: "tool.spawn.description",
        schema: "",
        roles: EDITORS,
        needs: SESSION,
        params: SPAWN_PARAMS,
        returns: "AttrDict",
        data_fields: &["id", "role", "tier"],
        summary: "Spawn a subagent.",
    },
    Entry {
        name: "steer",
        surface: Surface::Bridge,
        prompt: "tool.steer.description",
        schema: "",
        roles: EDITORS,
        needs: SESSION,
        params: STEER_PARAMS,
        returns: "AttrDict",
        data_fields: &["id", "status"],
        summary: "Send a steer to a running subagent.",
    },
    Entry {
        name: "stop",
        surface: Surface::Bridge,
        prompt: "tool.stop.description",
        schema: "",
        roles: EDITORS,
        needs: SESSION,
        params: STOP_PARAMS,
        returns: "AttrDict",
        data_fields: &["id", "status"],
        summary: "Stop a running subagent.",
    },
    Entry {
        name: "result",
        surface: Surface::Bridge,
        prompt: "tool.result.description",
        schema: "",
        roles: EDITORS,
        needs: SESSION,
        params: RESULT_PARAMS,
        returns: "AttrDict",
        data_fields: &["id", "status", "reports"],
        summary: "Read a subagent result.",
    },
    Entry {
        name: "compress",
        surface: Surface::Proxy,
        prompt: "compress",
        schema: r#"{"type":"object","properties":{"ranges":{"type":"array","description":"Every range to fold, numbered against the conversation as it is now","items":{"type":"object","properties":{"start":{"type":"integer","description":"First turn index to fold"},"end":{"type":"integer","description":"Turn index after the last folded turn"},"summary":{"type":"string","description":"Summary of the folded turns, the only record kept"},"topic":{"type":"string","description":"Optional short topic"}},"required":["start","end","summary"]}}},"required":["ranges"]}"#,
        roles: NO_GOLDFISH,
        needs: NO_NEED,
        params: &[],
        returns: "",
        data_fields: &[],
        summary: "",
    },
    Entry {
        name: "decompress",
        surface: Surface::Proxy,
        prompt: "decompress",
        schema: r#"{"type":"object","properties":{"blockId":{"type":"string","description":"Block id returned by compress"},"toFile":{"type":"string","description":"Plain file name under the session spill dir"},"full":{"type":"boolean","description":"Accepted for parity; phase 1 has one tier"}},"required":["blockId"]}"#,
        roles: NO_GOLDFISH,
        needs: NO_NEED,
        params: &[],
        returns: "",
        data_fields: &[],
        summary: "",
    },
    Entry {
        name: "search_context",
        surface: Surface::Proxy,
        prompt: "search_context",
        schema: r#"{"type":"object","properties":{"query":{"type":"string","description":"Words to find, case-insensitive"},"limit":{"type":"integer","description":"Maximum results"}},"required":["query"]}"#,
        roles: NO_GOLDFISH,
        needs: NO_NEED,
        params: &[],
        returns: "",
        data_fields: &[],
        summary: "",
    },
    Entry {
        name: "acp_status",
        surface: Surface::Proxy,
        prompt: "acp_status.description",
        schema: r#"{"type":"object","properties":{},"required":[]}"#,
        roles: NO_GOLDFISH,
        needs: NO_NEED,
        params: &[],
        returns: "",
        data_fields: &[],
        summary: "",
    },
    Entry {
        name: "build",
        surface: Surface::Internal,
        prompt: "",
        schema: "",
        roles: ELEPHANT_ONLY,
        needs: SESSION,
        params: BUILD_PARAMS,
        returns: "str",
        data_fields: &[],
        summary: "Run the build workflow for a spec.",
    },
];

/// The parsed `Entry.schema` of every declaring row, built once.
static PARSED: LazyLock<BTreeMap<&'static str, Value>> = LazyLock::new(|| {
    ALL.iter()
        .filter(|entry| matches!(entry.surface, Surface::Mcp | Surface::Proxy))
        .filter_map(|entry| {
            let schema = serde_json::from_str(entry.schema).ok()?;
            Some((entry.name, schema))
        })
        .collect()
});

pub fn get(name: &str) -> Option<&'static Entry> {
    ALL.iter().find(|entry| entry.name == name)
}

pub fn mcp() -> impl Iterator<Item = &'static Entry> {
    ALL.iter().filter(|entry| entry.surface == Surface::Mcp)
}

pub fn bridge() -> impl Iterator<Item = &'static Entry> {
    ALL.iter().filter(|entry| entry.surface == Surface::Bridge)
}

pub fn proxy() -> impl Iterator<Item = &'static Entry> {
    ALL.iter().filter(|entry| entry.surface == Surface::Proxy)
}

pub fn is_proxy(name: &str) -> bool {
    get(name).is_some_and(|entry| entry.surface == Surface::Proxy)
}

/// The built-in tools a Project may switch off: every `Surface::Bridge` row.
pub fn is_toggleable(entry: &Entry) -> bool {
    entry.surface == Surface::Bridge
}

pub fn allows(name: &str, role: Role) -> bool {
    get(name).map_or(role != Role::Goldfish, |entry| entry.allows(role))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Availability {
    pub role: Role,
    pub session: bool,
}

/// Whether the tool is allowed for `state.role` and every `need` is met.
pub fn available(name: &str, state: Availability) -> bool {
    let Some(entry) = get(name) else {
        return state.role != Role::Goldfish;
    };
    entry.allows(state.role)
        && entry.needs.iter().all(|need| match need {
            Need::Session => state.session,
        })
}

/// The entry's input schema, parsed once. `None` for a row without a schema and an unknown name.
pub fn schema_json(name: &str) -> Option<&'static Value> {
    PARSED.get(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_bridge_rows_are_toggleable() {
        let names: Vec<_> = ALL
            .iter()
            .filter(|e| is_toggleable(e))
            .map(|e| e.name)
            .collect();
        let bridged: Vec<_> = bridge().map(|e| e.name).collect();
        assert_eq!(names, bridged);
        assert_eq!(names.len(), 14);
        for off in ["build", "execute", "submit", "compress"] {
            assert!(!is_toggleable(get(off).expect(off)), "{off}");
        }
    }

    #[test]
    fn every_entry_has_one_prompt_id_and_one_schema() {
        assert_eq!(ALL.len(), 21);
        for entry in ALL.iter() {
            let declares = matches!(entry.surface, Surface::Mcp | Surface::Proxy);
            assert_eq!(
                schema_json(entry.name).is_some(),
                declares,
                "{} schema",
                entry.name
            );
            assert_eq!(
                entry.schema.is_empty(),
                !declares,
                "{} schema text",
                entry.name
            );
            let internal = entry.surface == Surface::Internal;
            assert_eq!(entry.prompt.is_empty(), internal, "{} prompt", entry.name);
        }
        assert_eq!(mcp().count(), 2);
        assert_eq!(bridge().count(), 14);
        assert_eq!(proxy().count(), 4);
    }

    #[test]
    fn internal_entries_are_never_advertised_or_declared() {
        for entry in ALL.iter().filter(|e| e.surface == Surface::Internal) {
            assert!(!mcp().any(|declared| declared.name == entry.name));
            assert!(!proxy().any(|declared| declared.name == entry.name));
            assert!(!bridge().any(|declared| declared.name == entry.name));
            assert!(!is_proxy(entry.name));
        }
    }

    #[test]
    fn mcp_rows_are_execute_for_all_and_submit_for_subagents() {
        let names: Vec<_> = mcp().map(|entry| entry.name).collect();
        assert_eq!(names, ["execute", "submit"]);
        let execute = get("execute").expect("execute");
        let submit = get("submit").expect("submit");
        assert_eq!(execute.roles, ALL_ROLES);
        assert_eq!(submit.roles, SUBAGENTS);
        assert!(execute.allows(Role::Elephant) && execute.allows(Role::Goldfish));
        assert!(!submit.allows(Role::Elephant));
        for role in [Role::Reviewer, Role::Scout, Role::Worker, Role::Goldfish] {
            assert!(submit.allows(role), "{role:?}");
        }
    }

    #[test]
    fn workers_keep_subagent_management_tools_and_other_subagents_do_not() {
        for name in ["spawn", "steer", "stop", "result"] {
            let entry = get(name).expect(name);
            assert_eq!(entry.roles, EDITORS, "{name}");
            assert!(
                entry.allows(Role::Elephant) && entry.allows(Role::Worker),
                "{name}"
            );
            for role in [Role::Reviewer, Role::Scout, Role::Goldfish] {
                assert!(!entry.allows(role), "{name} {role:?}");
            }
        }
    }

    #[test]
    fn doc_create_is_limited_to_writers() {
        let entry = get("doc_create").expect("doc_create");
        assert_eq!(entry.roles, WRITERS);
        for role in [Role::Elephant, Role::Reviewer, Role::Worker] {
            assert!(entry.allows(role), "{role:?}");
        }
        for role in [Role::Scout, Role::Goldfish] {
            assert!(!entry.allows(role), "{role:?}");
        }
    }

    #[test]
    fn python_signatures_and_returns_match_the_catalogue_table() {
        let rows: Vec<_> = bridge()
            .chain(
                ALL.iter()
                    .filter(|entry| entry.surface == Surface::Internal),
            )
            .map(|entry| {
                (
                    entry.name,
                    entry.python_signature(),
                    entry.returns,
                    entry.data_fields,
                )
            })
            .collect();
        let expected = [
            ("read", "read(path, offset=None, limit=None, plain=False)", "FileView", &["kind", "path", "tag", "content", "offset", "end_line", "total_lines", "truncated", "plain", "entries", "mime"][..]),
            ("grep", "grep(pattern, path=None, glob=None, case_insensitive=False, context=0, max_results=None, output_mode=\"content\")", "GrepResult", &["matches", "files", "tags", "truncated"][..]),
            ("edit", "edit(input=None, *, path=None, ops=None, tag=None, edits=None)", "EditResult", &["files", "tags"][..]),
            ("write", "write(path, content)", "WriteResult", &["path", "tag", "lines"][..]),
            ("doc_create", "doc_create(template, slug, title=None, spec=None, local=False)", "DocCreateResult", &["path", "tag", "template", "local", "warnings"][..]),
            ("bash", "bash(command, timeout=None, background=False, raw=False)", "BashResult", &["code", "ok", "timed_out", "signal", "stdout", "stderr", "stdout_truncated", "stderr_truncated", "bg_id"][..]),
            ("background", "background(action, id=None, offset=None, timeout=None, after_secs=None, note=None)", "BackgroundResult", &["action", "id", "status", "running", "done", "exit_code", "output", "next_offset", "jobs", "timers"][..]),
            ("find", "find(query=None, path=None, mode=\"search\", grep_keywords=None, direction=None, depth=None, limit=None)", "FindResult", &["mode", "hits", "paths", "graph"][..]),
            ("websearch", "websearch(query, count=None, freshness=None, domains=None, provider=None, fresh=False)", "WebSearchResult", &["items", "provider"][..]),
            ("skill_search", "skill_search(query, limit=None)", "SkillSearchResult", &["matches"][..]),
            ("spawn", "spawn(role, text=None, title=None, tier=None, ticketPath=None, startingPoint=None, persona=None, batch=None)", "AttrDict", &["id", "role", "tier"][..]),
            ("steer", "steer(id, text, tier=None, ticketPath=None, startingPoint=None)", "AttrDict", &["id", "status"][..]),
            ("stop", "stop(id)", "AttrDict", &["id", "status"][..]),
            ("result", "result(id)", "AttrDict", &["id", "status", "reports"][..]),
            ("build", "build(spec=None, end=False)", "str", &[][..]),
        ];
        assert_eq!(rows.len(), expected.len());
        for (row, expected) in rows.iter().zip(expected) {
            assert_eq!(row.0, expected.0);
            assert_eq!(row.1, expected.1);
            assert_eq!(row.2, expected.2);
            assert_eq!(row.3, expected.3);
        }
    }

    #[test]
    fn unknown_names_are_denied_to_goldfish() {
        assert!(!allows("server.tool", Role::Goldfish));
        assert!(!available(
            "server.tool",
            Availability {
                role: Role::Goldfish,
                session: true,
            }
        ));
    }
}
