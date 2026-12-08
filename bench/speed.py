#!/usr/bin/env python3
"""Speed check: p99 of `piggybank hook`, not counting process start, against a 2 ms budget.

Report-only for v0.1.0: over-budget cases are printed but do not fail. A crash still does.

Usage: bench/speed.py [path/to/piggybank]   (needs hyperfine >= 1.16 on PATH)

Every case runs against a Session that already holds EARLIER Originals, because the hook
loads that state and rebuilds the Run index on each call. The state is restored before
every timed run, so a first sight stays a first sight. "Process start" is the median of
`piggybank version`, which loads the same binary and does no work.
"""

import json
import math
import os
import shutil
import statistics
import subprocess
import sys
import tempfile

LIMIT_MS = 2.0
RUNS = 500
EARLIER = 200
SIZES = {"1KB": 1_000, "100KB": 100_000, "1MB": 1_000_000}


def text(tag, size):
    """Distinct test-log lines, `size` bytes or just over."""
    lines, n, i = [], 0, 0
    while n < size:
        line = f"test {tag}::case_{i:06} ... ok"
        lines.append(line)
        n += len(line) + 1
        i += 1
    return "\n".join(lines)


def event(stdout):
    return json.dumps({
        "session_id": "bench", "hook_event_name": "PostToolUse", "tool_name": "Bash",
        "tool_input": {"command": "cargo test"}, "tool_use_id": "toolu_bench",
        "tool_response": {"stdout": stdout, "stderr": "", "interrupted": False, "isImage": False},
    })


def hook(binary, home, payload):
    env = dict(os.environ, PIGGY_HOME=home)
    return subprocess.run([binary, "hook"], input=payload.encode(), env=env,
                          capture_output=True, check=True).stdout.decode()


def times_ms(command, work, env, extra=()):
    out = os.path.join(work, "result.json")
    subprocess.run(["hyperfine", "-N", "--runs", str(RUNS), "--warmup", "10", "--style", "none",
                    "--export-json", out, *extra, command],
                   env=env, check=True, stdout=subprocess.DEVNULL)
    with open(out) as f:
        return sorted(t * 1000 for t in json.load(f)["results"][0]["times"])


def p99(sorted_times):
    return sorted_times[math.ceil(len(sorted_times) * 0.99) - 1]


def main():
    binary = os.path.abspath(sys.argv[1] if len(sys.argv) > 1 else "target/release/piggybank")
    # Next to the binary: a real disk, as ~/.cache is, not a tmpfs /tmp.
    work = tempfile.mkdtemp(prefix="speed-", dir=os.path.dirname(binary))
    template, home = os.path.join(work, "template"), os.path.join(work, "home")
    env = dict(os.environ, PIGGY_HOME=home)

    def build(name, size):
        """A long Session: many ordinary outputs, plus one of this size to repeat or rerun."""
        shutil.rmtree(template, ignore_errors=True)
        for i in range(EARLIER):
            hook(binary, template, event(text(f"earlier_{i:03}", 4_000)))
        hook(binary, template, event(text(f"seen_{name}", size)))

    def restore():
        shutil.rmtree(home, ignore_errors=True)
        shutil.copytree(template, home)  # keeps mtimes, so the idle clock is unchanged

    start = statistics.median(times_ms(f"'{binary}' version", work, env))
    print(f"Session holds {EARLIER + 1} earlier Originals; {RUNS} runs per case")
    print(f"process start (median of `version`): {start:.2f} ms\n")
    print(f"{'payload':8} {'case':22} {'median':>8} {'p99':>8}   (ms, process start excluded)")

    over_budget = []
    for name, size in SIZES.items():
        build(name, size)
        seen = text(f"seen_{name}", size)
        lines = seen.split("\n")
        lines[len(lines) // 2] = "test result: this one line FAILED"
        cases = {
            "first sight": (text(f"new_{name}", size), lambda out: out == ""),
            "Whole-output dedup": (seen, lambda out: ": identical to earlier output" in out),
            "Run": ("\n".join(lines), lambda out: "lines identical to earlier output" in out),
        }
        for case, (stdout, expected) in cases.items():
            payload = os.path.join(work, "payload.json")
            with open(payload, "w") as f:
                f.write(event(stdout))
            restore()
            out = hook(binary, home, event(stdout))
            if not expected(out):
                sys.exit(f"{name} {case}: the hook did not take this path: {out[:200]!r}")
            reset = f"sh -c 'rm -rf \"{home}\" && cp -a \"{template}\" \"{home}\"'"
            t = times_ms(f"'{binary}' hook", work, env, ("--input", payload, "--prepare", reset))
            median, worst = statistics.median(t) - start, p99(t) - start
            over = worst > LIMIT_MS
            if over:
                over_budget.append(f"{name} {case} ({worst:.2f} ms)")
            print(f"{name:8} {case:22} {median:8.2f} {worst:8.2f}   {'OVER' if over else 'ok'}",
                  flush=True)

    shutil.rmtree(work, ignore_errors=True)
    if over_budget:
        # `::warning::` makes GitHub Actions show this on the run without failing it.
        print(f"\n::warning::p99 above {LIMIT_MS} ms (report-only): {', '.join(over_budget)}")


if __name__ == "__main__":
    main()
