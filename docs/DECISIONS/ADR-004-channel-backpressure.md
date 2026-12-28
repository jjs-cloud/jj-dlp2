# ADR-004: Which channels are bounded

A channel is bounded when its senders can safely wait and its receiver never waits on them. High-volume data is bounded another way, so that no sender waits.

- Checker output (`engine::checker`): bounded. A full queue pauses the pipe readers; no line is lost.
- Recorder output: the reader matches each line against the site's patterns, then puts it in `OutputTail`, which keeps the newest 1,000 lines per recorder. One signal is sent until a front end takes the lines. Older lines are skipped on screen only.
- Pattern matches: they add up in the recorder's entry behind one report, so none is lost or queued.
- Command, event and job channels between the engine, policy and front ends: unbounded. Dropping a message would lose recording state, and waiting on a full queue could deadlock two parts that send to each other. Keeping only the latest status is safe towards a front end, but not from the engine to `policy`, which counts transitions.
