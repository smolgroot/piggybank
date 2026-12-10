# Sessions

piggybank only shortens output your agent saw earlier in the same conversation, and it forgets that conversation when the agent might have forgotten it too.

## When a Session is forgotten

Outputs are only deduplicated within one **Session**. The main agent and each Claude Code subagent are separate Sessions, so a subagent is never pointed at output only its parent or a sibling saw.

A Session is forgotten:

- **On compaction.** Claude Code gets a `PreCompact` hook that runs `piggybank reset --hook`, which clears the main Session and its subagents.
- **After 60 idle minutes** (`PIGGY_IDLE_MIN`), counted from the last output of at least `PIGGY_MIN_BYTES`.

If content is removed before piggybank forgets it, a **Marker** can point at text the model no longer has. `piggybank show <id>` still returns the **Original**.

## Limits of forgetting

### The idle timer is a heuristic

Claude Code can drop old content from the context after a pause, but it is not a contract piggybank can rely on (details and links in [#11](https://github.com/smolgroot/piggybank/issues/11)):

- Claude Code documents *idle compaction* (v2.1.290+) at about 54 idle minutes for conversations of 200K tokens or more. It follows the 1-hour prompt-cache TTL of subscription plans; with an API key, Bedrock, Vertex or Foundry the default TTL is 5 minutes and it may not apply.
- Its docs mention clearing old tool results but give no timeout. A 60-minute figure comes only from unofficial, unverified reverse engineering.

### Known limit: rewind

piggybank does not detect a conversation rewind (`/rewind`). This is **inferred from the Claude Code docs and has not been observed**: a rewind keeps the same session id and fires no hook. If so, piggybank still remembers output that the rewind removed, and a later repeat becomes a Marker pointing at text the model can't see. See [#11](https://github.com/smolgroot/piggybank/issues/11).

`piggybank show <id>` recovers it. To make piggybank forget, run `piggybank reset --session <session id>`. A plain `piggybank reset` only clears the `default` Session.
