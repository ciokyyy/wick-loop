# The subagent tree is one level deep
Amended by 0086: Workers may start their own reviewers, so the subagent tree is two levels deep.
A worker may not spawn, steer, stop or read the result of another Session; those calls answer 400, so only the parent supervises its children.

Modules: crates/api/tests/supervision.rs
