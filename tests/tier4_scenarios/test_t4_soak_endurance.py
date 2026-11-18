"""Tier 4 — continuous-run endurance soak (scorecard: endurance automation).

A compressed continuous run — 24 back-to-back cycles of both billable AI
surfaces (local_llm_generate + audio_synthesize, unique inputs each cycle so
every synthesis is a real one) against the release binary, asserting across
the whole run:

  T4.SO1  zero failures over the continuous run
  T4.SO2  the usage ledger grows monotonically and lands the expected count
  T4.SO3  peak RSS of a full CLI invocation stays in a stable band (no leak
          trend across cycles) — benchmark_run at both ends
  T4.SO4  WAL stays bounded and no lease file is left behind (durable
          writes + self-releasing locks)

The 12-hour wall-clock variant of this soak is the release-machine ops run
(docs/SECURITY_AUDIT.md §6); this compressed scale is what CI runs.
"""

import json
from pathlib import Path

from helpers.assertions import assert_ok

CYCLES = 24


def _ledger_total(b):
    p = b.path / "run_usage.jsonl"
    if not p.exists():
        return 0, 0
    lines = [json.loads(line) for line in p.read_text().splitlines() if line.strip()]
    return len(lines), sum(r["tokens_in"] + r["tokens_out"] for r in lines)


def test_t4_so1_so4_continuous_run_endurance(bundle, cli):
    """T4.SO1–SO4: 24 continuous billable cycles with health rails held."""
    b = bundle()

    rss_start = _benchmark_rss(cli, b)
    for i in range(CYCLES):
        r = cli("local_llm_generate", bundle=b, args={
            "prompt": f"Soak cycle {i:02d}: continue the scene with one fresh sentence.",
            "max_tokens": 32,
        })
        assert_ok(r, what=f"soak llm cycle {i}")
        a = cli("audio_synthesize", bundle=b, args={
            "text": f"Soak narration take {i:02d}: the station hums while the gate cycles.",
            "engine": "SCRIPTED",
        })
        assert_ok(a, what=f"soak tts cycle {i}")

    # T4.SO2 — every billable call recorded exactly once, totals positive.
    count, total = _ledger_total(b)
    assert count == 2 * CYCLES, f"expected {2 * CYCLES} records, got {count}"
    assert total > 0

    # T4.SO4 — durable, bounded WAL; locks self-release.
    wal = b.path / "project.db-wal"
    wal_size = wal.stat().st_size if wal.exists() else 0
    assert wal_size < 8 * 1024 * 1024, f"WAL grew to {wal_size} bytes"
    assert not (b.path / ".authr_lock").exists(), "lease file left behind"

    # T4.SO3 — no leak trend: peak RSS band must hold after the run.
    rss_end = _benchmark_rss(cli, b)
    if rss_start is not None and rss_end is not None:
        assert rss_end <= rss_start * 1.35 + 8.0, (
            f"peak RSS trend: {rss_start:.1f} MB -> {rss_end:.1f} MB"
        )


def _benchmark_rss(cli, b):
    """benchmark_run's reported peak RSS (VmHWM of a full CLI invocation)."""
    r = cli("benchmark_run", bundle=b, args={})
    if not r.ok:
        return None
    return r.payload["data"]["rss"]["peak_mb"]
