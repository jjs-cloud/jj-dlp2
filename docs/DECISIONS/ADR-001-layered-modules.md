# ADR-001: Crates for the lower layers, a test for the rest

**Decision.** `jj-core`, `jj-model`, `jj-foundation` and `jj-engine` are workspace crates. The domains, application and front ends are modules of the app crate, kept in order by `src/architecture_tests.rs`.

**Why.** The lower layers have no upward names, so they could move without changing behaviour.

**Still open.** To split the rest: `policy` names `watcher::CHILD_ENV`, `gui` names `web::static_ready`, the upper modules use `cfg!(test)`, and the updater reads `CARGO_PKG_VERSION`, so the crates must share the app's version.
