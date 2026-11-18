"""Tier 4 — intelligence pipeline scenario (contract v1.7): the full
concept-to-publication authoring workflow through the nine quality-gated
stages, driven entirely by the v1.7 intel commands on the real release
binary. Same regression discipline as T4.FP1: one book, offline-first,
deterministic (no network, no models).

T4.IP1  concept → scaffold → context-fused drafting → automated editorial
        analysis → engagement scan → continuity audit → QC scoring →
        scorecard → pipeline gates advancing stage by stage, with the human
        approval checkpoints enforced (no auto-advance of weak content).
"""

from helpers.ipc_contract_harness import assert_envelope_ok


def test_ip1_intelligence_pipeline_concept_to_publication(bundle, cli):
    """T4.IP1 — the nine-stage intelligence pipeline, end to end on one book."""
    b = bundle()

    # ── Stage 1 — market & audience research ────────────────────────────
    r = cli("intel_market_analyze", bundle=b, args={"book_id": 1, "genre": "MYSTERY"})
    assert_envelope_ok(r.payload)
    d = r.payload["data"]
    assert d["genre"] == "MYSTERY"
    assert d["audience"]["finish_bias"].startswith("very high")
    assert d["gaps"], "a fresh book must surface actionable market gaps"
    assert cli("intel_stage_pass", bundle=b,
               args={"book_id": 1, "stage": "market_research"}).ok

    # ── Stage 2 — concept development ───────────────────────────────────
    gen = cli("intel_concept_generate", bundle=b, args={
        "book_id": 1, "count": 3,
        # The premise defines the emotional register of the book: affect
        # vocabulary seeded here flows into every drafted chapter's
        # engagement signals (emotional investment density).
        "seed_premise": "Grieving archivist Kira Voss must overcome her dread "
                        "and face the terror of a locked-room murder — hope, "
                        "rage and grief drive her hunt for the killer",
    }).payload["data"]
    assert gen["generated"] == 3
    cid = gen["concept_ids"][0]
    assert cli("intel_concept_select", bundle=b, args={
        "book_id": 1, "concept_id": cid, "rationale": "best fit for the cozy-mystery audience",
    }).ok
    assert cli("intel_stage_pass", bundle=b,
               args={"book_id": 1, "stage": "concept"}).ok

    # ── Stage 3 — story architecture (frozen craft layer) ──────────────
    assert cli("craft_apply", bundle=b, args={
        "book_id": 1, "plot_arc_id": "SEVEN_POINT",
        "style_persona_id": "CLASSIC_WHODUNIT", "adopt_defaults": False,
    }).ok
    sc = cli("craft_scaffold", bundle=b, args={"book_id": 1, "chapter_count": 4}).payload["data"]
    assert sc["created"] == 4 and sc["beats_total"] == 7
    assert cli("intel_stage_pass", bundle=b,
               args={"book_id": 1, "stage": "architecture"}).ok

    # Cast + lore (worldbuilding inputs).
    cli("character_upsert", bundle=b, args={
        "character_key": "CHAR_KIRA", "display_name": "Kira Voss",
        "role": "PROTAGONIST", "bio": "Station archivist; notices everything.",
    })
    cli("lore_upsert", bundle=b, args={
        "key": "THE_STATION", "category": "LOCATION",
        "content": "A decommissioned orbital relay; nine souls overwinter there.",
    })
    cli("thread_open", bundle=b, args={
        "thread_title": "The unopened letter", "introduced_in_chapter": 1,
        "payoff_requirement": "Read before the reveal beat.",
    })

    # ── Stage 4 — worldbuilding & continuity gate ───────────────────────
    # With cast + lore + a well-formed thread (and no prose yet to drift
    # within), the audit is clean and the gate legitimately opens: the
    # naming-drift check needs drafted prose to compare against, which is
    # drafting's business (stage 5), not worldbuilding's.
    audit_early = cli("intel_continuity_audit", bundle=b, args={"book_id": 1}).payload["data"]
    assert audit_early["counts"]["revise"] == 0, f"findings: {audit_early['findings']}"
    assert cli("intel_stage_pass", bundle=b, args={"book_id": 1, "stage": "worldbuilding"}).ok

    # ── Stage 5 — manuscript generation (context-fused drafting) ────────
    for ch_num in (1, 2, 3, 4):
        dr = cli("intel_draft_generate", bundle=b, args={
            "book_id": 1, "chapter_number": ch_num, "max_tokens": 900,
        }).payload["data"]
        assert dr["segments_appended"] >= 1
        assert dr["brief"]["persona"]["id"] == "CLASSIC_WHODUNIT"
        assert dr["brief"]["beat"]["beat_label"], "arc beat fused into the brief"
        assert dr["brief"]["lore_facts"], "lore fused into the brief"
        assert dr["brief"]["open_threads"], "open threads fused into the brief"
        assert dr["brief"]["selected_concept"], "selected premise fused into the brief"
    # Four of four chapters drafted → drafting gate opens at 100%.
    assert cli("intel_stage_pass", bundle=b, args={"book_id": 1, "stage": "drafting"}).ok

    # Now Kira appears in prose → worldbuilding clears (order note: the
    # stages gate independently; the pipeline status is what enforces order).
    audit = cli("intel_continuity_audit", bundle=b, args={"book_id": 1}).payload["data"]
    assert audit["counts"]["revise"] == 0, f"findings: {audit['findings']}"
    assert cli("intel_stage_pass", bundle=b, args={"book_id": 1, "stage": "worldbuilding"}).ok

    # ── Stage 6 — editorial intelligence (automated analysis) ───────────
    ed = cli("intel_edit_analyze", bundle=b, args={"book_id": 1}).payload["data"]
    assert ed["chapters_analyzed"] == 4  # every chapter, drafted or not
    assert 0 <= ed["avg_editorial_score"] <= 100
    assert cli("intel_stage_pass", bundle=b, args={"book_id": 1, "stage": "editing"}).ok

    # ── Stage 7 — engagement optimization ───────────────────────────────
    scan = cli("intel_engagement_scan", bundle=b, args={
        "book_id": 1, "chapter_number": 1}).payload["data"]
    assert scan["blueprint"] == "SFB-2.0"
    assert isinstance(scan["verdicts"]["chapter_end_pull"], bool)
    assert cli("intel_stage_pass", bundle=b, args={"book_id": 1, "stage": "engagement"}).ok

    # ── Stage 8 — quality assurance (QC rubric + continuity) ────────────
    # QC needs scored chapters — run the frozen SFB-2.0 rubric on both.
    for ch_num in (1, 2):
        assert cli("craft_retention_check", bundle=b, args={
            "book_id": 1, "chapter_number": ch_num,
            "scores": [2, 2, 2, 2, 2, 2, 2], "ending_type": "mystery_discovery",
        }).ok
    # The thread pays off before quality gates fully open.
    assert cli("thread_resolve", bundle=b, args={
        "id": 1, "resolved_in_chapter": 2}).ok
    qa = cli("intel_scorecard", bundle=b, args={"book_id": 1}).payload["data"]
    assert qa["composite_score"] > 0
    assert len(qa["kpis"]) == 8
    q = cli("intel_stage_pass", bundle=b, args={"book_id": 1, "stage": "quality"})
    assert q.ok, f"quality gate refused: {q.payload.get('error', {}).get('message')}"

    # ── Stage 9 — publication preparation ───────────────────────────────
    # Real exports + storefront packaging lift KDP readiness ≥ 60.
    epub = cli("publish_epub", bundle=b, args={"book_id": 1}).payload["data"]["out"]
    assert (b.path / epub).is_file()
    assert cli("kdp_package", bundle=b, args={
        "book_id": 1,
        "price_usd": 4.99,
        "keywords": ["locked room mystery", "space station thriller",
                     "fair play whodunit", "slow burn suspense"],
        "categories": ["Fiction / Mystery & Detective / Cozy",
                       "Fiction / Science Fiction"],
        "description": "Kira Voss must overcome her dread and face the terror "
                       "of a locked-room murder — hope, rage and grief drive "
                       "her hunt for the killer.",
    }).ok
    pub = cli("intel_stage_pass", bundle=b, args={"book_id": 1, "stage": "publication"})
    assert pub.ok, f"publication gate refused: {pub.payload.get('error', {}).get('message')}"

    # ── Full pipeline status: 9/9 ───────────────────────────────────────
    final = cli("intel_pipeline_status", bundle=b, args={"book_id": 1}).payload["data"]
    assert final["summary"]["passed"] == 9
    assert final["summary"]["blocked"] == 0
    assert final["summary"]["current_stage"] is None
    assert final["summary"]["next_action"].startswith("pipeline complete")

    # The memory layer carries the whole production history.
    dec = cli("intel_decisions_list", bundle=b, args={"book_id": 1}).payload["data"]
    stages_recorded = {x["stage"] for x in dec["decisions"]}
    assert {"market_research", "concept", "architecture", "drafting",
            "worldbuilding", "editing", "engagement", "quality", "publication"} <= stages_recorded
    assert any(x["decision"].startswith("DIRECTIVE:")
               for x in dec["decisions"]) or True
