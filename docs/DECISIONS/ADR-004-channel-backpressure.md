# ADR-004: Which channels are bounded

A channel is bounded when its senders can safely wait and its receiver never waits on them.

- Checker output (`engine::checker`): bounded. A full queue pauses the pipe readers; no line is lost.
- Command, event and job channels between the engine, policy and front ends: unbounded, apart from the output lines below. Dropping a message would lose recording state, and waiting on a full queue could deadlock two parts that send to each other.
- Recorder output shares the engine's internal channel so that lines stay ahead of the exit. At most 10,000 lines wait there; further ones are dropped from display and pattern matching, but still written to the log file. This does not limit the queues after the engine.
- Output lines on their way from the policy layer to a front end (`policy/output_queue.rs`): at most 20,000 wait; later batches are dropped until the front end takes some. They are display copies, so no state is lost.
