# ADR-006: The front ends share one read model

**Decision.** `policy::Board` turns policy events into the live state of streamers and sites, and `posts::PostsBoard` turns Posts events into the Posts state. The desktop window and the web server each hold one of each.

**Why.** Both had their own copy of the same fields and their own reading of the same events, so a new event had to be handled twice and could drift.

**Consequence.** Front ends add only what is theirs, such as popups or log lines.
