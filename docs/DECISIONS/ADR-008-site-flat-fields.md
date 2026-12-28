# ADR-008: `Site` keeps its remaining flat fields

**Decision.** `Site` has groups for tools, health, warnings, alerts, splitting and players. Identity, checking and output switches stay directly on it.

**Why.** The groups cover the settings that travel together. Nesting the rest would edit every user of those fields without separating any responsibility.

**Consequence.** A new field that belongs with a group goes into it. A new cluster of related fields starts a new `#[serde(flatten)]` group, which keeps the stored layout.
