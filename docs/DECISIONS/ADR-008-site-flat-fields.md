# ADR-008: `Site` is made of groups

**Decision.** `Site` holds its identity (`id`, `name`, `site_key`, `url_template`, `color`) directly. Everything else is in a group: `checking`, `recording`, `tools`, `health`, `warnings`, `alerts`, `split`, `players`.

**Consequence.** A new setting goes into a group. Every group is `#[serde(flatten)]`, so the stored keys stay those of the site itself.
