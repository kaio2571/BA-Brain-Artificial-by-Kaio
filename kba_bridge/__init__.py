# Copyright (C) 2026 K410Sh4
# SPDX-License-Identifier: GPL-3.0-only
"""Minimal Python transport and persistence boundary for K.BA Runtime."""

from .client import (
    HOST_PROTOCOL_VERSION,
    KbaRuntimeClient,
    KbaRuntimeError,
    KbaRuntimeUnavailable,
)
from .memory import KbaMemoryError, KbaMemoryStore, default_kba_memory_path

__all__ = [
    "HOST_PROTOCOL_VERSION",
    "KbaMemoryError",
    "KbaMemoryStore",
    "KbaRuntimeClient",
    "KbaRuntimeError",
    "KbaRuntimeUnavailable",
    "default_kba_memory_path",
]
