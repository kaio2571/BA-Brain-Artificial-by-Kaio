# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only

"""Cliente local JSONL para o processo kba-runtime-host."""

from __future__ import annotations

import hashlib
import json
import os
import queue
import subprocess
import threading
from collections.abc import Sequence
from pathlib import Path
from typing import Any, Self

from .memory import SQLITE_INTEGER_MAX

HOST_PROTOCOL_VERSION = 2
MAX_REQUEST_BYTES = 4 * 1024 * 1024
MAX_LEDGER_PAGE_SIZE = 100


class KbaRuntimeError(RuntimeError):
    """Falha de protocolo ou erro retornado pelo runtime Rust."""

    def __init__(self, message: str, *, code: str = "runtime_error") -> None:
        super().__init__(message)
        self.code = code


class KbaRuntimeUnavailable(KbaRuntimeError):
    """O executável Rust não pôde ser localizado ou iniciado."""


def _resolve_command(
    command: str | Path | Sequence[str] | None,
) -> list[str]:
    if command is not None:
        resolved = [str(command)] if isinstance(command, (str, Path)) else [
            str(part) for part in command
        ]
        if not resolved or not resolved[0]:
            raise KbaRuntimeUnavailable("Comando do K.BA Runtime Host vazio.")
        return resolved

    configured = os.environ.get("KBA_RUNTIME_HOST") or os.environ.get("KIA_RUNTIME_HOST")
    if configured:
        return [configured]

    root = Path(__file__).resolve().parents[1]
    candidates = (
        root / "kba" / "target" / "release" / "kba-runtime-host",
        root / "kba" / "target" / "debug" / "kba-runtime-host",
        root / "kia" / "target" / "release" / "kia-runtime-host",
        root / "kia" / "target" / "debug" / "kia-runtime-host",
    )
    for candidate in candidates:
        if candidate.is_file():
            return [str(candidate)]

    raise KbaRuntimeUnavailable(
        "Executável kba-runtime-host não encontrado. Compile com "
        "'cd kba && cargo build --release --bin kba-runtime-host' e configure "
        "KBA_RUNTIME_HOST com o caminho do executável."
    )


class KbaRuntimeClient:
    """Mantém um processo Rust e serializa chamadas JSONL request/response.

    O cliente é síncrono e thread-safe: apenas uma solicitação fica em voo por vez.
    O stdout do processo é reservado ao protocolo; stderr permanece ligado ao host.

    Quando ``memory_store`` é configurado, a sessão mantém um lock escritor
    exclusivo por namespace. Feedback é preparado como intenção SQLite durável
    antes do dispatch; pendências são reconciliadas após a restauração da rede
    persistida em ``replace_state``, com validação de versão e fingerprints.
    """

    def __init__(
        self,
        command: str | Path | Sequence[str] | None = None,
        *,
        timeout_seconds: float = 15.0,
        memory_store: Any | None = None,
        execution_ledger_path: str | Path | None = None,
    ) -> None:
        if timeout_seconds <= 0:
            raise ValueError("timeout_seconds precisa ser positivo.")
        ledger_path: Path | None = None
        if execution_ledger_path is not None:
            ledger_path = Path(execution_ledger_path)
            if not ledger_path.is_absolute() or not ledger_path.name:
                raise ValueError("execution_ledger_path precisa ser um caminho absoluto para arquivo.")
        self.timeout_seconds = float(timeout_seconds)
        self._memory_store = memory_store
        self._memory_restored = False
        self._state_replaced = False
        self._writer_lock_acquired = False
        self._pending_state_sync_digest: str | None = None
        self._lock = threading.Lock()
        self._responses: queue.Queue[str | None] = queue.Queue()
        self._sequence = 0
        self._closed = False
        try:
            if self._memory_store is not None:
                self._memory_store.acquire_writer_lock()
                self._writer_lock_acquired = True
            executable = _resolve_command(command)
            process_env = os.environ.copy()
            if ledger_path is not None:
                process_env["KBA_EXECUTION_LEDGER_PATH"] = str(ledger_path)
            self._process = subprocess.Popen(
                executable,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=None,
                text=True,
                encoding="utf-8",
                errors="strict",
                bufsize=1,
                close_fds=True,
                env=process_env,
            )
        except Exception as exc:
            self._release_writer_lock()
            if isinstance(exc, KbaRuntimeError):
                raise
            if isinstance(exc, (OSError, ValueError)):
                raise KbaRuntimeUnavailable(
                    f"Não foi possível iniciar kba-runtime-host: {exc}"
                ) from exc
            raise KbaRuntimeError(
                f"Não foi possível adquirir a memória exclusiva da K.BA: {exc}",
                code="memory_writer_lock_failed",
            ) from exc

        assert self._process.stdout is not None
        self._reader = threading.Thread(
            target=self._read_stdout,
            args=(self._process.stdout,),
            name="kba-runtime-stdout",
            daemon=True,
        )
        self._reader.start()
        try:
            health = self._request("health")
            if health.get("service") not in {"kba-cognitive-runtime", "kia-cognitive-runtime"}:
                raise KbaRuntimeError(
                    "O processo respondeu, mas não se identificou como K.BA Runtime Host.",
                    code="invalid_host_identity",
                )
        except Exception:
            self._terminate()
            raise

    def _read_stdout(self, stream: Any) -> None:
        try:
            for line in stream:
                self._responses.put(line)
        finally:
            self._responses.put(None)

    def _request(self, command: str, payload: dict[str, Any] | None = None) -> dict[str, Any]:
        if self._closed:
            raise KbaRuntimeError("K.BA Runtime Client já foi encerrado.", code="client_closed")
        if self._process.poll() is not None:
            raise KbaRuntimeUnavailable(
                f"K.BA Runtime Host encerrou com código {self._process.returncode}.",
                code="host_exited",
            )
        self._sequence += 1
        request_id = f"py-{self._sequence}"
        command_envelope: dict[str, Any] = {"type": command}
        if payload is not None:
            command_envelope["payload"] = payload
        envelope = {
            "protocol_version": HOST_PROTOCOL_VERSION,
            "request_id": request_id,
            "command": command_envelope,
        }

        try:
            encoded = json.dumps(
                envelope,
                ensure_ascii=False,
                separators=(",", ":"),
                allow_nan=False,
            )
        except (TypeError, ValueError) as exc:
            raise KbaRuntimeError(
                f"Payload do comando K.BA não é serializável em JSON: {exc}",
                code="invalid_request_payload",
            ) from exc

        encoded_size = len(encoded.encode("utf-8"))
        if encoded_size > MAX_REQUEST_BYTES:
            raise KbaRuntimeError(
                f"Solicitação excede o limite JSONL de {MAX_REQUEST_BYTES} bytes.",
                code="request_too_large",
            )

        assert self._process.stdin is not None
        try:
            self._process.stdin.write(encoded + "\n")
            self._process.stdin.flush()
        except (BrokenPipeError, OSError, ValueError) as exc:
            raise KbaRuntimeUnavailable(
                f"Falha ao enviar comando ao K.BA Runtime Host: {exc}",
                code="host_write_failed",
            ) from exc

        try:
            line = self._responses.get(timeout=self.timeout_seconds)
        except queue.Empty as exc:
            self._terminate()
            raise KbaRuntimeUnavailable(
                f"K.BA Runtime Host excedeu o timeout de {self.timeout_seconds:g}s.",
                code="host_timeout",
            ) from exc
        if line is None:
            raise KbaRuntimeUnavailable(
                f"K.BA Runtime Host fechou o stdout; código {self._process.poll()}.",
                code="host_eof",
            )
        try:
            response = json.loads(line)
        except json.JSONDecodeError as exc:
            raise KbaRuntimeError(
                "O Runtime Host retornou uma linha que não é JSON válido.",
                code="invalid_host_response",
            ) from exc
        if not isinstance(response, dict):
            raise KbaRuntimeError(
                "O Runtime Host retornou um envelope incompatível.",
                code="invalid_host_response",
            )
        if response.get("protocol_version") != HOST_PROTOCOL_VERSION:
            raise KbaRuntimeError(
                "Versão do protocolo retornada pelo host não é compatível.",
                code="protocol_mismatch",
            )
        if response.get("request_id") != request_id:
            raise KbaRuntimeError(
                "request_id da resposta não corresponde à solicitação enviada.",
                code="response_correlation_failed",
            )
        if response.get("ok") is not True:
            error = response.get("error")
            if isinstance(error, dict):
                raise KbaRuntimeError(
                    str(error.get("message", "Falha não especificada pelo host.")),
                    code=str(error.get("code", "host_error")),
                )
            raise KbaRuntimeError("O host rejeitou a solicitação.", code="host_error")
        result = response.get("result", {})
        if not isinstance(result, dict):
            raise KbaRuntimeError(
                "O host retornou um resultado incompatível.",
                code="invalid_host_result",
            )
        return result

    def health(self) -> dict[str, Any]:
        with self._lock:
            return self._request("health")

    def _persist_network(self, event_type: str) -> None:
        if self._memory_store is None:
            return
        try:
            exported = self._request("export_network")
            network = exported.get("network")
            if not isinstance(network, dict):
                raise TypeError("export_network não retornou uma rede.")
            self._memory_store.save_network(network, event_type=event_type)
        except Exception as exc:
            raise KbaRuntimeError(
                f"Não foi possível persistir a memória cognitiva: {exc}",
                code="memory_persistence_failed",
            ) from exc


    def _release_writer_lock(self) -> None:
        if self._writer_lock_acquired and self._memory_store is not None:
            self._writer_lock_acquired = False
            self._memory_store.release_writer_lock()

    def _export_network(self) -> dict[str, Any]:
        exported = self._request("export_network")
        network = exported.get("network")
        if not isinstance(network, dict):
            raise KbaRuntimeError(
                "export_network não retornou uma rede válida.",
                code="invalid_host_result",
            )
        return network

    @staticmethod
    def _feedback_in_network(
        network: dict[str, Any],
        operation: dict[str, Any],
    ) -> dict[str, Any] | None:
        feedback_payload = operation["request"]["feedback"]
        identity = (
            feedback_payload["validation_ref"],
            feedback_payload["capability_id"],
            feedback_payload["component_id"],
        )
        for existing in network.get("feedback_history", []):
            if not isinstance(existing, dict):
                continue
            existing_identity = (
                existing.get("validation_ref"),
                existing.get("capability_id"),
                existing.get("component_id"),
            )
            if existing_identity == identity:
                if existing.get("outcome") != feedback_payload["outcome"]:
                    raise KbaRuntimeError(
                        "A identidade de feedback já existe com outcome conflitante.",
                        code="feedback_identity_conflict",
                    )
                return existing
        return None

    @staticmethod
    def _already_applied_result(
        network: dict[str, Any],
        operation: dict[str, Any],
    ) -> dict[str, Any]:
        capability_id = operation["capability_id"]
        component_id = operation["component_id"]
        connections = network.get("connections", [])
        weight = 0.5
        observations = 0
        for connection in connections:
            if not isinstance(connection, dict):
                continue
            source = connection.get("from")
            target = connection.get("to")
            if (
                isinstance(source, dict)
                and isinstance(target, dict)
                and source.get("node_type") == "capability"
                and target.get("node_type") == "component"
                and source.get("id") == capability_id
                and target.get("id") == component_id
                and connection.get("kind") == "supports"
            ):
                weight = float(connection.get("weight", 0.5))
                observations = int(connection.get("observations", 0))
                break
        return {
            "previous_weight": weight,
            "updated_weight": weight,
            "observations": observations,
            "already_applied": True,
            "network_version": int(network.get("version", 0)),
        }

    def _apply_feedback_operation(
        self,
        operation: dict[str, Any],
        *,
        network: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        if self._memory_store is None:
            raise KbaRuntimeError(
                "Ledger durável não está configurado.",
                code="memory_unavailable",
            )
        if network is None:
            network = self._export_network()
        try:
            version, capability_digest, component_digest = (
                self._memory_store._feedback_precondition(
                    network,
                    capability_id=operation["capability_id"],
                    component_id=operation["component_id"],
                )
            )
        except Exception as exc:
            raise KbaRuntimeError(
                f"Não foi possível validar a precondição de replay: {exc}",
                code="recovery_conflict",
            ) from exc
        if (
            capability_digest != operation["capability_sha256"]
            or component_digest != operation["component_sha256"]
        ):
            raise KbaRuntimeError(
                "A definição de capacidade/componente mudou desde a avaliação; "
                "a intenção permanece pendente para reconciliação explícita.",
                code="recovery_conflict",
            )

        already_recorded = self._feedback_in_network(network, operation)
        expected_version = int(operation["expected_network_version"])
        expected_successor = (
            expected_version + 1
            if expected_version < SQLITE_INTEGER_MAX
            else None
        )
        if already_recorded is not None:
            if expected_successor is None or version != expected_successor:
                raise KbaRuntimeError(
                    "A versão da rede não corresponde ao sucessor exato da mutação pendente.",
                    code="recovery_conflict",
                )
            result = self._already_applied_result(network, operation)
        else:
            if version != expected_version:
                raise KbaRuntimeError(
                    "A versão da rede mudou desde a preparação do feedback; replay bloqueado.",
                    code="recovery_conflict",
                )
            payload = operation["request"]
            try:
                result = self._request(
                    "record_feedback",
                    {
                        "feedback": payload["feedback"],
                        "learning_rate": payload["learning_rate"],
                    },
                )
            except KbaRuntimeError as exc:
                if exc.code == "feedback_rejected":
                    try:
                        self._memory_store.reject_feedback_operation(
                            operation["operation_id"],
                            exc.code,
                        )
                    except Exception as ledger_error:
                        raise KbaRuntimeError(
                            f"Feedback rejeitado, mas não foi possível persistir a rejeição: {ledger_error}",
                            code="memory_persistence_failed",
                        ) from ledger_error
                raise
            network = self._export_network()

        try:
            return self._memory_store.commit_feedback_operation(
                operation["operation_id"],
                network,
                result,
            )
        except Exception as exc:
            raise KbaRuntimeError(
                f"Feedback aplicado, mas a conclusão durável ainda está pendente: {exc}",
                code="memory_persistence_failed",
            ) from exc

    @staticmethod
    def _require_single_pending_feedback_operation(
        pending: list[dict[str, Any]],
    ) -> None:
        if len(pending) > 1:
            raise KbaRuntimeError(
                "O ledger contém mais de uma intenção pendente no mesmo namespace; "
                "recuperação bloqueada para reconciliação explícita.",
                code="memory_ledger_invariant_violation",
            )

    def _recover_pending_feedback_operations(self) -> None:
        if self._memory_store is None:
            return
        pending = self._memory_store.list_pending_feedback_operations()
        self._require_single_pending_feedback_operation(pending)
        if pending:
            self._apply_feedback_operation(pending[0])

    def replace_state(self, state: dict[str, Any]) -> dict[str, Any]:
        """Restaura plasticidade persistida e sincroniza o estado atual de hardware."""
        try:
            state_json = json.dumps(
                state,
                ensure_ascii=False,
                sort_keys=True,
                separators=(",", ":"),
                allow_nan=False,
            )
        except (TypeError, ValueError) as exc:
            raise KbaRuntimeError(
                f"Estado operacional não é serializável em JSON: {exc}",
                code="invalid_request_payload",
            ) from exc
        state_digest = hashlib.sha256(state_json.encode("utf-8")).hexdigest()

        with self._lock:
            if (
                self._memory_store is not None
                and self._state_replaced
                and self._memory_store.list_pending_feedback_operations()
            ):
                raise KbaRuntimeError(
                    "Há feedback durável pendente; a sincronização de estado está bloqueada.",
                    code="memory_recovery_required",
                )
            if (
                self._pending_state_sync_digest is not None
                and state_digest != self._pending_state_sync_digest
            ):
                raise KbaRuntimeError(
                    "Há uma sincronização de estado ainda não persistida. "
                    "Repita o mesmo estado para reconciliar a memória antes de enviar outro.",
                    code="memory_recovery_required",
                )
            if self._memory_store is not None and not self._memory_restored:
                try:
                    previous_network = self._memory_store.load_network()
                    if previous_network is not None:
                        self._request(
                            "restore_learning",
                            {"network": previous_network},
                        )
                except Exception as exc:
                    raise KbaRuntimeError(
                        f"Não foi possível restaurar a memória cognitiva: {exc}",
                        code="memory_restore_failed",
                    ) from exc
                self._memory_restored = True
            result = self._request("replace_state", {"state": state})
            self._state_replaced = True
            if self._memory_store is not None:
                try:
                    pending = self._memory_store.list_pending_feedback_operations()
                    if pending:
                        self._recover_pending_feedback_operations()
                    else:
                        event_type = (
                            "network_reconciled"
                            if self._pending_state_sync_digest is not None
                            else "network_synced"
                        )
                        try:
                            self._persist_network(event_type)
                        except KbaRuntimeError:
                            self._pending_state_sync_digest = state_digest
                            raise
                except KbaRuntimeError:
                    raise
                except Exception as exc:
                    raise KbaRuntimeError(
                        f"Falha ao reconciliar o ledger de feedback: {exc}",
                        code="memory_recovery_required",
                    ) from exc
                self._pending_state_sync_digest = None
            return result

    def plan(self, request: dict[str, Any]) -> dict[str, Any]:
        """Solicita um plano Rust; não executa inferência nem ferramentas."""
        with self._lock:
            return self._request("plan", {"request": request})

    def record_feedback(
        self,
        feedback: dict[str, Any],
        *,
        learning_rate: float = 0.1,
    ) -> dict[str, Any]:
        with self._lock:
            if self._pending_state_sync_digest is not None:
                raise KbaRuntimeError(
                    "Há uma sincronização de estado ainda não persistida. "
                    "Repita o mesmo estado antes de registrar feedback.",
                    code="memory_recovery_required",
                )
            if self._memory_store is None:
                return self._request(
                    "record_feedback",
                    {"feedback": feedback, "learning_rate": learning_rate},
                )
            try:
                pending = self._memory_store.list_pending_feedback_operations()
            except Exception as exc:
                raise KbaRuntimeError(
                    f"Não foi possível consultar o ledger de feedback: {exc}",
                    code="memory_ledger_unavailable",
                ) from exc
            self._require_single_pending_feedback_operation(pending)
            if pending:
                candidate_identity = (
                    feedback.get("validation_ref"),
                    feedback.get("capability_id"),
                    feedback.get("component_id"),
                ) if isinstance(feedback, dict) else None
                current_identity = (
                    pending[0]["validation_ref"],
                    pending[0]["capability_id"],
                    pending[0]["component_id"],
                )
                if candidate_identity != current_identity:
                    raise KbaRuntimeError(
                        "Há uma intenção de feedback durável pendente; reconcilie a operação anterior antes de aceitar outra.",
                        code="memory_recovery_required",
                    )
            try:
                network = self._export_network()
                operation = self._memory_store.prepare_feedback_operation(
                    feedback,
                    learning_rate,
                    network=network,
                )
            except Exception as exc:
                error_code = (
                    "feedback_rejected"
                    if getattr(exc, "code", None) == "feedback_rejected"
                    else "memory_prepare_failed"
                )
                raise KbaRuntimeError(
                    f"Não foi possível preparar a intenção durável de feedback: {exc}",
                    code=error_code,
                ) from exc
            if operation["status"] == "committed":
                result = dict(operation.get("result") or {})
                result["already_applied"] = True
                return result
            if operation["status"] == "rejected":
                raise KbaRuntimeError(
                    "Esta identidade de feedback foi anteriormente rejeitada.",
                    code=str(operation.get("error_code") or "feedback_rejected"),
                )
            if operation["status"] != "pending":
                raise KbaRuntimeError(
                    "O ledger retornou um estado de feedback desconhecido.",
                    code="memory_ledger_corrupt",
                )
            return self._apply_feedback_operation(operation, network=network)

    @staticmethod
    def _validate_ledger_operation_id(operation_id: str) -> None:
        if (
            not isinstance(operation_id, str)
            or not operation_id
            or len(operation_id) > 128
            or not operation_id.isascii()
            or not all(character.isalnum() or character in "-_.:" for character in operation_id)
        ):
            raise KbaRuntimeError(
                "operation_id precisa conter até 128 caracteres ASCII alfanuméricos ou -_.:.",
                code="ledger_invalid_query",
            )

    @staticmethod
    def _validate_ledger_limit(limit: int) -> None:
        if type(limit) is not int or not 1 <= limit <= MAX_LEDGER_PAGE_SIZE:
            raise KbaRuntimeError(
                f"limit precisa ser um inteiro entre 1 e {MAX_LEDGER_PAGE_SIZE}.",
                code="ledger_invalid_query",
            )

    def ledger_get_operation(self, operation_id: str) -> dict[str, Any]:
        """Consulta uma operação do Ledger sem modificar seu estado."""
        self._validate_ledger_operation_id(operation_id)
        with self._lock:
            return self._request("ledger_get_operation", {"operation_id": operation_id})

    def ledger_recovery_queue(
        self,
        *,
        after_created_at_unix_ms: int | None = None,
        after_operation_id: str | None = None,
        limit: int = 50,
    ) -> dict[str, Any]:
        """Consulta uma página da fila prepared/reconciliation_required."""
        self._validate_ledger_limit(limit)
        if (after_created_at_unix_ms is None) != (after_operation_id is None):
            raise KbaRuntimeError(
                "O cursor da fila exige timestamp e operation_id juntos.",
                code="ledger_invalid_query",
            )
        payload: dict[str, Any] = {"limit": limit}
        if after_created_at_unix_ms is not None and after_operation_id is not None:
            if type(after_created_at_unix_ms) is not int or after_created_at_unix_ms < 0:
                raise KbaRuntimeError(
                    "after_created_at_unix_ms precisa ser um inteiro não negativo.",
                    code="ledger_invalid_query",
                )
            self._validate_ledger_operation_id(after_operation_id)
            payload["after"] = {
                "created_at_unix_ms": after_created_at_unix_ms,
                "operation_id": after_operation_id,
            }
        with self._lock:
            return self._request("ledger_recovery_queue", payload)

    def ledger_list_events(
        self,
        *,
        after_sequence: int = 0,
        limit: int = 50,
    ) -> dict[str, Any]:
        """Consulta uma página de eventos depois de uma sequência exclusiva."""
        self._validate_ledger_limit(limit)
        if type(after_sequence) is not int or after_sequence < 0:
            raise KbaRuntimeError(
                "after_sequence precisa ser um inteiro não negativo.",
                code="ledger_invalid_query",
            )
        with self._lock:
            return self._request(
                "ledger_list_events",
                {"after_sequence": after_sequence, "limit": limit},
            )

    def ledger_startup_lease_recovery(self) -> dict[str, Any]:
        """Retorna o relatório durável de leases interrompidas na inicialização atual."""
        with self._lock:
            return self._request("ledger_startup_lease_recovery")

    def ledger_verify_integrity(self) -> dict[str, Any]:
        """Verifica SQLite, hashes de intenção/receipt e cadeia de eventos."""
        with self._lock:
            return self._request("ledger_verify_integrity")

    def inspect(self) -> dict[str, Any]:
        with self._lock:
            return self._request("inspect")

    def _terminate(self) -> None:
        self._closed = True
        process = getattr(self, "_process", None)
        try:
            if process is None:
                return
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=2.0)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=2.0)
            for stream in (process.stdin, process.stdout):
                if stream is not None:
                    try:
                        stream.close()
                    except OSError:
                        pass
            reader = getattr(self, "_reader", None)
            if reader is not None and reader.is_alive():
                reader.join(timeout=1.0)
        finally:
            self._release_writer_lock()

    def close(self) -> None:
        if self._closed:
            return
        try:
            if self._process.poll() is None:
                try:
                    with self._lock:
                        self._request("shutdown")
                except KbaRuntimeError:
                    # O finally abaixo encerra o processo mesmo quando o protocolo falhou.
                    pass
                try:
                    self._process.wait(timeout=2.0)
                except subprocess.TimeoutExpired:
                    self._process.terminate()
                    try:
                        self._process.wait(timeout=2.0)
                    except subprocess.TimeoutExpired:
                        self._process.kill()
                        self._process.wait(timeout=2.0)
        finally:
            if self._process.poll() is None:
                self._process.terminate()
                try:
                    self._process.wait(timeout=2.0)
                except subprocess.TimeoutExpired:
                    self._process.kill()
                    self._process.wait(timeout=2.0)
            self._closed = True
            for stream in (self._process.stdin, self._process.stdout):
                if stream is not None:
                    try:
                        stream.close()
                    except OSError:
                        pass
            self._reader.join(timeout=1.0)
            self._release_writer_lock()

    def __enter__(self) -> Self:
        return self

    def __exit__(self, *_: object) -> None:
        self.close()
