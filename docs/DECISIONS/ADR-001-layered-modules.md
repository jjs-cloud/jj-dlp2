# ADR-001: Layered modules in one crate

**Decision.** Enforce layers with a test instead of splitting into workspace crates now.

**Why.** The boundaries are new and several large types still need splitting. A test gives the same direction rule without moving every file a second time.

**Consequence.** The compiler does not enforce the layers; `cargo test` does. Revisit when `Policy`, `App` and `Site` have been split.

**Update.** The lowest layers have since become crates (ADR-005).
