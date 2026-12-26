# ADR-005: The shared model is its own crate

**Decision.** The stored settings types, the engine's commands and events, and the reset vocabulary live in `crates/jj-model`. The app names it `api`.

**Why.** Every layer depends on these types. As a crate they cannot name the app, so the compiler keeps the engine contract free of domains and front ends.

**Consequence.** A model type cannot get an inherent `impl` in the app. Behaviour that needs app state is an extension trait in the module that owns the state, such as `disabled::SiteSwitch`. `cfg(test)` in the crate is not set while the app's tests run, so nothing there may depend on it.
