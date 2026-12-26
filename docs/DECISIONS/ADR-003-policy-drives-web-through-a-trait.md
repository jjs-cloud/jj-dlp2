# ADR-003: The policy layer drives the web server through a trait

**Decision.** `policy` defines `WebHost`; `web` implements it and `main.rs` connects them.

**Why.** The web server sends commands to the policy layer, so the policy layer must not name it back.

**Consequence.** The policy layer can run with any front end server, or none.
