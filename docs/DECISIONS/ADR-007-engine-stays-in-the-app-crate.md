# ADR-007: The engine is its own crate

**Decision.** `engine` is `jj-engine`, above `jj-foundation`, which holds settings, saving, logs, templates, site presets and the off switches.

**Why.** The compiler now stops the engine from naming a domain or the application.

**Consequence.** `cfg!(test)` in a lower crate is not set for the tests of a crate above it, so those switches also accept the `test-support` feature, which only dev-dependencies turn on.

**Still open.** The engine loads settings from disk itself, and holds the X broadcast and TikTok plugin logic.
