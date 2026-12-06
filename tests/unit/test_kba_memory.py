# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import json
import os
import sqlite3
import sys
from pathlib import Path

import pytest

from kba_bridge import (
    KbaMemoryError,
    KbaMemoryStore,
    KbaRuntimeClient,
    KbaRuntimeError,
    default_kba_memory_path,
)


def sample_network(version: int = 3) -> dict:
    return {
        "capabilities": {},
        "components": {},
        "connections": [],
        "feedback_history": [],
        "version": version,
    }





def feedback_network(version: int = 7) -> dict:
    return {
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
            "local-model": {
                "id": "local-model",
                "name": "Local Model",
                "kind": "language_model",
                "supported_capabilities": ["reasoning"],
                "context_tags": ["text"],
                "execution_target": "cpu",
                "estimated_cost": {
                    "cpu_millis": 100,
                    "ram_bytes": 64,
                    "gpu_millis": 0,
                    "vram_bytes": 0,
                    "npu_units": 0,
                },
                "resource_estimate_available": True,
                "baseline_quality": 0.5,
                "enabled": True,
                "metadata": {},
            }
        },
        "connections": [
            {
                "from": {"node_type": "capability", "id": "reasoning"},
                "to": {"node_type": "component", "id": "local-model"},
                "kind": "supports",
                "weight": 0.5,
                "observations": 0,
                "successes": 0,
            }
        ],
        "feedback_history": [],
        "version": version,
    }

def fake_host(path: Path, log_path: Path) -> list[str]:
    path.write_text(
        """#!/usr/bin/env python3
import json
import sys

state = None
restored = None
log_path = sys.argv[1]

for line in sys.stdin:
    request = json.loads(line)
    command = request["command"]
    kind = command["type"]
    with open(log_path, "a", encoding="utf-8") as stream:
        stream.write(kind + "\\n")

    if kind == "health":
        result = {
            "service": "kba-cognitive-runtime",
            "version": "0.4.0",
            "protocol_version": 2
        }
    elif kind == "restore_learning":
        restored = command["payload"]["network"]
        result = {"network_version": restored["version"]}
    elif kind == "replace_state":
        state = command["payload"]["state"]
        if restored is not None:
            state["network"]["feedback_history"] = restored["feedback_history"]
            state["network"]["version"] = max(
                state["network"]["version"], restored["version"]
            )
        result = {"network_version": state["network"]["version"]}
    elif kind == "export_network":
        result = {"network": state["network"]}
    elif kind == "record_feedback":
        payload = command["payload"]
        feedback = payload["feedback"]
        network = state["network"]
        for connection in network["connections"]:
            if (
                connection["from"] == {"node_type": "capability", "id": feedback["capability_id"]}
                and connection["to"] == {"node_type": "component", "id": feedback["component_id"]}
                and connection["kind"] == "supports"
            ):
                previous_weight = connection["weight"]
                target = {"success": 1.0, "partial": 0.5, "failure": 0.0}[feedback["outcome"]]
                connection["weight"] = max(0.0, min(
                    1.0,
                    previous_weight + payload["learning_rate"] * (target - previous_weight)
                ))
                connection["observations"] += 1
                if feedback["outcome"] == "success":
                    connection["successes"] += 1
                break
        network["feedback_history"].append({**feedback, "notes": None})
        network["version"] += 1
        result = {
            "previous_weight": previous_weight,
            "updated_weight": connection["weight"],
            "observations": connection["observations"],
            "already_applied": False,
            "network_version": network["version"]
        }
    elif kind == "shutdown":
        result = {"shutdown": True}
    else:
        result = {}

    print(json.dumps({
        "protocol_version": 2,
        "request_id": request["request_id"],
        "ok": True,
        "result": result
    }), flush=True)
    if kind == "shutdown":
        break
""",
        encoding="utf-8",
    )
    path.chmod(0o700)
    return [sys.executable, str(path), str(log_path)]


def test_memory_store_round_trips_snapshots_and_appends_metadata_only_events(
    tmp_path: Path,
) -> None:
    database = tmp_path / "private" / "memory.sqlite3"
    network = sample_network()

    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        assert store.load_network() is None
        store.save_network(network, event_type="network_synced")
        store.save_network(network, event_type="feedback_applied")
        store.save_network(network, event_type="feedback_reconciled")
        store.save_network(network, event_type="network_reconciled")
        assert store.load_network() == network
        events = store.list_events(limit=10)
        assert [event["event_type"] for event in events] == [
            "network_reconciled",
            "feedback_reconciled",
            "feedback_applied",
            "network_synced",
        ]
        assert events[0]["summary"]["feedback_count"] == 0

    if os.name == "posix":
        assert database.stat().st_mode & 0o777 == 0o600
        assert database.parent.stat().st_mode & 0o777 == 0o700


def test_memory_store_rejects_corrupted_snapshot_hash(tmp_path: Path) -> None:
    database = tmp_path / "memory.sqlite3"
    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        store.save_network(sample_network())

    connection = sqlite3.connect(database)
    connection.execute(
        "UPDATE cognitive_snapshots SET payload_sha256 = ?",
        ("0" * 64,),
    )
    connection.commit()
    connection.close()

    with (
        KbaMemoryStore(database) as store,
        pytest.raises(KbaMemoryError, match="Hash do snapshot"),
    ):
        store.load_network()


def test_memory_store_rejects_corrupted_event_hash(tmp_path: Path) -> None:
    database = tmp_path / "memory.sqlite3"
    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        store.save_network(sample_network())

    connection = sqlite3.connect(database)
    connection.execute(
        "UPDATE cognitive_events SET payload_sha256 = ?",
        ("0" * 64,),
    )
    connection.commit()
    connection.close()

    with (
        KbaMemoryStore(database) as store,
        pytest.raises(KbaMemoryError, match="Hash de evento cognitivo"),
    ):
        store.list_events()


def test_memory_store_rejects_invalid_network_contract(tmp_path: Path) -> None:
    with (
        KbaMemoryStore(tmp_path / "memory.sqlite3") as store,
        pytest.raises(KbaMemoryError, match="Snapshot não contém"),
    ):
        store.save_network({"version": 1})


def test_runtime_client_persists_network_and_feedback_events(tmp_path: Path) -> None:
    database = tmp_path / "memory.sqlite3"
    store = KbaMemoryStore(database)
    log = tmp_path / "host.log"
    command = fake_host(tmp_path / "fake-host.py", log)
    network = feedback_network(version=7)

    with KbaRuntimeClient(command, timeout_seconds=2.0, memory_store=store) as client:
        client.replace_state({"network": network, "available_executors": []})
        client.record_feedback(
            {
                "capability_id": "reasoning",
                "component_id": "local-model",
                "outcome": "success",
                "validation_ref": "independent-test-1",
                "notes": "validated",
            }
        )

    commands = log.read_text(encoding="utf-8").splitlines()
    assert commands == [
        "health",
        "replace_state",
        "export_network",
        "export_network",
        "record_feedback",
        "export_network",
        "shutdown",
    ]
    persisted = store.load_network()
    assert persisted is not None
    assert persisted["version"] == network["version"] + 1
    assert len(persisted["feedback_history"]) == 1
    assert persisted["connections"][0]["weight"] == pytest.approx(0.55)
    assert store.list_events(limit=10)[0]["event_type"] == "feedback_applied"
    store.close()


def test_runtime_client_reconciles_failed_state_sync_before_other_mutations(
    tmp_path: Path,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    database = tmp_path / "memory.sqlite3"
    log = tmp_path / "host.log"
    state = {"network": sample_network(version=7), "available_executors": []}
    with KbaMemoryStore(database) as store:
        original_save_network = store.save_network
        failed_once = False

        def fail_first_state_persist(
            network: dict,
            *,
            event_type: str = "network_synced",
        ) -> None:
            nonlocal failed_once
            if event_type == "network_synced" and not failed_once:
                failed_once = True
                raise OSError("injected state snapshot failure")
            original_save_network(network, event_type=event_type)

        monkeypatch.setattr(store, "save_network", fail_first_state_persist)
        with KbaRuntimeClient(
            fake_host(tmp_path / "fake-host.py", log),
            timeout_seconds=2.0,
            memory_store=store,
        ) as client:
            with pytest.raises(KbaRuntimeError) as failed:
                client.replace_state(state)
            assert failed.value.code == "memory_persistence_failed"
            assert failed_once is True

            with pytest.raises(KbaRuntimeError) as blocked_state:
                client.replace_state(
                    {"network": sample_network(version=8), "available_executors": []}
                )
            assert blocked_state.value.code == "memory_recovery_required"

            with pytest.raises(KbaRuntimeError) as blocked_feedback:
                client.record_feedback(
                    {
                        "capability_id": "reasoning",
                        "component_id": "local-model",
                        "outcome": "success",
                        "validation_ref": "state-sync-pending-feedback",
                        "notes": None,
                    }
                )
            assert blocked_feedback.value.code == "memory_recovery_required"

            # The same state is repeatable; its retry exports the current host
            # snapshot and commits a distinct reconciliation event.
            client.replace_state(state)
            persisted = store.load_network()
            assert persisted is not None
            assert persisted["version"] == 7
            assert [event["event_type"] for event in store.list_events(limit=10)] == [
                "network_reconciled"
            ]

        assert log.read_text(encoding="utf-8").splitlines() == [
            "health",
            "replace_state",
            "export_network",
            "replace_state",
            "export_network",
            "shutdown",
        ]


def test_runtime_client_restores_persisted_network_before_fresh_state(tmp_path: Path) -> None:
    database = tmp_path / "memory.sqlite3"
    store = KbaMemoryStore(database)
    persisted = sample_network(version=11)
    persisted["feedback_history"] = [
        {
            "capability_id": "reasoning",
            "component_id": "local-model",
            "outcome": "success",
            "validation_ref": "persisted-validation",
            "notes": None,
        }
    ]
    store.acquire_writer_lock()
    store.save_network(persisted)
    store.release_writer_lock()

    log = tmp_path / "second-host.log"
    command = fake_host(tmp_path / "second-host.py", log)
    with KbaRuntimeClient(command, timeout_seconds=2.0, memory_store=store) as client:
        client.replace_state(
            {"network": sample_network(version=1), "available_executors": []}
        )

    commands = log.read_text(encoding="utf-8").splitlines()
    assert commands[:4] == [
        "health",
        "restore_learning",
        "replace_state",
        "export_network",
    ]
    restored = store.load_network()
    assert restored is not None
    assert restored["version"] == 11
    assert restored["feedback_history"] == persisted["feedback_history"]
    store.close()


def test_memory_database_rejects_chat_and_document_payload_fields(tmp_path: Path) -> None:
    database = tmp_path / "memory.sqlite3"
    unsafe = sample_network()
    unsafe["components"] = {
        "component-1": {
            "id": "component-1",
            "metadata": {"prompt": "PRIVATE_CHAT_PROMPT_DO_NOT_PERSIST"},
        }
    }
    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        with pytest.raises(KbaMemoryError, match="conteúdo conversacional"):
            store.save_network(unsafe)
        store.save_network(sample_network())

    raw_database = database.read_bytes()
    assert b"PRIVATE_CHAT_PROMPT_DO_NOT_PERSIST" not in raw_database
    connection = sqlite3.connect(database)
    event_payloads = [
        row[0] for row in connection.execute("SELECT payload_json FROM cognitive_events")
    ]
    connection.close()
    assert event_payloads
    assert "PRIVATE_CHAT_PROMPT_DO_NOT_PERSIST" not in json.dumps(event_payloads)


def test_memory_store_strips_free_text_feedback_notes(tmp_path: Path) -> None:
    network = sample_network(version=4)
    network["feedback_history"] = [
        {
            "capability_id": "reasoning",
            "component_id": "local-model",
            "outcome": "success",
            "validation_ref": "independent-validation-4",
            "notes": "PRIVATE_CHAT_PROMPT_DO_NOT_PERSIST",
        }
    ]

    with KbaMemoryStore(tmp_path / "memory.sqlite3") as store:
        store.acquire_writer_lock()
        store.save_network(network)
        persisted = store.load_network()

    assert persisted is not None
    assert persisted["feedback_history"][0]["notes"] is None


@pytest.mark.skipif(os.name != "posix", reason="Permissões POSIX não se aplicam.")
def test_custom_existing_directory_permissions_are_not_modified(tmp_path: Path) -> None:
    directory = tmp_path / "caller-owned"
    directory.mkdir()
    directory.chmod(0o750)
    with KbaMemoryStore(directory / "memory.sqlite3"):
        pass
    assert directory.stat().st_mode & 0o777 == 0o750


def test_default_memory_path_migrates_legacy_kia_database(tmp_path, monkeypatch):
    xdg = tmp_path / "xdg"
    legacy_path = xdg / "ailocal-universal" / "kia" / "cognitive-memory.sqlite3"
    legacy_network = sample_network(version=7)
    with KbaMemoryStore(legacy_path) as legacy_store:
        legacy_store.acquire_writer_lock()
        legacy_store.save_network(legacy_network)

    monkeypatch.setenv("XDG_DATA_HOME", str(xdg))
    expected_path = xdg / "ailocal-universal" / "kba" / "cognitive-memory.sqlite3"
    assert default_kba_memory_path() == expected_path

    with KbaMemoryStore() as migrated_store:
        assert migrated_store.load_network() == legacy_network

    assert expected_path.is_file()
    assert not legacy_path.exists()
