# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

"""Memória cognitiva persistente local da K.BA.

Guarda snapshots de rede e metadados de eventos. Não armazena prompts, respostas
ou conteúdo documental.
"""
from __future__ import annotations

import hashlib
import hmac
import json
import math
import os
import sqlite3
import threading
import uuid

try:
    import fcntl
except ImportError:  # pragma: no cover - non-POSIX platforms fail closed.
    fcntl = None
from datetime import UTC, datetime
from pathlib import Path
from typing import Any, Self

SCHEMA_VERSION = 1  # Snapshot payload schema; kept stable across DB-only migrations.
DATABASE_SCHEMA_VERSION = 2
MAX_EVENTS = 10_000
DEFAULT_NAMESPACE = "default"
SQLITE_INTEGER_MAX = (1 << 63) - 1


class KbaMemoryError(RuntimeError):
    """Falha de integridade, esquema ou persistência da memória cognitiva."""

    def __init__(self, message: str, *, code: str = "memory_error") -> None:
        super().__init__(message)
        self.code = code


def default_kba_memory_path() -> Path:
    root = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
    return root / "ailocal-universal" / "kba" / "cognitive-memory.sqlite3"


def _canonical_json(payload: dict[str, Any]) -> str:
    try:
        return json.dumps(
            payload,
            ensure_ascii=False,
            sort_keys=True,
            separators=(",", ":"),
            allow_nan=False,
        )
    except (TypeError, ValueError) as exc:
        raise KbaMemoryError("Snapshot cognitivo não pode ser serializado com segurança.") from exc


class KbaMemoryStore:
    """Snapshot transacional e event log limitado, privado e validado por hash."""

    def __init__(
        self,
        path: str | Path | None = None,
        *,
        namespace: str = DEFAULT_NAMESPACE,
    ) -> None:
        if not isinstance(namespace, str) or not namespace.strip() or len(namespace) > 128:
            raise ValueError("namespace da memória precisa ser texto não vazio (até 128 chars).")
        self.path = Path(path).expanduser() if path is not None else default_kba_memory_path()
        self.namespace = namespace.strip()
        if path is None:
            legacy_path = self.path.parent.parent / "kia" / "cognitive-memory.sqlite3"
            if not self.path.exists() and legacy_path.is_file():
                self.path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
                os.replace(legacy_path, self.path)
            app_data_directory = self.path.parent.parent
            app_data_directory.mkdir(parents=True, exist_ok=True, mode=0o700)
            os.chmod(app_data_directory, 0o700)
            self.path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            os.chmod(self.path.parent, 0o700)
        else:
            parent_existed = self.path.parent.exists()
            self.path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
            if not parent_existed:
                os.chmod(self.path.parent, 0o700)
        self._lock = threading.RLock()
        self._closed = False
        self._writer_lock_fd: int | None = None
        try:
            self._connection = sqlite3.connect(
                self.path,
                timeout=5.0,
                isolation_level=None,
                check_same_thread=False,
            )
            self._verify_database_integrity()
            self._connection.execute("PRAGMA journal_mode=DELETE")
            self._connection.execute("PRAGMA synchronous=FULL")
            self._connection.execute("PRAGMA foreign_keys=ON")
            self._connection.execute("PRAGMA secure_delete=ON")
            self._initialize()
            os.chmod(self.path, 0o600)
        except KbaMemoryError:
            connection = getattr(self, "_connection", None)
            if connection is not None:
                connection.close()
            raise
        except (OSError, sqlite3.Error) as exc:
            connection = getattr(self, "_connection", None)
            if connection is not None:
                connection.close()
            raise KbaMemoryError(f"Não foi possível inicializar a memória K.BA: {exc}") from exc

    def _verify_database_integrity(self) -> None:
        """Reject a structurally corrupt SQLite database before schema use."""
        try:
            rows = self._connection.execute("PRAGMA integrity_check").fetchall()
        except sqlite3.Error as exc:
            raise KbaMemoryError(
                f"Falha na verificação de integridade do SQLite K.BA: {exc}",
                code="memory_integrity_check_failed",
            ) from exc
        if len(rows) != 1 or rows[0][0] != "ok":
            details = "; ".join(str(row[0]) for row in rows[:5])
            raise KbaMemoryError(
                f"Falha na verificação de integridade do SQLite K.BA: {details}",
                code="memory_integrity_check_failed",
            )

    def _initialize(self) -> None:
        version = int(self._connection.execute("PRAGMA user_version").fetchone()[0])
        if version > DATABASE_SCHEMA_VERSION:
            raise KbaMemoryError(
                f"Banco de memória versão {version} é mais novo que a suportada {DATABASE_SCHEMA_VERSION}."
            )
        self._connection.execute("BEGIN IMMEDIATE")
        try:
            self._connection.execute(
                """
                CREATE TABLE IF NOT EXISTS cognitive_snapshots (
                    namespace TEXT PRIMARY KEY,
                    schema_version INTEGER NOT NULL,
                    network_version INTEGER NOT NULL,
                    payload_sha256 TEXT NOT NULL,
                    payload_json TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                )
                """
            )
            self._connection.execute(
                """
                CREATE TABLE IF NOT EXISTS cognitive_events (
                    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                    event_id TEXT NOT NULL UNIQUE,
                    namespace TEXT NOT NULL,
                    event_type TEXT NOT NULL,
                    network_version INTEGER NOT NULL,
                    payload_sha256 TEXT NOT NULL,
                    payload_json TEXT NOT NULL,
                    created_at TEXT NOT NULL
                )
                """
            )
            self._connection.execute(
                "CREATE INDEX IF NOT EXISTS idx_cognitive_events_namespace "
                "ON cognitive_events(namespace, sequence DESC)"
            )
            self._connection.execute(
                """
                CREATE TABLE IF NOT EXISTS cognitive_feedback_operations (
                    operation_id TEXT PRIMARY KEY,
                    namespace TEXT NOT NULL,
                    validation_ref TEXT NOT NULL,
                    capability_id TEXT NOT NULL,
                    component_id TEXT NOT NULL,
                    outcome TEXT NOT NULL,
                    learning_rate REAL NOT NULL,
                    request_sha256 TEXT NOT NULL,
                    request_json TEXT NOT NULL,
                    expected_network_version INTEGER NOT NULL,
                    capability_sha256 TEXT NOT NULL,
                    component_sha256 TEXT NOT NULL,
                    status TEXT NOT NULL CHECK(status IN ('pending', 'committed', 'rejected')),
                    result_json TEXT,
                    error_code TEXT,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    completed_at TEXT,
                    UNIQUE(namespace, validation_ref, capability_id, component_id)
                )
                """
            )
            self._connection.execute(
                "CREATE INDEX IF NOT EXISTS idx_feedback_operations_pending "
                "ON cognitive_feedback_operations(namespace, status, created_at, operation_id)"
            )
            self._connection.execute(f"PRAGMA user_version={DATABASE_SCHEMA_VERSION}")
            self._connection.execute("COMMIT")
        except sqlite3.Error:
            self._connection.execute("ROLLBACK")
            raise

    @staticmethod
    def _validate_network(
        network: dict[str, Any],
        *,
        allow_free_text_notes: bool = False,
    ) -> int:
        if not isinstance(network, dict):
            raise KbaMemoryError("Snapshot da rede precisa ser um objeto.")
        required = ("capabilities", "components", "connections", "feedback_history", "version")
        if any(key not in network for key in required):
            raise KbaMemoryError("Snapshot não contém todos os campos da rede cognitiva.")
        if (
            not isinstance(network["capabilities"], dict)
            or not isinstance(network["components"], dict)
        ):
            raise KbaMemoryError("Capacidades e componentes precisam ser objetos.")
        if (
            not isinstance(network["connections"], list)
            or not isinstance(network["feedback_history"], list)
        ):
            raise KbaMemoryError("Conexões e feedback precisam ser listas.")
        version = network["version"]
        if isinstance(version, bool) or not isinstance(version, int) or version < 0:
            raise KbaMemoryError("Versão da rede no snapshot é inválida.")

        forbidden_keys = {
            "prompt",
            "raw_prompt",
            "user_input",
            "input_payload",
            "conversation",
            "messages",
            "document_text",
            "raw_content",
        }

        def reject_user_payload(value: Any) -> None:
            if isinstance(value, dict):
                for key, item in value.items():
                    if str(key).casefold() in forbidden_keys:
                        raise KbaMemoryError(
                            "Snapshot contém campo de conteúdo conversacional/documental proibido."
                        )
                    reject_user_payload(item)
            elif isinstance(value, list):
                for item in value:
                    reject_user_payload(item)

        reject_user_payload(network)
        for feedback in network["feedback_history"]:
            if not isinstance(feedback, dict):
                raise KbaMemoryError("Registro de feedback persistido precisa ser objeto.")
            if (
                feedback.get("notes") not in (None, "")
                and not allow_free_text_notes
            ):
                raise KbaMemoryError("Notas livres não podem ser persistidas na memória cognitiva.")
        return version

    def load_network(self) -> dict[str, Any] | None:
        with self._lock:
            if self._closed:
                raise KbaMemoryError("Memória K.BA já foi encerrada.")
            try:
                row = self._connection.execute(
                    "SELECT schema_version, payload_sha256, payload_json "
                    "FROM cognitive_snapshots WHERE namespace = ?",
                    (self.namespace,),
                ).fetchone()
            except sqlite3.Error as exc:
                raise KbaMemoryError(f"Falha ao ler snapshot da memória K.BA: {exc}") from exc
        if row is None:
            return None
        schema_version, expected_digest, payload_json = row
        if schema_version != SCHEMA_VERSION:
            raise KbaMemoryError(
                f"Snapshot usa esquema {schema_version}; suportado {SCHEMA_VERSION}."
            )
        if (
            not isinstance(expected_digest, str)
            or len(expected_digest) != 64
            or not isinstance(payload_json, str)
        ):
            raise KbaMemoryError("Metadados ou conteúdo do snapshot estão corrompidos.")
        actual_digest = hashlib.sha256(payload_json.encode("utf-8")).hexdigest()
        if not hmac.compare_digest(expected_digest, actual_digest):
            raise KbaMemoryError("Hash do snapshot cognitivo diverge; restauração bloqueada.")
        try:
            network = json.loads(payload_json)
        except json.JSONDecodeError as exc:
            raise KbaMemoryError("Snapshot da memória contém JSON inválido.") from exc
        if not isinstance(network, dict):
            raise KbaMemoryError("Snapshot da rede não é um objeto JSON.")
        self._validate_network(network)
        return network

    def save_network(
        self,
        network: dict[str, Any],
        *,
        event_type: str = "network_synced",
    ) -> None:
        if event_type not in {
            "network_synced",
            "network_reconciled",
            "feedback_applied",
            "feedback_reconciled",
            "network_restored",
        }:
            raise ValueError("event_type de memória não reconhecido.")
        # Remove notas livres antes da validação e da serialização; pesos e
        # referências estruturadas permanecem disponíveis para restaurar a plasticidade.
        self._validate_network(network, allow_free_text_notes=True)
        persisted_network = json.loads(_canonical_json(network))
        for feedback in persisted_network["feedback_history"]:
            feedback["notes"] = None
        version = self._validate_network(persisted_network)
        payload_json = _canonical_json(persisted_network)
        digest = hashlib.sha256(payload_json.encode("utf-8")).hexdigest()
        now = datetime.now(UTC).isoformat()
        event_json = _canonical_json(
            {
                "capability_count": len(network["capabilities"]),
                "component_count": len(network["components"]),
                "connection_count": len(network["connections"]),
                "feedback_count": len(network["feedback_history"]),
                "snapshot_sha256": digest,
            }
        )
        with self._lock:
            if self._closed:
                raise KbaMemoryError("Memória K.BA já foi encerrada.")
            self._require_writer_lock()
            try:
                self._connection.execute("BEGIN IMMEDIATE")
                self._connection.execute(
                    """
                    INSERT INTO cognitive_snapshots(
                        namespace, schema_version, network_version, payload_sha256,
                        payload_json, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?)
                    ON CONFLICT(namespace) DO UPDATE SET
                        schema_version=excluded.schema_version,
                        network_version=excluded.network_version,
                        payload_sha256=excluded.payload_sha256,
                        payload_json=excluded.payload_json,
                        updated_at=excluded.updated_at
                    """,
                    (self.namespace, SCHEMA_VERSION, version, digest, payload_json, now),
                )
                self._connection.execute(
                    """
                    INSERT INTO cognitive_events(
                        event_id, namespace, event_type, network_version,
                        payload_sha256, payload_json, created_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        str(uuid.uuid4()),
                        self.namespace,
                        event_type,
                        version,
                        hashlib.sha256(event_json.encode("utf-8")).hexdigest(),
                        event_json,
                        now,
                    ),
                )
                self._connection.execute(
                    """
                    DELETE FROM cognitive_events
                    WHERE namespace = ? AND sequence NOT IN (
                        SELECT sequence FROM cognitive_events
                        WHERE namespace = ? ORDER BY sequence DESC LIMIT ?
                    )
                    """,
                    (self.namespace, self.namespace, MAX_EVENTS),
                )
                self._connection.execute("COMMIT")
                os.chmod(self.path, 0o600)
            except (sqlite3.Error, OSError) as exc:
                try:
                    self._connection.execute("ROLLBACK")
                except sqlite3.Error:
                    pass
                raise KbaMemoryError(f"Falha ao persistir a rede cognitiva: {exc}") from exc


    def acquire_writer_lock(self) -> None:
        """Acquire an OS-released, namespace-scoped single-writer lock."""
        with self._lock:
            if self._closed:
                raise KbaMemoryError("Memória K.BA já foi encerrada.")
            if self._writer_lock_fd is not None:
                raise KbaMemoryError("Este KbaMemoryStore já possui um cliente escritor.")
            if fcntl is None:
                raise KbaMemoryError(
                    "Single-writer interprocesso não está disponível nesta plataforma."
                )
            namespace_hash = hashlib.sha256(self.namespace.encode("utf-8")).hexdigest()[:16]
            canonical_path = self.path.resolve()
            lock_path = canonical_path.with_name(
                f"{canonical_path.name}.{namespace_hash}.writer.lock"
            )
            flags = os.O_CREAT | os.O_RDWR | getattr(os, "O_CLOEXEC", 0)
            descriptor = -1
            try:
                descriptor = os.open(lock_path, flags, 0o600)
                os.fchmod(descriptor, 0o600)
                fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError as exc:
                try:
                    os.close(descriptor)
                except (OSError, UnboundLocalError):
                    pass
                raise KbaMemoryError(
                    "Outro processo já possui o escritor desta memória K.BA."
                ) from exc
            except OSError as exc:
                try:
                    os.close(descriptor)
                except (OSError, UnboundLocalError):
                    pass
                raise KbaMemoryError(
                    f"Não foi possível adquirir o lock escritor da memória K.BA: {exc}"
                ) from exc
            self._writer_lock_fd = descriptor

    def release_writer_lock(self) -> None:
        with self._lock:
            descriptor = self._writer_lock_fd
            self._writer_lock_fd = None
            if descriptor is None:
                return
            try:
                if fcntl is not None:
                    fcntl.flock(descriptor, fcntl.LOCK_UN)
            finally:
                os.close(descriptor)

    def _require_writer_lock(self) -> None:
        if self._writer_lock_fd is None:
            raise KbaMemoryError(
                "Operação do ledger exige o lock escritor exclusivo desta memória."
            )

    @staticmethod
    def _normalise_feedback_request(
        feedback: dict[str, Any],
        learning_rate: float,
    ) -> tuple[dict[str, Any], str, str, str, str]:
        if not isinstance(feedback, dict):
            raise KbaMemoryError("Feedback precisa ser um objeto.")
        capability_id = feedback.get("capability_id")
        component_id = feedback.get("component_id")
        validation_ref = feedback.get("validation_ref")
        outcome = feedback.get("outcome")
        for name, value in (
            ("capability_id", capability_id),
            ("component_id", component_id),
            ("validation_ref", validation_ref),
        ):
            if not isinstance(value, str) or not value.strip() or len(value) > 512:
                error_code = (
                    "feedback_rejected"
                    if name == "validation_ref"
                    else "invalid_feedback_identity"
                )
                raise KbaMemoryError(
                    f"Identidade de feedback inválida: {name}.",
                    code=error_code,
                )
        if not isinstance(outcome, str) or outcome not in {"success", "partial", "failure"}:
            raise KbaMemoryError("Outcome de feedback inválido.")
        if (
            isinstance(learning_rate, bool)
            or not isinstance(learning_rate, (int, float))
            or not math.isfinite(float(learning_rate))
            or not 0.0 < float(learning_rate) <= 1.0
        ):
            raise KbaMemoryError("Learning rate precisa ser finita e estar entre 0 e 1.")
        # Deliberately persist only typed fields; caller-provided notes are discarded.
        minimal_feedback = {
            "capability_id": capability_id,
            "component_id": component_id,
            "outcome": outcome,
            "validation_ref": validation_ref,
            "notes": None,
        }
        request = {
            "feedback": minimal_feedback,
            "learning_rate": float(learning_rate),
        }
        request_json = _canonical_json(request)
        request_sha256 = hashlib.sha256(request_json.encode("utf-8")).hexdigest()
        return (
            request,
            request_sha256,
            validation_ref,
            capability_id,
            component_id,
        )

    @staticmethod
    def _feedback_precondition(
        network: dict[str, Any],
        *,
        capability_id: str,
        component_id: str,
    ) -> tuple[int, str, str]:
        version = KbaMemoryStore._validate_network(
            network,
            allow_free_text_notes=True,
        )
        if version >= SQLITE_INTEGER_MAX:
            raise KbaMemoryError(
                "Versão da rede não permite sucessor inteiro representável no SQLite."
            )
        capabilities = network["capabilities"]
        components = network["components"]
        capability = capabilities.get(capability_id)
        component = components.get(component_id)
        if not isinstance(capability, dict) or not isinstance(component, dict):
            raise KbaMemoryError(
                "Feedback referencia capacidade ou componente ausente na rede atual."
            )
        supported = component.get("supported_capabilities")
        if (
            capability.get("id") != capability_id
            or component.get("id") != component_id
            or capability.get("enabled") is not True
            or component.get("enabled") is not True
            or not isinstance(supported, list)
            or capability_id not in supported
        ):
            raise KbaMemoryError(
                "Endpoints de feedback não correspondem à definição habilitada da rede."
            )
        capability_digest = hashlib.sha256(
            _canonical_json(capability).encode("utf-8")
        ).hexdigest()
        component_digest = hashlib.sha256(
            _canonical_json(component).encode("utf-8")
        ).hexdigest()
        return version, capability_digest, component_digest

    @staticmethod
    def _decode_feedback_operation(row: tuple[Any, ...]) -> dict[str, Any]:
        (
            operation_id,
            validation_ref,
            capability_id,
            component_id,
            outcome,
            learning_rate,
            request_sha256,
            request_json,
            expected_network_version,
            capability_sha256,
            component_sha256,
            status,
            result_json,
            error_code,
            created_at,
            updated_at,
            completed_at,
        ) = row
        if (
            not isinstance(request_json, str)
            or not isinstance(request_sha256, str)
            or not hmac.compare_digest(
                hashlib.sha256(request_json.encode("utf-8")).hexdigest(),
                request_sha256,
            )
        ):
            raise KbaMemoryError(
                "Intenção do ledger de feedback está corrompida; recuperação bloqueada."
            )
        try:
            request = json.loads(request_json)
            result = json.loads(result_json) if result_json is not None else None
        except json.JSONDecodeError as exc:
            raise KbaMemoryError(
                "JSON do ledger de feedback está corrompido; recuperação bloqueada."
            ) from exc
        if not isinstance(request, dict) or (
            result is not None and not isinstance(result, dict)
        ):
            raise KbaMemoryError(
                "Payload do ledger de feedback possui formato inválido."
            )
        feedback = request.get("feedback")
        if (
            set(request) != {"feedback", "learning_rate"}
            or not isinstance(feedback, dict)
            or set(feedback)
            != {
                "capability_id",
                "component_id",
                "outcome",
                "validation_ref",
                "notes",
            }
            or feedback.get("notes") is not None
            or feedback.get("validation_ref") != validation_ref
            or feedback.get("capability_id") != capability_id
            or feedback.get("component_id") != component_id
            or feedback.get("outcome") != outcome
            or request.get("learning_rate") != learning_rate
            or isinstance(learning_rate, bool)
            or not isinstance(learning_rate, (int, float))
            or not math.isfinite(float(learning_rate))
            or not 0.0 < float(learning_rate) <= 1.0
            or request_json != _canonical_json(request)
            or status not in {"pending", "committed", "rejected"}
            or isinstance(expected_network_version, bool)
            or not isinstance(expected_network_version, int)
            or not 0 <= expected_network_version <= 9_223_372_036_854_775_807
            or not all(
                isinstance(value, str)
                and len(value) == 64
                and all(character in "0123456789abcdef" for character in value)
                for value in (capability_sha256, component_sha256)
            )
        ):
            raise KbaMemoryError(
                "Campos do ledger divergem do payload canônico; recuperação bloqueada."
            )
        if status == "committed" and (
            result is None or completed_at is None
        ):
            raise KbaMemoryError(
                "Operação committed não possui resultado/data final; recuperação bloqueada."
            )
        if status == "rejected" and (
            not isinstance(error_code, str) or not error_code or completed_at is None
        ):
            raise KbaMemoryError(
                "Operação rejected não possui código/data final; recuperação bloqueada."
            )
        if status == "pending" and (
            result is not None or error_code is not None or completed_at is not None
        ):
            raise KbaMemoryError(
                "Operação pending contém campos terminais inconsistentes; recuperação bloqueada."
            )
        return {
            "operation_id": operation_id,
            "validation_ref": validation_ref,
            "capability_id": capability_id,
            "component_id": component_id,
            "outcome": outcome,
            "learning_rate": learning_rate,
            "request_sha256": request_sha256,
            "request": request,
            "expected_network_version": expected_network_version,
            "capability_sha256": capability_sha256,
            "component_sha256": component_sha256,
            "status": status,
            "result": result,
            "error_code": error_code,
            "created_at": created_at,
            "updated_at": updated_at,
            "completed_at": completed_at,
        }

    def prepare_feedback_operation(
        self,
        feedback: dict[str, Any],
        learning_rate: float,
        *,
        network: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        """Commit a replayable intent before the host is allowed to mutate."""
        (
            request,
            request_sha256,
            validation_ref,
            capability_id,
            component_id,
        ) = self._normalise_feedback_request(feedback, learning_rate)
        outcome = request["feedback"]["outcome"]
        now = datetime.now(UTC).isoformat()
        with self._lock:
            if self._closed:
                raise KbaMemoryError("Memória K.BA já foi encerrada.")
            self._require_writer_lock()
            try:
                self._connection.execute("BEGIN IMMEDIATE")
                row = self._connection.execute(
                    """
                    SELECT operation_id, validation_ref, capability_id, component_id,
                           outcome, learning_rate, request_sha256, request_json,
                           expected_network_version, capability_sha256, component_sha256,
                           status, result_json, error_code, created_at, updated_at,
                           completed_at
                    FROM cognitive_feedback_operations
                    WHERE namespace = ? AND validation_ref = ?
                      AND capability_id = ? AND component_id = ?
                    """,
                    (self.namespace, validation_ref, capability_id, component_id),
                ).fetchone()
                if row is not None:
                    operation = self._decode_feedback_operation(row)
                    if operation["request_sha256"] != request_sha256:
                        raise KbaMemoryError(
                            "Conflito de identidade: feedback reutilizado com payload diferente."
                        )
                    self._connection.execute("COMMIT")
                    return operation
                pending = self._connection.execute(
                    """
                    SELECT operation_id FROM cognitive_feedback_operations
                    WHERE namespace = ? AND status = 'pending' LIMIT 1
                    """,
                    (self.namespace,),
                ).fetchone()
                if pending is not None:
                    raise KbaMemoryError(
                        "Existe outra intenção de feedback pendente nesta memória.",
                        code="pending_operation_exists",
                    )
                if network is None:
                    raise KbaMemoryError(
                        "A rede atual é obrigatória para preparar uma nova intenção."
                    )
                expected_version, capability_digest, component_digest = (
                    self._feedback_precondition(
                        network,
                        capability_id=capability_id,
                        component_id=component_id,
                    )
                )
                operation_id = str(uuid.uuid4())
                self._connection.execute(
                    """
                    INSERT INTO cognitive_feedback_operations(
                        operation_id, namespace, validation_ref, capability_id,
                        component_id, outcome, learning_rate, request_sha256,
                        request_json, expected_network_version, capability_sha256,
                        component_sha256, status, created_at, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?)
                    """,
                    (
                        operation_id,
                        self.namespace,
                        validation_ref,
                        capability_id,
                        component_id,
                        outcome,
                        float(learning_rate),
                        request_sha256,
                        _canonical_json(request),
                        expected_version,
                        capability_digest,
                        component_digest,
                        now,
                        now,
                    ),
                )
                self._connection.execute("COMMIT")
                return {
                    "operation_id": operation_id,
                    "validation_ref": validation_ref,
                    "capability_id": capability_id,
                    "component_id": component_id,
                    "outcome": outcome,
                    "learning_rate": float(learning_rate),
                    "request_sha256": request_sha256,
                    "request": request,
                    "expected_network_version": expected_version,
                    "capability_sha256": capability_digest,
                    "component_sha256": component_digest,
                    "status": "pending",
                    "result": None,
                    "error_code": None,
                    "created_at": now,
                    "updated_at": now,
                    "completed_at": None,
                }
            except KbaMemoryError:
                try:
                    self._connection.execute("ROLLBACK")
                except sqlite3.Error:
                    pass
                raise
            except sqlite3.Error as exc:
                try:
                    self._connection.execute("ROLLBACK")
                except sqlite3.Error:
                    pass
                raise KbaMemoryError(
                    f"Falha ao registrar intenção durável de feedback: {exc}"
                ) from exc

    def list_pending_feedback_operations(self) -> list[dict[str, Any]]:
        with self._lock:
            if self._closed:
                raise KbaMemoryError("Memória K.BA já foi encerrada.")
            rows = self._connection.execute(
                """
                SELECT operation_id, validation_ref, capability_id, component_id,
                       outcome, learning_rate, request_sha256, request_json,
                       expected_network_version, capability_sha256, component_sha256,
                       status, result_json, error_code, created_at, updated_at,
                       completed_at
                FROM cognitive_feedback_operations
                WHERE namespace = ? AND status = 'pending'
                ORDER BY created_at, operation_id
                """,
                (self.namespace,),
            ).fetchall()
        return [self._decode_feedback_operation(row) for row in rows]

    def commit_feedback_operation(
        self,
        operation_id: str,
        network: dict[str, Any],
        result: dict[str, Any],
    ) -> dict[str, Any]:
        """Atomically commit the network snapshot, event and ledger completion."""
        if not isinstance(operation_id, str) or not operation_id:
            raise KbaMemoryError("operation_id do ledger é inválido.")
        if not isinstance(result, dict):
            raise KbaMemoryError("Resultado de feedback precisa ser um objeto.")
        self._validate_network(network, allow_free_text_notes=True)
        persisted_network = json.loads(_canonical_json(network))
        for feedback in persisted_network["feedback_history"]:
            feedback["notes"] = None
        version = self._validate_network(persisted_network)
        payload_json = _canonical_json(persisted_network)
        digest = hashlib.sha256(payload_json.encode("utf-8")).hexdigest()
        result_json = _canonical_json(result)
        now = datetime.now(UTC).isoformat()
        event_type = (
            "feedback_reconciled"
            if result.get("already_applied") is True
            else "feedback_applied"
        )
        event_json = _canonical_json(
            {
                "operation_id": operation_id,
                "event_type": event_type,
                "capability_count": len(network["capabilities"]),
                "component_count": len(network["components"]),
                "connection_count": len(network["connections"]),
                "feedback_count": len(network["feedback_history"]),
                "snapshot_sha256": digest,
            }
        )
        with self._lock:
            if self._closed:
                raise KbaMemoryError("Memória K.BA já foi encerrada.")
            self._require_writer_lock()
            try:
                self._connection.execute("BEGIN IMMEDIATE")
                row = self._connection.execute(
                    """
                    SELECT operation_id, validation_ref, capability_id, component_id,
                           outcome, learning_rate, request_sha256, request_json,
                           expected_network_version, capability_sha256, component_sha256,
                           status, result_json, error_code, created_at, updated_at,
                           completed_at
                    FROM cognitive_feedback_operations
                    WHERE operation_id = ? AND namespace = ?
                    """,
                    (operation_id, self.namespace),
                ).fetchone()
                if row is None:
                    raise KbaMemoryError("Operação de feedback não existe no ledger.")
                operation = self._decode_feedback_operation(row)
                if operation["status"] == "committed":
                    stored = operation.get("result") or {}
                    self._connection.execute("COMMIT")
                    return stored
                if operation["status"] != "pending":
                    raise KbaMemoryError(
                        "Operação de feedback não está pendente para conclusão."
                    )

                committed_version, capability_sha256, component_sha256 = (
                    self._feedback_precondition(
                        persisted_network,
                        capability_id=operation["capability_id"],
                        component_id=operation["component_id"],
                    )
                )
                if (
                    capability_sha256 != operation["capability_sha256"]
                    or component_sha256 != operation["component_sha256"]
                ):
                    raise KbaMemoryError(
                        "Definição dos endpoints diverge da intenção; commit bloqueado."
                    )
                expected_version = operation["expected_network_version"]
                expected_successor = (
                    expected_version + 1
                    if expected_version < SQLITE_INTEGER_MAX
                    else None
                )
                if expected_successor is None or committed_version != expected_successor:
                    raise KbaMemoryError(
                        "Versão da rede não é o sucessor exato da intenção; commit bloqueado."
                    )
                expected_feedback = operation["request"]["feedback"]
                matching_feedback = [
                    item
                    for item in persisted_network["feedback_history"]
                    if isinstance(item, dict)
                    and item.get("validation_ref") == operation["validation_ref"]
                    and item.get("capability_id") == operation["capability_id"]
                    and item.get("component_id") == operation["component_id"]
                ]
                if len(matching_feedback) != 1:
                    raise KbaMemoryError(
                        "Snapshot não contém exatamente um registro da operação pendente."
                    )
                if matching_feedback[0].get("outcome") != expected_feedback["outcome"]:
                    raise KbaMemoryError(
                        "Outcome do snapshot diverge da intenção de feedback."
                    )
                self._connection.execute(
                    """
                    INSERT INTO cognitive_snapshots(
                        namespace, schema_version, network_version, payload_sha256,
                        payload_json, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?)
                    ON CONFLICT(namespace) DO UPDATE SET
                        schema_version=excluded.schema_version,
                        network_version=excluded.network_version,
                        payload_sha256=excluded.payload_sha256,
                        payload_json=excluded.payload_json,
                        updated_at=excluded.updated_at
                    """,
                    (self.namespace, SCHEMA_VERSION, version, digest, payload_json, now),
                )
                event_id = f"feedback-operation-{operation_id}"
                self._connection.execute(
                    """
                    INSERT INTO cognitive_events(
                        event_id, namespace, event_type, network_version,
                        payload_sha256, payload_json, created_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        event_id,
                        self.namespace,
                        event_type,
                        version,
                        hashlib.sha256(event_json.encode("utf-8")).hexdigest(),
                        event_json,
                        now,
                    ),
                )
                cursor = self._connection.execute(
                    """
                    UPDATE cognitive_feedback_operations
                    SET status = 'committed', result_json = ?, error_code = NULL,
                        updated_at = ?, completed_at = ?
                    WHERE operation_id = ? AND namespace = ? AND status = 'pending'
                    """,
                    (result_json, now, now, operation_id, self.namespace),
                )
                if cursor.rowcount != 1:
                    raise KbaMemoryError("Operação perdeu a propriedade durante o commit.")
                self._connection.execute(
                    """
                    DELETE FROM cognitive_events
                    WHERE namespace = ? AND sequence NOT IN (
                        SELECT sequence FROM cognitive_events
                        WHERE namespace = ? ORDER BY sequence DESC LIMIT ?
                    )
                    """,
                    (self.namespace, self.namespace, MAX_EVENTS),
                )
                self._connection.execute("COMMIT")
                os.chmod(self.path, 0o600)
                return result
            except KbaMemoryError:
                try:
                    self._connection.execute("ROLLBACK")
                except sqlite3.Error:
                    pass
                raise
            except (sqlite3.Error, OSError) as exc:
                try:
                    self._connection.execute("ROLLBACK")
                except sqlite3.Error:
                    pass
                raise KbaMemoryError(
                    f"Falha no commit atômico do feedback cognitivo: {exc}"
                ) from exc

    def reject_feedback_operation(self, operation_id: str, error_code: str) -> None:
        if not isinstance(error_code, str) or not error_code or len(error_code) > 128:
            raise KbaMemoryError("Código de rejeição do feedback é inválido.")
        now = datetime.now(UTC).isoformat()
        with self._lock:
            if self._closed:
                raise KbaMemoryError("Memória K.BA já foi encerrada.")
            self._require_writer_lock()
            try:
                self._connection.execute("BEGIN IMMEDIATE")
                cursor = self._connection.execute(
                    """
                    UPDATE cognitive_feedback_operations
                    SET status = 'rejected', error_code = ?, updated_at = ?,
                        completed_at = ?
                    WHERE operation_id = ? AND namespace = ? AND status = 'pending'
                    """,
                    (error_code, now, now, operation_id, self.namespace),
                )
                if cursor.rowcount != 1:
                    raise KbaMemoryError(
                        "Operação pendente não encontrada para rejeição."
                    )
                self._connection.execute("COMMIT")
            except KbaMemoryError:
                try:
                    self._connection.execute("ROLLBACK")
                except sqlite3.Error:
                    pass
                raise
            except sqlite3.Error as exc:
                try:
                    self._connection.execute("ROLLBACK")
                except sqlite3.Error:
                    pass
                raise KbaMemoryError(
                    f"Falha ao registrar rejeição durável de feedback: {exc}"
                ) from exc

    def list_events(self, *, limit: int = 100) -> list[dict[str, Any]]:
        if isinstance(limit, bool) or not isinstance(limit, int) or not 1 <= limit <= 1000:
            raise ValueError("limit precisa estar entre 1 e 1000.")
        with self._lock:
            if self._closed:
                raise KbaMemoryError("Memória K.BA já foi encerrada.")
            try:
                rows = self._connection.execute(
                    """
                    SELECT sequence, event_id, event_type, network_version,
                           payload_sha256, payload_json, created_at
                    FROM cognitive_events WHERE namespace = ?
                    ORDER BY sequence DESC LIMIT ?
                    """,
                    (self.namespace, limit),
                ).fetchall()
            except sqlite3.Error as exc:
                raise KbaMemoryError(f"Falha ao consultar eventos cognitivos: {exc}") from exc
        events: list[dict[str, Any]] = []
        for row in rows:
            expected_digest, payload_json = row[4], row[5]
            if (
                not isinstance(expected_digest, str)
                or len(expected_digest) != 64
                or not isinstance(payload_json, str)
            ):
                raise KbaMemoryError("Metadados de evento cognitivo estão corrompidos.")
            actual_digest = hashlib.sha256(payload_json.encode("utf-8")).hexdigest()
            if not hmac.compare_digest(expected_digest, actual_digest):
                raise KbaMemoryError("Hash de evento cognitivo diverge; leitura bloqueada.")
            try:
                summary = json.loads(payload_json)
            except json.JSONDecodeError as exc:
                raise KbaMemoryError("Evento cognitivo contém JSON inválido.") from exc
            if not isinstance(summary, dict):
                raise KbaMemoryError("Resumo de evento cognitivo não é um objeto.")
            events.append(
                {
                    "sequence": row[0],
                    "event_id": row[1],
                    "event_type": row[2],
                    "network_version": row[3],
                    "summary": summary,
                    "created_at": row[6],
                }
            )
        return events

    def close(self) -> None:
        with self._lock:
            if self._closed:
                return
            self._closed = True
            self._connection.close()
            self.release_writer_lock()

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()
