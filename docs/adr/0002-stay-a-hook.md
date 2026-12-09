# piggybank stays a hook, and only a paired bill can claim a saving

piggybank is a PostToolUse hook that replaces output an agent has already seen. It does not become a proxy, call an LLM, rewrite the agent's commands or add a persona, and it never summarizes in a way that drops information. Anything it elides stays recoverable with `piggybank show` (ADR-0001). The p99 time of 2 ms is a target, not yet a guarantee.

It also makes no savings claim except from a paired bill. Bytes divided by 4 is not billed cost: on a cached session a new input token costs 1.0x, a cache write 1.25x, a cache read 0.1x and output roughly 5x, and every extra turn re-reads the whole context. So a hook that cuts bytes but adds turns can raise the bill. `piggybank stats` shows hook activity only, and `piggybank bill` reports what the transcripts say was billed.

## Considered Options

- **API proxy or base-URL rewriting**: sees everything and can compress more, but it is a different product that sits in the request path of every call.
- **Rewriting the agent's commands**: cheap to build, but it is a main cause of turn inflation, because the model reruns things to get back what was cut.
- **Summaries or heuristic filters**: bigger cuts, but they can drop the line the agent needed, which breaks **Lossless**.
- **Reporting bytes/4 as tokens saved**: easy to show, and what the first prototype did. Independent paired benchmarks of similar tools found no net cost saving despite such numbers.
