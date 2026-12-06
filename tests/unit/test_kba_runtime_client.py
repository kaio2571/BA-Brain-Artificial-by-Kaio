# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

from __future__ import annotations

import sys
from pathlib import Path

import pytest

from kba_bridge.client import KbaRuntimeClient, KbaRuntimeError, KbaRuntimeUnavailable


def _fake_host(path: Path) -> list[str]:
    path.write_text(
        """#!/usr/bin/env python3
import json
import os
import sys

for line in sys.stdin:
    request = json.loads(line)
    kind = request["command"]["type"]
    if kind == "health":
        result = {
            "service": "kba-cognitive-runtime",
            "version": "0.4.0",
            "ledger_path_configured": bool(os.environ.get("KBA_EXECUTION_LEDGER_PATH")),
        }
    elif kind == "shutdown":
        result = {"shutdown": True}
    elif kind == "inspect":
        result = {"network_version": 1}
    elif kind == "ledger_get_operation":
        result = {"operation": {"intent": {"operation_id": request["command"]["payload"]["operation_id"]}}}
    elif kind == "ledger_recovery_queue":
        result = {"operations": [], "next_cursor": None}
    elif kind == "ledger_startup_lease_recovery":
        result = {"records": [], "interrupted_count": 0}
    elif kind == "ledger_list_events":
        result = {"events": [], "next_after_sequence": None}
    elif kind == "ledger_verify_integrity":
        result = {"integrity": "verified"}
    elif kind == "echo":
        result = request["command"].get("payload", {})
    else:
        result = None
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
    return [sys.executable, str(path)]


def test_client_starts_persistent_process_correlates_requests_and_shuts_down(
    tmp_path: Path,
) -> None:
    command = _fake_host(tmp_path / "fake-host.py")

    with KbaRuntimeClient(command, timeout_seconds=2.0) as client:
        assert client.health()["service"] == "kba-cognitive-runtime"
        assert client._request("echo", {"value": "á"}).get("value") == "á"
        assert client.inspect()["network_version"] == 1

    assert client._closed is True
    assert client._process.poll() == 0


def test_client_rejects_oversized_utf8_request_without_desynchronizing_host(
    tmp_path: Path,
) -> None:
    command = _fake_host(tmp_path / "bounded-host.py")
    with KbaRuntimeClient(command, timeout_seconds=2.0) as client:
        with pytest.raises(KbaRuntimeError) as error:
            client._request("echo", {"value": "é" * (2 * 1024 * 1024 + 1)})
        assert error.value.code == "request_too_large"
        assert client._request("echo", {"value": "still-aligned"}) == {
            "value": "still-aligned"
        }


def test_client_rejects_non_json_request_payload(tmp_path: Path) -> None:
    command = _fake_host(tmp_path / "json-host.py")
    with KbaRuntimeClient(command, timeout_seconds=2.0) as client:
        with pytest.raises(KbaRuntimeError) as error:
            client._request("echo", {"value": object()})
        assert error.value.code == "invalid_request_payload"
        assert client.health()["service"] == "kba-cognitive-runtime"


def test_client_rejects_missing_executable() -> None:
    with pytest.raises(KbaRuntimeUnavailable):
        KbaRuntimeClient("/definitely/not/a/kba-runtime-host")


def test_client_rejects_incompatible_or_malformed_host_response(
    tmp_path: Path,
) -> None:
    script = tmp_path / "bad-host.py"
    script.write_text(
        """#!/usr/bin/env python3
import json
import sys
for line in sys.stdin:
    request = json.loads(line)
    print(json.dumps({
        "protocol_version": 99,
        "request_id": request["request_id"],
        "ok": True,
        "result": {}
    }), flush=True)
""",
        encoding="utf-8",
    )
    script.chmod(0o700)

    with pytest.raises(KbaRuntimeError, match="Versão do protocolo"):
        KbaRuntimeClient([sys.executable, str(script)], timeout_seconds=2.0)


def test_client_ledger_queries_and_explicit_path_configuration(tmp_path: Path) -> None:
    command = _fake_host(tmp_path / "ledger-host.py")
    ledger_path = (tmp_path / "private-state" / "execution-ledger.sqlite3").resolve()

    with KbaRuntimeClient(
        command,
        timeout_seconds=2.0,
        execution_ledger_path=ledger_path,
    ) as client:
        health = client.health()
        assert health["ledger_path_configured"] is True
        operation = client.ledger_get_operation("operation-001")
        assert operation["operation"]["intent"]["operation_id"] == "operation-001"

        queue = client.ledger_recovery_queue(limit=25)
        assert queue == {"operations": [], "next_cursor": None}
        events = client.ledger_list_events(after_sequence=10, limit=20)
        assert events == {"events": [], "next_after_sequence": None}
        lease_recovery = client.ledger_startup_lease_recovery()
        assert lease_recovery == {"records": [], "interrupted_count": 0}
        assert client.ledger_verify_integrity() == {"integrity": "verified"}


def test_client_ledger_queries_validate_ids_cursors_and_limits(tmp_path: Path) -> None:
    command = _fake_host(tmp_path / "ledger-validation-host.py")
    with KbaRuntimeClient(command, timeout_seconds=2.0) as client:
        with pytest.raises(KbaRuntimeError) as invalid_id:
            client.ledger_get_operation("contains spaces")
        assert invalid_id.value.code == "ledger_invalid_query"

        with pytest.raises(KbaRuntimeError) as incomplete_cursor:
            client.ledger_recovery_queue(after_operation_id="op-1")
        assert incomplete_cursor.value.code == "ledger_invalid_query"

        with pytest.raises(KbaRuntimeError) as invalid_cursor:
            client.ledger_recovery_queue(
                after_created_at_unix_ms=-1,
                after_operation_id="op-1",
            )
        assert invalid_cursor.value.code == "ledger_invalid_query"

        with pytest.raises(KbaRuntimeError) as invalid_limit:
            client.ledger_list_events(limit=101)
        assert invalid_limit.value.code == "ledger_invalid_query"

        with pytest.raises(KbaRuntimeError) as invalid_sequence:
            client.ledger_list_events(after_sequence=-1)
        assert invalid_sequence.value.code == "ledger_invalid_query"


def test_client_rejects_relative_ledger_database_path(tmp_path: Path) -> None:
    command = _fake_host(tmp_path / "relative-path-host.py")
    with pytest.raises(ValueError, match="caminho absoluto"):
        KbaRuntimeClient(
            command,
            timeout_seconds=2.0,
            execution_ledger_path="relative/execution-ledger.sqlite3",
        )
