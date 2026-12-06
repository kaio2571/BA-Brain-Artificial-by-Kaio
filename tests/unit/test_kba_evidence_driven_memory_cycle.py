# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import hashlib
import json
from pathlib import Path

import pytest

from kba_bridge import KbaMemoryStore, KbaRuntimeClient, KbaRuntimeError


def _resource_vector(*, cpu: int, ram: int) -> dict[str, int]:
    return {
        "cpu_millis": cpu,
        "ram_bytes": ram,
        "gpu_millis": 0,
        "vram_bytes": 0,
        "npu_units": 0,
    }


def _component(
    component_id: str,
    *,
    ram_bytes: int,
    baseline_quality: float,
) -> dict[str, object]:
    return {
        "id": component_id,
        "name": component_id,
        "kind": "language_model",
        "supported_capabilities": ["reasoning"],
        "context_tags": ["text"],
        "execution_target": "cpu",
        "estimated_cost": _resource_vector(cpu=100, ram=ram_bytes),
        "resource_estimate_available": True,
        "baseline_quality": baseline_quality,
        "enabled": True,
        "metadata": {},
    }


def _runtime_state() -> dict[str, object]:
    """Return one fixed, already-admitted 200-byte RAM planning snapshot."""
    return {
        "network": {
            "capabilities": {
                "reasoning": {
                    "id": "reasoning",
                    "name": "Reasoning",
                    "domain": "cognition",
                    "intent_tags": ["answer"],
                    "context_tags": ["text"],
                    "enabled": True,
                }
            },
            "components": {
                "large-model": _component(
                    "large-model",
                    ram_bytes=180,
                    baseline_quality=0.99,
                ),
                "compact-model": _component(
                    "compact-model",
                    ram_bytes=80,
                    baseline_quality=0.80,
                ),
            },
            "connections": [
                {
                    "from": {"node_type": "capability", "id": "reasoning"},
                    "to": {"node_type": "component", "id": "large-model"},
                    "kind": "supports",
                    "weight": 0.5,
                    "observations": 0,
                    "successes": 0,
                },
                {
                    "from": {"node_type": "capability", "id": "reasoning"},
                    "to": {"node_type": "component", "id": "compact-model"},
                    "kind": "supports",
                    "weight": 0.5,
                    "observations": 0,
                    "successes": 0,
                },
            ],
            "feedback_history": [],
            "version": 7,
        },
        "resources": {
            "total": _resource_vector(cpu=4_000, ram=1_000),
            "available": _resource_vector(cpu=3_000, ram=200),
            "available_targets": ["cpu"],
        },
        "budget": {
            "max": _resource_vector(cpu=1_000, ram=200),
        },
        "available_executors": ["large-model", "compact-model"],
    }


def _request(request_id: str) -> dict[str, object]:
    return {
        "schema_version": 1,
        "request_id": request_id,
        "intent": "answer",
        "context_tags": ["text"],
        "required_capabilities": ["reasoning"],
        "input": {"task": "synthetic reference-check fixture"},
        "max_components": 1,
    }


def _validated_reference() -> str:
    """Build an opaque reference only after the deterministic fixture checks pass."""
    expected = {"completed": True, "value": 42}
    observed = {"completed": True, "value": 42, "ram_bytes": 80}
    assert observed["completed"] is expected["completed"]
    assert observed["value"] == expected["value"]
    assert observed["ram_bytes"] <= 200

    evidence = {
        "schema": "kba.synthetic-independent-validation.v1",
        "validator": "deterministic-reference-check",
        "scenario": "same-request-under-fixed-resource-snapshot",
        "candidate": "compact-model",
        "expected": expected,
        "observed": observed,
        "checks": [
            "execution_completed",
            "exact_output_match",
            "resource_admission_respected",
        ],
    }
    canonical = json.dumps(
        evidence,
        ensure_ascii=False,
        sort_keys=True,
        separators=(",", ":"),
        allow_nan=False,
    )
    return f"sha256:{hashlib.sha256(canonical.encode('utf-8')).hexdigest()}"


def _selected_component(plan: dict[str, object]) -> str:
    selections = plan.get("selections")
    assert isinstance(selections, list) and selections
    selected = selections[0]
    assert isinstance(selected, dict)
    component_id = selected.get("component_id")
    assert isinstance(component_id, str)
    return component_id


def _compact_route(network: dict[str, object]) -> dict[str, object]:
    connections = network["connections"]
    assert isinstance(connections, list)
    matches = [
        item
        for item in connections
        if isinstance(item, dict)
        and item.get("kind") == "supports"
        and item.get("to") == {"node_type": "component", "id": "compact-model"}
    ]
    assert len(matches) == 1
    return matches[0]


def test_validated_feedback_survives_host_restart_and_changes_next_plan(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    repository_root = Path(__file__).resolve().parents[2]
    host_binary = repository_root / "kba" / "target" / "debug" / "kba-runtime-host"
    assert host_binary.is_file(), f"K.BA host binary was not built: {host_binary}"
    monkeypatch.setenv("KBA_RUNTIME_HOST", str(host_binary))

    database = tmp_path / "private" / "cognitive-memory.sqlite3"
    state = _runtime_state()

    # Session 1: the higher-priority component is selected under the admitted snapshot.
    with (
        KbaMemoryStore(database) as memory,
        KbaRuntimeClient(timeout_seconds=5.0, memory_store=memory) as client,
    ):
            client.replace_state(state)
            first_plan = client.plan(_request("same-context-before-feedback"))
            assert _selected_component(first_plan) == "large-model"
            assert memory.load_network() is not None
            assert [item["event_type"] for item in memory.list_events(limit=10)] == [
                "network_synced"
            ]

            # Submit feedback only after the deterministic fixture passes.
            with pytest.raises(KbaRuntimeError) as rejected:
                client.record_feedback(
                    {
                        "capability_id": "reasoning",
                        "component_id": "compact-model",
                        "outcome": "success",
                        "validation_ref": " ",
                        "notes": None,
                    },
                    learning_rate=1.0,
                )
            assert rejected.value.code == "feedback_rejected"
            assert [item["event_type"] for item in memory.list_events(limit=10)] == [
                "network_synced"
            ]

            validation_ref = _validated_reference()
            feedback_payload = {
                "capability_id": "reasoning",
                "component_id": "compact-model",
                "outcome": "success",
                "validation_ref": validation_ref,
                "notes": None,
            }

            # Inject a failure after the Rust host has mutated its in-memory
            # network, but before SQLite commits snapshot, event and ledger state.
            original_commit_feedback = memory.commit_feedback_operation
            failed_once = False

            def fail_first_feedback_persist(
                operation_id: str,
                network: dict[str, object],
                result: dict[str, object],
            ) -> dict[str, object]:
                nonlocal failed_once
                if not failed_once:
                    failed_once = True
                    raise OSError("injected SQLite ledger commit failure")
                return original_commit_feedback(operation_id, network, result)

            monkeypatch.setattr(
                memory,
                "commit_feedback_operation",
                fail_first_feedback_persist,
            )
            with pytest.raises(KbaRuntimeError) as persistence_failure:
                client.record_feedback(feedback_payload, learning_rate=1.0)
            assert persistence_failure.value.code == "memory_persistence_failed"
            assert failed_once is True

            # Planning sees the already-applied in-memory result, but no other
            # mutation may pass until that exact validation event is reconciled.
            same_session_plan = client.plan(_request("same-context-after-feedback"))
            assert _selected_component(same_session_plan) == "compact-model"
            with pytest.raises(KbaRuntimeError) as blocked:
                client.record_feedback(
                    {
                        **feedback_payload,
                        "validation_ref": f"{validation_ref}-different",
                    },
                    learning_rate=1.0,
                )
            assert blocked.value.code == "memory_recovery_required"

            # Repeating the same stable validation identity is a no-op in Rust;
            # the client then completes the already-prepared ledger operation.
            update = client.record_feedback(feedback_payload, learning_rate=1.0)
            assert update["already_applied"] is True
            assert update["previous_weight"] == pytest.approx(1.0)
            assert update["updated_weight"] == pytest.approx(1.0)
            assert update["observations"] == 1

            persisted = memory.load_network()
            assert persisted is not None
            assert persisted["feedback_history"][0]["validation_ref"] == validation_ref
            assert persisted["feedback_history"][0]["notes"] is None
            assert _compact_route(persisted)["weight"] == pytest.approx(1.0)
            assert _compact_route(persisted)["observations"] == 1
            event_types = [item["event_type"] for item in memory.list_events(limit=10)]
            assert event_types[0] == "feedback_reconciled"
            assert "network_synced" in event_types
            assert "feedback_applied" not in event_types

    # Session 2: restore the saved network before synchronizing fresh resources.
    with (
        KbaMemoryStore(database) as restored_memory,
        KbaRuntimeClient(
            timeout_seconds=5.0,
            memory_store=restored_memory,
        ) as client,
    ):
            client.replace_state(state)
            restored_plan = client.plan(_request("same-context-after-restart"))
            assert _selected_component(restored_plan) == "compact-model"

            restored = restored_memory.load_network()
            assert restored is not None
            assert restored["feedback_history"][0]["validation_ref"] == validation_ref
            assert _compact_route(restored)["weight"] == pytest.approx(1.0)
            assert _compact_route(restored)["observations"] == 1

            events = restored_memory.list_events(limit=10)
            assert any(item["event_type"] == "feedback_reconciled" for item in events)
            assert events[0]["event_type"] == "network_synced"


def test_memory_restore_preserves_route_evidence_without_raw_notes(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    repository_root = Path(__file__).resolve().parents[2]
    host_binary = repository_root / "kba" / "target" / "debug" / "kba-runtime-host"
    assert host_binary.is_file()
    monkeypatch.setenv("KBA_RUNTIME_HOST", str(host_binary))

    database = tmp_path / "memory.sqlite3"
    reference = _validated_reference()

    with (
        KbaMemoryStore(database) as memory,
        KbaRuntimeClient(timeout_seconds=5.0, memory_store=memory) as client,
    ):
            client.replace_state(_runtime_state())
            client.record_feedback(
                {
                    "capability_id": "reasoning",
                    "component_id": "compact-model",
                    "outcome": "success",
                    "validation_ref": reference,
                    "notes": "private free-form note must be stripped",
                },
                learning_rate=1.0,
            )
            saved = memory.load_network()
            assert saved is not None
            assert saved["feedback_history"][0]["notes"] is None

    raw_bytes = database.read_bytes()
    assert b"private free-form note must be stripped" not in raw_bytes
