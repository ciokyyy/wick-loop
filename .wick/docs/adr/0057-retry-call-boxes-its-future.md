# retry_call boxes its future (removed)

Superseded: the execute-only catalogue removed `retry_call` and `crates/tools/src/failedcalls.rs`. `Toolbox::call` no longer re-enters itself through `retry_call`, so there is no recursive future to box.

Modules: none
