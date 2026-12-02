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
import sys

for line in sys.stdin:
    request = json.loads(line)
    kind = request["command"]["type"]
    if kind == "health":
        result = {"service": "kba-cognitive-runtime", "version": "0.4.0"}
    elif kind == "shutdown":
        result = {"shutdown": True}
    elif kind == "inspect":
        result = {"network_version": 1}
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
