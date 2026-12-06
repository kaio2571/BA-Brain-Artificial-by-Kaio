# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import hashlib
import json
import os
import sqlite3
import subprocess
import sys
from pathlib import Path

import pytest

from kba_bridge import (
    KbaMemoryError,
    KbaMemoryStore,
    KbaRuntimeClient,
    KbaRuntimeError,
)
from kba_bridge.memory import SQLITE_INTEGER_MAX


def _resource_vector(*, cpu: int, ram: int) -> dict[str, int]:
    return {
        "cpu_millis": cpu,
        "ram_bytes": ram,
        "gpu_millis": 0,
        "vram_bytes": 0,
        "npu_units": 0,
    }


def _state(*, component_name: str = "Local Model") -> dict:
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
                "local-model": {
                    "id": "local-model",
                    "name": component_name,
                    "kind": "language_model",
                    "supported_capabilities": ["reasoning"],
                    "context_tags": ["text"],
                    "execution_target": "cpu",
                    "estimated_cost": _resource_vector(cpu=100, ram=64),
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
            "version": 7,
        },
        "resources": {
            "total": _resource_vector(cpu=4000, ram=1000),
            "available": _resource_vector(cpu=3000, ram=200),
            "available_targets": ["cpu"],
        },
        "budget": {"max": _resource_vector(cpu=1000, ram=200)},
        "available_executors": ["local-model"],
    }


def _feedback(validation_ref: str = "sha256:ledger-crash-fixture") -> dict:
    return {
        "capability_id": "reasoning",
        "component_id": "local-model",
        "outcome": "success",
        "validation_ref": validation_ref,
        "notes": "this free text must never enter the ledger",
    }


def _driver(
    database: Path,
    host_binary: Path,
    mode: str,
    state: dict | None = None,
    feedback: dict | None = None,
) -> subprocess.CompletedProcess[str]:
    repository_root = Path(__file__).resolve().parents[2]
    script = r'''
import json
import os
import signal
import sys
from kba_bridge import KbaMemoryStore, KbaRuntimeClient, KbaRuntimeError

database, mode = sys.argv[1], sys.argv[2]
state = json.loads(sys.argv[3])
feedback = json.loads(sys.argv[4])
store = KbaMemoryStore(database)
client = KbaRuntimeClient(timeout_seconds=5.0, memory_store=store)

if mode == "fail_before_intent_commit":
    client.replace_state(state)
    commands = []
    original_request = client._request
    def record_commands(command, payload=None):
        commands.append(command)
        return original_request(command, payload)
    client._request = record_commands
    store._connection.execute(
        """
        CREATE TEMP TRIGGER reject_feedback_intent
        BEFORE INSERT ON main.cognitive_feedback_operations
        WHEN NEW.status = 'pending'
        BEGIN
            SELECT RAISE(ABORT, 'injected prepare failure');
        END
        """
    )
    try:
        client.record_feedback(feedback, learning_rate=1.0)
    except KbaRuntimeError as error:
        assert error.code == "memory_prepare_failed"
    else:
        raise AssertionError("failed intent insert unexpectedly succeeded")
    assert "record_feedback" not in commands
    network = client._export_network()
    assert network["version"] == 7
    assert network["feedback_history"] == []
    assert store.list_pending_feedback_operations() == []
    assert [event["event_type"] for event in store.list_events(limit=10)] == [
        "network_synced"
    ]
    client.close()
    store.close()
    raise SystemExit(0)

if mode == "transport_error_keeps_intent_pending":
    client.replace_state(state)
    original_request = client._request
    def inject_transport_error(command, payload=None):
        if command == "record_feedback":
            raise KbaRuntimeError("injected ambiguous transport failure", code="transport_error")
        return original_request(command, payload)
    client._request = inject_transport_error
    try:
        client.record_feedback(feedback, learning_rate=1.0)
    except KbaRuntimeError as error:
        assert error.code == "transport_error"
    else:
        raise AssertionError("transport failure was not propagated")
    pending = store.list_pending_feedback_operations()
    assert len(pending) == 1
    network = client._export_network()
    assert network["version"] == 7
    assert network["feedback_history"] == []
    assert store.load_network()["version"] == 7
    client.close()
    store.close()
    raise SystemExit(0)

if mode == "deterministic_rejection_is_durable":
    client.replace_state(state)
    original_request = client._request
    feedback_dispatches = []
    def inject_host_rejection(command, payload=None):
        if command == "record_feedback":
            feedback_dispatches.append(command)
            raise KbaRuntimeError("injected deterministic host rejection", code="feedback_rejected")
        return original_request(command, payload)
    client._request = inject_host_rejection
    for _ in range(2):
        try:
            client.record_feedback(feedback, learning_rate=1.0)
        except KbaRuntimeError as error:
            assert error.code == "feedback_rejected"
        else:
            raise AssertionError("deterministic host rejection was not propagated")
    rows = store._connection.execute(
        """
        SELECT status, error_code
        FROM cognitive_feedback_operations
        WHERE namespace = ?
        """,
        (store.namespace,),
    ).fetchall()
    assert rows == [("rejected", "feedback_rejected")]
    assert feedback_dispatches == ["record_feedback"]
    assert store.list_pending_feedback_operations() == []
    network = client._export_network()
    assert network["version"] == 7
    assert network["feedback_history"] == []
    client.close()
    store.close()
    raise SystemExit(0)

if mode == "reject_applied_feedback_at_expected_version":
    client.replace_state(state)
    network = client._export_network()
    operation = store.prepare_feedback_operation(
        feedback,
        1.0,
        network=network,
    )
    inconsistent = json.loads(json.dumps(network))
    inconsistent["feedback_history"].append(
        {
            "capability_id": feedback["capability_id"],
            "component_id": feedback["component_id"],
            "outcome": feedback["outcome"],
            "validation_ref": feedback["validation_ref"],
            "notes": None,
        }
    )
    # The identity appears as applied, but the network version did not advance.
    try:
        client._apply_feedback_operation(operation, network=inconsistent)
    except KbaRuntimeError as error:
        assert error.code == "recovery_conflict"
    else:
        raise AssertionError("applied feedback at the expected version was accepted")
    pending = store.list_pending_feedback_operations()
    assert len(pending) == 1
    assert pending[0]["operation_id"] == operation["operation_id"]
    assert store.load_network() == network
    client.close()
    store.close()
    raise SystemExit(0)

if mode == "crash_after_prepare":
    client.replace_state(state)
    original_request = client._request
    def stop_before_feedback_dispatch(command, payload=None):
        if command == "record_feedback":
            os.kill(client._process.pid, signal.SIGKILL)
            os._exit(72)
        return original_request(command, payload)
    client._request = stop_before_feedback_dispatch
    client.record_feedback(feedback, learning_rate=1.0)
    os._exit(90)

if mode == "crash_after_host_mutation_before_export":
    client.replace_state(state)
    original_request = client._request
    def mutate_then_stop(command, payload=None):
        result = original_request(command, payload)
        if command == "record_feedback":
            assert result.get("already_applied") is False
            os.kill(client._process.pid, signal.SIGKILL)
            os._exit(77)
        return result
    client._request = mutate_then_stop
    client.record_feedback(feedback, learning_rate=1.0)
    os._exit(91)

if mode == "crash_after_export_before_commit":
    client.replace_state(state)
    original_export = client._export_network
    exported_networks = []
    def tracked_export():
        exported = original_export()
        exported_networks.append(exported)
        return exported
    client._export_network = tracked_export
    def stop_after_export_before_commit(operation_id, network, result):
        assert len(exported_networks) == 2, (
            "expected pre-prepare and post-mutation network exports"
        )
        assert network == exported_networks[-1]
        assert network["version"] == 8
        assert len(network["feedback_history"]) == 1
        assert result.get("already_applied") is False
        os.kill(client._process.pid, signal.SIGKILL)
        os._exit(73)
    store.commit_feedback_operation = stop_after_export_before_commit
    client.record_feedback(feedback, learning_rate=1.0)
    os._exit(92)

if mode == "crash_during_commit":
    client.replace_state(state)
    def hard_crash():
        os.kill(client._process.pid, signal.SIGKILL)
        os._exit(75)
    store._connection.create_function("hard_crash", 0, hard_crash)
    store._connection.execute(
        """
        CREATE TEMP TRIGGER crash_during_feedback_commit
        BEFORE UPDATE OF status ON main.cognitive_feedback_operations
        WHEN NEW.status = 'committed'
        BEGIN
            SELECT hard_crash();
        END
        """
    )
    client.record_feedback(feedback, learning_rate=1.0)
    os._exit(93)

if mode == "crash_after_commit":
    client.replace_state(state)
    original_commit = store.commit_feedback_operation
    def commit_then_stop(*args, **kwargs):
        original_commit(*args, **kwargs)
        os.kill(client._process.pid, signal.SIGKILL)
        os._exit(74)
    store.commit_feedback_operation = commit_then_stop
    client.record_feedback(feedback, learning_rate=1.0)
    os._exit(92)

if mode == "recover":
    client.replace_state(state)
    network = store.load_network()
    assert network is not None
    assert len(network["feedback_history"]) == 1
    assert network["connections"][0]["observations"] == 1
    assert network["version"] == 8
    assert store.list_pending_feedback_operations() == []
    client.close()
    store.close()
    raise SystemExit(0)

if mode == "stale_recovery":
    try:
        client.replace_state(state)
    except KbaRuntimeError as error:
        assert error.code == "recovery_conflict"
        pending = store.list_pending_feedback_operations()
        assert len(pending) == 1
        network = store.load_network()
        assert network is not None
        assert network["version"] == 7
        assert network["feedback_history"] == []
        client.close()
        store.close()
        raise SystemExit(0)
    raise AssertionError("stale endpoint definition was replayed")

if mode == "retry_committed":
    client.replace_state(state)
    before = client._export_network()
    result = client.record_feedback(feedback, learning_rate=1.0)
    after = client._export_network()
    assert result["already_applied"] is True
    assert before["version"] == after["version"] == 8
    assert len(after["feedback_history"]) == 1
    assert after["connections"][0]["observations"] == 1
    client.close()
    store.close()
    raise SystemExit(0)

raise AssertionError("unknown driver mode")
'''
    env = os.environ.copy()
    env["PYTHONPATH"] = str(repository_root) + os.pathsep + env.get("PYTHONPATH", "")
    env["KBA_RUNTIME_HOST"] = str(host_binary)
    return subprocess.run(
        [
            sys.executable,
            "-c",
            script,
            str(database),
            mode,
            json.dumps(state or _state()),
            json.dumps(feedback or _feedback()),
        ],
        cwd=repository_root,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )


def _host_binary() -> Path:
    repository_root = Path(__file__).resolve().parents[2]
    binary = repository_root / "kba" / "target" / "debug" / "kba-runtime-host"
    assert binary.is_file(), f"K.BA host binary was not built: {binary}"
    return binary


def test_database_integrity_is_checked_before_schema_initialization(
    tmp_path: Path,
) -> None:
    database = tmp_path / "corrupt.sqlite3"
    database.write_bytes(b"this is not a valid SQLite database")
    with pytest.raises(KbaMemoryError) as error:
        KbaMemoryStore(database)
    assert error.value.code == "memory_integrity_check_failed"


def test_feedback_prepare_rejects_version_without_sqlite_successor(
    tmp_path: Path,
) -> None:
    database = tmp_path / "version-boundary.sqlite3"
    network = _state()["network"]
    network["version"] = SQLITE_INTEGER_MAX
    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        store.save_network(network)
        with pytest.raises(
            KbaMemoryError,
            match="sucessor inteiro representável",
        ) as error:
            store.prepare_feedback_operation(_feedback(), 1.0, network=network)
        assert error.value.code == "memory_error"
        assert store.list_pending_feedback_operations() == []
        assert store.load_network() == network


@pytest.mark.parametrize(
    ("feedback_override", "learning_rate", "expected_code"),
    [
        ({"capability_id": ""}, 1.0, "invalid_feedback_identity"),
        ({"component_id": "x" * 513}, 1.0, "invalid_feedback_identity"),
        ({"validation_ref": ""}, 1.0, "feedback_rejected"),
        ({"validation_ref": "x" * 513}, 1.0, "feedback_rejected"),
        ({"outcome": "unknown"}, 1.0, "memory_error"),
        ({}, float("nan"), "memory_error"),
        ({}, float("inf"), "memory_error"),
        ({}, -0.1, "memory_error"),
        ({}, 1.1, "memory_error"),
        ({}, True, "memory_error"),
    ],
)
def test_feedback_request_validation_rejects_invalid_fields_before_insert(
    tmp_path: Path,
    feedback_override: dict,
    learning_rate: float,
    expected_code: str,
) -> None:
    database = tmp_path / "invalid-feedback.sqlite3"
    network = _state()["network"]
    candidate = {**_feedback(), **feedback_override}
    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        store.save_network(network)
        with pytest.raises(KbaMemoryError) as error:
            store.prepare_feedback_operation(
                candidate,
                learning_rate,
                network=network,
            )
        assert error.value.code == expected_code
        assert store.list_pending_feedback_operations() == []
        count = store._connection.execute(
            "SELECT COUNT(*) FROM cognitive_feedback_operations"
        ).fetchone()[0]
        assert count == 0


def test_sqlite_durability_pragmas_are_applied(tmp_path: Path) -> None:
    database = tmp_path / "durability-pragmas.sqlite3"
    with KbaMemoryStore(database) as store:
        journal_mode = store._connection.execute(
            "PRAGMA journal_mode"
        ).fetchone()[0]
        synchronous = store._connection.execute(
            "PRAGMA synchronous"
        ).fetchone()[0]
        assert journal_mode.lower() == "delete"
        assert synchronous == 2  # SQLite FULL


def test_database_v1_migrates_to_v2_without_changing_snapshot_events_or_namespaces(
    tmp_path: Path,
) -> None:
    database = tmp_path / "memory.sqlite3"
    networks = {
        "alpha": _state()["network"],
        "beta": _state()["network"],
    }
    networks["beta"]["version"] = 19
    networks["beta"]["components"]["local-model"]["name"] = "Beta Model"
    original_events: dict[str, list[dict]] = {}

    for namespace, network in networks.items():
        with KbaMemoryStore(database, namespace=namespace) as store:
            store.acquire_writer_lock()
            store.save_network(network)
            original_events[namespace] = store.list_events(limit=10)

    # Recreate a v1 database state without changing the already-committed
    # snapshots/events. The v2-only ledger table is absent in this fixture.
    connection = sqlite3.connect(database)
    connection.execute("DROP TABLE cognitive_feedback_operations")
    connection.execute("DROP INDEX IF EXISTS idx_feedback_operations_pending")
    connection.execute("PRAGMA user_version=1")
    connection.commit()
    connection.close()

    for namespace, network in networks.items():
        with KbaMemoryStore(database, namespace=namespace) as migrated:
            assert migrated.load_network() == network
            assert migrated.list_events(limit=10) == original_events[namespace]
            pending_table = migrated._connection.execute(
                "SELECT name FROM sqlite_master "
                "WHERE type='table' AND name='cognitive_feedback_operations'"
            ).fetchone()
            assert pending_table is not None
            assert migrated._connection.execute(
                "PRAGMA user_version"
            ).fetchone()[0] == 2

    if os.name == "posix":
        assert database.stat().st_mode & 0o777 == 0o600


@pytest.mark.skipif(os.name != "posix", reason="Interprocess flock requires POSIX.")
def test_writer_lock_is_enforced_across_independent_processes(tmp_path: Path) -> None:
    database = tmp_path / "memory.sqlite3"
    repository_root = Path(__file__).resolve().parents[2]
    env = os.environ.copy()
    env["PYTHONPATH"] = str(repository_root) + os.pathsep + env.get("PYTHONPATH", "")
    check_script = r"""
import sys
from kba_bridge import KbaMemoryError, KbaMemoryStore

store = KbaMemoryStore(sys.argv[1])
try:
    store.acquire_writer_lock()
except KbaMemoryError:
    print("LOCK_BLOCKED")
    store.close()
    raise SystemExit(0)
print("LOCK_UNEXPECTEDLY_ACQUIRED")
store.close()
raise SystemExit(9)
"""
    acquire_script = r"""
import sys
from kba_bridge import KbaMemoryStore

store = KbaMemoryStore(sys.argv[1])
store.acquire_writer_lock()
print("LOCK_ACQUIRED")
store.close()
"""
    owner = KbaMemoryStore(database)
    owner.acquire_writer_lock()
    blocked = subprocess.run(
        [sys.executable, "-c", check_script, str(database)],
        cwd=repository_root,
        env=env,
        capture_output=True,
        text=True,
        timeout=10,
        check=False,
    )
    assert blocked.returncode == 0, blocked.stdout + blocked.stderr
    assert "LOCK_BLOCKED" in blocked.stdout
    owner.release_writer_lock()

    acquired = subprocess.run(
        [sys.executable, "-c", acquire_script, str(database)],
        cwd=repository_root,
        env=env,
        capture_output=True,
        text=True,
        timeout=10,
        check=False,
    )
    assert acquired.returncode == 0, acquired.stdout + acquired.stderr
    assert "LOCK_ACQUIRED" in acquired.stdout
    # The original store object is stale after releasing the lock.
    with pytest.raises(KbaMemoryError, match="lock escritor"):
        owner.save_network(_state()["network"])
    owner.close()


@pytest.mark.skipif(os.name != "posix", reason="Interprocess flock requires POSIX.")
def test_multiple_pending_operations_fail_closed_before_any_replay(
    tmp_path: Path,
) -> None:
    database = tmp_path / "multiple-pending.sqlite3"
    network = _state()["network"]
    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        store.save_network(network)
        first = store.prepare_feedback_operation(
            _feedback("sha256:first-pending"),
            1.0,
            network=network,
        )

        cursor = store._connection.execute(
            "SELECT * FROM cognitive_feedback_operations WHERE operation_id = ?",
            (first["operation_id"],),
        )
        columns = [column[0] for column in cursor.description]
        second = dict(zip(columns, cursor.fetchone(), strict=True))
        second_request = json.loads(second["request_json"])
        second_validation_ref = "sha256:manually-injected-second-pending"
        second_request["feedback"]["validation_ref"] = second_validation_ref
        second_request_json = json.dumps(
            second_request,
            ensure_ascii=False,
            sort_keys=True,
            separators=(",", ":"),
            allow_nan=False,
        )
        second.update(
            {
                "operation_id": "manually-injected-second-pending",
                "validation_ref": second_validation_ref,
                "request_json": second_request_json,
                "request_sha256": hashlib.sha256(
                    second_request_json.encode("utf-8")
                ).hexdigest(),
            }
        )
        store._connection.execute(
            "INSERT INTO cognitive_feedback_operations ("
            + ", ".join(columns)
            + ") VALUES ("
            + ", ".join("?" for _ in columns)
            + ")",
            [second[column] for column in columns],
        )
        assert len(store.list_pending_feedback_operations()) == 2

        runtime = object.__new__(KbaRuntimeClient)
        runtime._memory_store = store
        applied: list[dict] = []
        runtime._apply_feedback_operation = applied.append
        with pytest.raises(KbaRuntimeError) as error:
            runtime._recover_pending_feedback_operations()
        assert error.value.code == "memory_ledger_invariant_violation"
        assert applied == []
        assert store.load_network() == network
        assert len(store.list_pending_feedback_operations()) == 2


def test_writer_lock_is_exclusive_and_released(tmp_path: Path) -> None:
    database = tmp_path / "memory.sqlite3"
    first = KbaMemoryStore(database)
    second = KbaMemoryStore(database)
    first.acquire_writer_lock()
    try:
        with pytest.raises(KbaMemoryError, match="Outro processo"):
            second.acquire_writer_lock()
    finally:
        first.release_writer_lock()
    second.acquire_writer_lock()
    second.release_writer_lock()
    first.close()
    second.close()


def test_feedback_intent_is_durable_and_commit_is_atomic(tmp_path: Path) -> None:
    database = tmp_path / "memory.sqlite3"
    network = _state()["network"]
    feedback = {
        **_feedback(),
        "prompt": "PRIVATE_PROMPT_MUST_NOT_PERSIST",
        "conversation_content": "PRIVATE_CONVERSATION_MUST_NOT_PERSIST",
        "raw_document": "PRIVATE_RAW_DOCUMENT_MUST_NOT_PERSIST",
    }
    with KbaMemoryStore(database) as store:
        with pytest.raises(KbaMemoryError, match="lock escritor"):
            store.prepare_feedback_operation(feedback, 1.0, network=network)

        store.acquire_writer_lock()
        store.save_network(network)
        operation = store.prepare_feedback_operation(
            feedback,
            1.0,
            network=network,
        )
        with pytest.raises(KbaMemoryError, match="Existe outra intenção") as pending_conflict:
            store.prepare_feedback_operation(
                _feedback("sha256:second-pending-operation"),
                1.0,
                network=network,
            )
        assert pending_conflict.value.code == "pending_operation_exists"
        same_pending_retry = store.prepare_feedback_operation(
            feedback,
            1.0,
            network=network,
        )
        assert same_pending_retry["operation_id"] == operation["operation_id"]
        assert same_pending_retry["status"] == "pending"
        assert operation["status"] == "pending"
        assert operation["expected_network_version"] == 7
        assert operation["capability_sha256"]
        assert operation["component_sha256"]
        assert store.list_pending_feedback_operations()[0]["operation_id"] == operation["operation_id"]

        # The ledger stores only typed replay fields, never caller notes.
        raw_request = json.dumps(operation["request"])
        assert "this free text" not in raw_request
        assert operation["request"]["feedback"]["notes"] is None

        updated = json.loads(json.dumps(network))
        updated["connections"][0]["weight"] = 1.0
        updated["connections"][0]["observations"] = 1
        updated["connections"][0]["successes"] = 1
        updated["feedback_history"].append(
            {
                "capability_id": "reasoning",
                "component_id": "local-model",
                "outcome": "success",
                "validation_ref": feedback["validation_ref"],
                "notes": None,
            }
        )
        updated["version"] = 8
        result = {
            "previous_weight": 0.5,
            "updated_weight": 1.0,
            "observations": 1,
            "already_applied": False,
            "network_version": 8,
        }
        committed = store.commit_feedback_operation(
            operation["operation_id"],
            updated,
            result,
        )
        assert committed == result
        assert store.list_pending_feedback_operations() == []
        assert store.load_network() == updated
        event = store.list_events(limit=1)[0]
        assert event["event_type"] == "feedback_applied"
        assert event["summary"]["operation_id"] == operation["operation_id"]
        database_bytes = database.read_bytes()
        assert b"this free text must never enter the ledger" not in database_bytes
        assert b"PRIVATE_PROMPT_MUST_NOT_PERSIST" not in database_bytes
        assert b"PRIVATE_CONVERSATION_MUST_NOT_PERSIST" not in database_bytes
        assert b"PRIVATE_RAW_DOCUMENT_MUST_NOT_PERSIST" not in database_bytes

        retry = store.prepare_feedback_operation(feedback, 1.0, network=updated)
        assert retry["status"] == "committed"
        assert retry["result"] == result
        with pytest.raises(KbaMemoryError, match="Conflito de identidade"):
            store.prepare_feedback_operation(
                {**feedback, "outcome": "failure"},
                1.0,
                network=updated,
            )
        with pytest.raises(KbaMemoryError, match="Conflito de identidade"):
            store.prepare_feedback_operation(feedback, 0.5, network=updated)

        # The store must reject a stale endpoint definition even if the caller
        # bypasses the client's precondition check and calls commit directly.
        stale_feedback = _feedback("sha256:stale-commit-fixture")
        pending = store.prepare_feedback_operation(
            stale_feedback,
            1.0,
            network=updated,
        )
        changed = json.loads(json.dumps(updated))
        changed["components"]["local-model"]["name"] = "Different definition"
        changed["connections"][0]["weight"] = 1.0
        changed["connections"][0]["observations"] += 1
        changed["connections"][0]["successes"] += 1
        changed["feedback_history"].append(
            {
                "capability_id": "reasoning",
                "component_id": "local-model",
                "outcome": "success",
                "validation_ref": stale_feedback["validation_ref"],
                "notes": None,
            }
        )
        changed["version"] = updated["version"] + 1
        with pytest.raises(KbaMemoryError, match="Definição dos endpoints"):
            store.commit_feedback_operation(
                pending["operation_id"],
                changed,
                {
                    "previous_weight": 1.0,
                    "updated_weight": 1.0,
                    "observations": 2,
                    "already_applied": False,
                    "network_version": changed["version"],
                },
            )
        assert len(store.list_pending_feedback_operations()) == 1
        assert store.load_network() == updated

        # Even a matching feedback-history entry cannot be committed unless
        # the network version advanced exactly once from the prepared version.
        same_version = json.loads(json.dumps(updated))
        same_version["connections"][0]["weight"] = 1.0
        same_version["connections"][0]["observations"] += 1
        same_version["connections"][0]["successes"] += 1
        same_version["feedback_history"].append(
            {
                "capability_id": "reasoning",
                "component_id": "local-model",
                "outcome": "success",
                "validation_ref": stale_feedback["validation_ref"],
                "notes": None,
            }
        )
        assert same_version["version"] == pending["expected_network_version"]
        with pytest.raises(KbaMemoryError, match="sucessor exato"):
            store.commit_feedback_operation(
                pending["operation_id"],
                same_version,
                {
                    "previous_weight": 1.0,
                    "updated_weight": 1.0,
                    "observations": 2,
                    "already_applied": False,
                    "network_version": same_version["version"],
                },
            )
        assert len(store.list_pending_feedback_operations()) == 1
        assert store.load_network() == updated


@pytest.mark.parametrize(
    ("mode", "expected_status"),
    [
        ("transport_error_keeps_intent_pending", "pending"),
        ("deterministic_rejection_is_durable", "rejected"),
    ],
)
def test_apply_error_classification_preserves_durable_intent(
    tmp_path: Path,
    mode: str,
    expected_status: str,
) -> None:
    database = tmp_path / f"{mode}.sqlite3"
    result = _driver(database, _host_binary(), mode)
    assert result.returncode == 0, result.stdout + result.stderr
    with KbaMemoryStore(database) as store:
        rows = store._connection.execute(
            """
            SELECT status, error_code
            FROM cognitive_feedback_operations
            WHERE namespace = ?
            """,
            (store.namespace,),
        ).fetchall()
        assert len(rows) == 1
        assert rows[0][0] == expected_status
        if expected_status == "pending":
            assert rows[0][1] is None
            assert len(store.list_pending_feedback_operations()) == 1
        else:
            assert rows[0][1] == "feedback_rejected"
            assert store.list_pending_feedback_operations() == []


def test_applied_feedback_at_expected_version_is_recovery_conflict(
    tmp_path: Path,
) -> None:
    database = tmp_path / "applied-feedback-wrong-version.sqlite3"
    result = _driver(
        database,
        _host_binary(),
        "reject_applied_feedback_at_expected_version",
    )
    assert result.returncode == 0, result.stdout + result.stderr
    with KbaMemoryStore(database) as store:
        pending = store.list_pending_feedback_operations()
        network = store.load_network()
        assert len(pending) == 1
        assert network is not None
        assert network["version"] == 7
        assert network["feedback_history"] == []


def test_failed_prepare_never_dispatches_host_mutation(tmp_path: Path) -> None:
    database = tmp_path / "prepare-failure.sqlite3"
    result = _driver(database, _host_binary(), "fail_before_intent_commit")
    assert result.returncode == 0, result.stdout + result.stderr
    with KbaMemoryStore(database) as store:
        network = store.load_network()
        assert network is not None
        assert network["version"] == 7
        assert network["feedback_history"] == []
        assert store.list_pending_feedback_operations() == []
        assert [event["event_type"] for event in store.list_events(limit=10)] == [
            "network_synced"
        ]


@pytest.mark.parametrize(
    ("crash_mode", "exit_code"),
    [
        ("crash_after_prepare", 72),
        ("crash_after_host_mutation_before_export", 77),
        ("crash_after_export_before_commit", 73),
        ("crash_during_commit", 75),
    ],
)
def test_process_crash_recovery_replays_feedback_once(
    tmp_path: Path,
    crash_mode: str,
    exit_code: int,
) -> None:
    database = tmp_path / f"{crash_mode}.sqlite3"
    host = _host_binary()
    first = _driver(database, host, crash_mode)
    assert first.returncode == exit_code, first.stdout + first.stderr

    with KbaMemoryStore(database) as store:
        previous = store.load_network()
        assert previous is not None
        assert previous["version"] == 7
        assert previous["feedback_history"] == []
        assert len(store.list_pending_feedback_operations()) == 1

    recovered = _driver(database, host, "recover")
    assert recovered.returncode == 0, recovered.stdout + recovered.stderr

    retried = _driver(database, host, "retry_committed")
    assert retried.returncode == 0, retried.stdout + retried.stderr

    with KbaMemoryStore(database) as store:
        network = store.load_network()
        assert network is not None
        assert network["version"] == 8
        assert len(network["feedback_history"]) == 1
        assert network["connections"][0]["observations"] == 1
        assert store.list_pending_feedback_operations() == []


def test_sqlite_commit_error_rolls_back_snapshot_event_and_ledger(
    tmp_path: Path,
) -> None:
    database = tmp_path / "commit-rollback.sqlite3"
    network = _state()["network"]
    feedback = _feedback()
    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        store.save_network(network)
        operation = store.prepare_feedback_operation(
            feedback,
            1.0,
            network=network,
        )
        updated = json.loads(json.dumps(network))
        updated["connections"][0]["weight"] = 1.0
        updated["connections"][0]["observations"] = 1
        updated["connections"][0]["successes"] = 1
        updated["feedback_history"].append(
            {
                "capability_id": "reasoning",
                "component_id": "local-model",
                "outcome": "success",
                "validation_ref": feedback["validation_ref"],
                "notes": None,
            }
        )
        updated["version"] = 8
        result = {
            "previous_weight": 0.5,
            "updated_weight": 1.0,
            "observations": 1,
            "already_applied": False,
            "network_version": 8,
        }
        store._connection.execute(
            """
            CREATE TRIGGER abort_feedback_completion
            BEFORE UPDATE OF status ON cognitive_feedback_operations
            WHEN NEW.status = 'committed'
            BEGIN
                SELECT RAISE(ABORT, 'injected completion failure');
            END
            """
        )
        with pytest.raises(KbaMemoryError, match="Falha no commit atômico"):
            store.commit_feedback_operation(operation["operation_id"], updated, result)

        assert store.load_network() == network
        assert [event["event_type"] for event in store.list_events(limit=10)] == [
            "network_synced"
        ]
        assert len(store.list_pending_feedback_operations()) == 1

        store._connection.execute("DROP TRIGGER abort_feedback_completion")
        assert store.commit_feedback_operation(
            operation["operation_id"],
            updated,
            result,
        ) == result
        assert store.load_network() == updated
        assert store.list_pending_feedback_operations() == []


def test_committed_identity_survives_event_and_feedback_history_pruning(
    tmp_path: Path,
) -> None:
    database = tmp_path / "identity-retention.sqlite3"
    network = _state()["network"]
    feedback = _feedback("sha256:retained-ledger-tombstone")
    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        store.save_network(network)
        operation = store.prepare_feedback_operation(
            feedback,
            1.0,
            network=network,
        )
        updated = json.loads(json.dumps(network))
        updated["connections"][0]["weight"] = 1.0
        updated["connections"][0]["observations"] = 1
        updated["connections"][0]["successes"] = 1
        updated["feedback_history"].append(
            {
                "capability_id": "reasoning",
                "component_id": "local-model",
                "outcome": "success",
                "validation_ref": feedback["validation_ref"],
                "notes": None,
            }
        )
        updated["version"] = 8
        result = {
            "previous_weight": 0.5,
            "updated_weight": 1.0,
            "observations": 1,
            "already_applied": False,
            "network_version": 8,
        }
        store.commit_feedback_operation(operation["operation_id"], updated, result)

        store._connection.execute(
            "DELETE FROM cognitive_events WHERE event_id = ?",
            (f"feedback-operation-{operation['operation_id']}",),
        )
        pruned_network = json.loads(json.dumps(updated))
        pruned_network["feedback_history"] = []
        store.save_network(pruned_network, event_type="network_synced")

        retry = store.prepare_feedback_operation(
            feedback,
            1.0,
            network=pruned_network,
        )
        assert retry["status"] == "committed"
        assert retry["operation_id"] == operation["operation_id"]
        assert retry["result"] == result
        assert store.list_pending_feedback_operations() == []
        assert store.load_network() == pruned_network


def test_committed_result_survives_crash_before_caller_response(tmp_path: Path) -> None:
    database = tmp_path / "commit-before-response.sqlite3"
    host = _host_binary()
    crashed = _driver(database, host, "crash_after_commit")
    assert crashed.returncode == 74, crashed.stdout + crashed.stderr

    with KbaMemoryStore(database) as store:
        network = store.load_network()
        assert network is not None
        assert network["version"] == 8
        assert len(network["feedback_history"]) == 1
        assert store.list_pending_feedback_operations() == []

    retried = _driver(database, host, "retry_committed")
    assert retried.returncode == 0, retried.stdout + retried.stderr


def test_corrupt_pending_ledger_payload_blocks_recovery(tmp_path: Path) -> None:
    database = tmp_path / "corrupt-ledger.sqlite3"
    network = _state()["network"]
    with KbaMemoryStore(database) as store:
        store.acquire_writer_lock()
        store.save_network(network)
        operation = store.prepare_feedback_operation(
            _feedback(),
            1.0,
            network=network,
        )
        store._connection.execute(
            """
            UPDATE cognitive_feedback_operations
            SET request_json = ?
            WHERE operation_id = ?
            """,
            ('{"tampered":true}', operation["operation_id"]),
        )
        with pytest.raises(KbaMemoryError, match="Intenção do ledger"):
            store.list_pending_feedback_operations()
        assert store.load_network() == network


def test_recovery_refuses_same_id_with_changed_endpoint_definition(
    tmp_path: Path,
) -> None:
    database = tmp_path / "stale-endpoint.sqlite3"
    host = _host_binary()
    crashed = _driver(database, host, "crash_after_prepare")
    assert crashed.returncode == 72, crashed.stdout + crashed.stderr

    changed_state = _state(component_name="Replaced Model Definition")
    result = _driver(
        database,
        host,
        "stale_recovery",
        state=changed_state,
    )
    assert result.returncode == 0, result.stdout + result.stderr

    with KbaMemoryStore(database) as store:
        pending = store.list_pending_feedback_operations()
        assert len(pending) == 1
        network = store.load_network()
        assert network is not None
        assert network["feedback_history"] == []
        assert network["connections"][0]["observations"] == 0
