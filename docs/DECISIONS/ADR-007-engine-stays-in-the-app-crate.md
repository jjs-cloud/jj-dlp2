# ADR-007: The engine stays in the app crate

**Decision.** Do not move `engine` into a crate of its own.

**Why.** It needs `settings`, `persist`, `disabled` and `sites`, and `disabled` in turn needs the built-in site presets. All of these would have to move first, and `persist` writes synchronously under `cfg!(test)`, which another crate would not see. The architecture test already enforces the direction.

**Consequence.** `cargo test`, not the compiler, keeps the engine below the domains. Revisit if the engine gets a second user.

`logfile` and `template` moved out of `engine` into the foundation, which used to reach up for them.
