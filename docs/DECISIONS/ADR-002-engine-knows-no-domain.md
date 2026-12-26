# ADR-002: The engine depends on no application domain

**Decision.** The engine receives `ToolNeeds` descriptors, never a domain's own types.

**Why.** It only needs to know which programs and plugins to check for. Depending on `PostSite` tied every Posts change to the engine.

**Consequence.** A new kind of workload reports its own `ToolNeeds`.
