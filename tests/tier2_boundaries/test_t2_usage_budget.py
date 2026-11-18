"""Tier 2 — BVA: aggregate run-usage budget (contract v1.7 additive `budget_tokens`).

The ledger (run_usage.jsonl inside the bundle) must record every billable
AI call, aggregate monotonically, and the budget must fail closed with
AI_ERROR before any spend. Test IDs T2.US1–T2.US4 (4 tests).
"""

import json

from helpers.assertions import assert_ok


def _ledger(b):
    p = b.path / "run_usage.jsonl"
    if not p.exists():
        return []
    return [json.loads(line) for line in p.read_text().splitlines() if line.strip()]


def test_us1_llm_calls_are_recorded(bundle, cli):
    """T2.US1: a successful local_llm_generate lands one ledger record."""
    b = bundle()
    r = cli("local_llm_generate", bundle=b,
            args={"prompt": "Write one sentence about the ember gate.", "max_tokens": 32})
    assert_ok(r, what="local_llm_generate")
    recs = _ledger(b)
    assert len(recs) == 1, f"expected exactly 1 record, got {recs}"
    assert recs[0]["command"] == "local_llm_generate"
    assert recs[0]["tokens_in"] > 0
    assert recs[0]["tokens_out"] > 0


def test_us2_ledger_aggregates_across_calls(bundle, cli):
    """T2.US2: totals grow monotonically with every billable call."""
    b = bundle()
    cli("local_llm_generate", bundle=b,
        args={"prompt": "First prompt for the aggregate check.", "max_tokens": 32})
    first = sum(r["tokens_in"] + r["tokens_out"] for r in _ledger(b))
    assert first > 0
    cli("local_llm_generate", bundle=b,
        args={"prompt": "Second distinct prompt for the aggregate check.", "max_tokens": 32})
    second = sum(r["tokens_in"] + r["tokens_out"] for r in _ledger(b))
    assert second > first, f"ledger did not grow: {first} -> {second}"


def test_us3_budget_exceeded_fails_closed_before_spend(bundle, cli):
    """T2.US3: budget_tokens=1 fails closed with AI_ERROR and records nothing."""
    b = bundle()
    r = cli("local_llm_generate", bundle=b,
            args={"prompt": "This prompt must never be billed.", "max_tokens": 32,
                  "budget_tokens": 1})
    assert not r.ok
    assert r.payload["error"]["code"] == "AI_ERROR"
    assert "budget" in r.payload["error"]["message"]
    assert _ledger(b) == [], "a refused call must not be recorded"


def test_us4_tts_records_once_per_synthesis(bundle, cli):
    """T2.US4: audio_synthesize records on synthesis; a cache hit adds none."""
    b = bundle()
    args = {"text": "Ledger probe for the audio surface.", "engine": "SCRIPTED"}
    assert_ok(cli("audio_synthesize", bundle=b, args=args), what="audio_synthesize")
    recs = [r for r in _ledger(b) if r["command"] == "audio_synthesize"]
    assert len(recs) == 1 and recs[0]["tokens_in"] > 0
    assert_ok(cli("audio_synthesize", bundle=b, args=args), what="audio_synthesize cached")
    recs2 = [r for r in _ledger(b) if r["command"] == "audio_synthesize"]
    assert len(recs2) == 1, "a cache hit must not add a ledger record"
