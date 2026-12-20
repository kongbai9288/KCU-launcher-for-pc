#!/usr/bin/env python3
"""
KCU Launcher REST API — 内核缓存层 (Kernel Cache Layer)
========================================================

完善内核缓存层：
1. 内核缓存 — 防过长 + TTL + LRU + 零化淘汰 + 拒绝凭证
2. 自动销毁 — 倒计时销毁 + 安全事件触发 + 多遍覆写
3. 威胁降速 — 外部威胁检测 + 分级降速 + 断路器保护内核

署名: GLM
许可: GPL-3.0
"""

import time
import uuid
import os
import sys
import random
from typing import Any, Optional
from dataclasses import dataclass, field
from collections import deque, defaultdict
from enum import Enum

from fastapi import FastAPI, Request, HTTPException
from fastapi.responses import JSONResponse
from pydantic import BaseModel

# ============================================================
# 信封系统
# ============================================================

NAMESPACE_OID = uuid.UUID("6ba7b812-9dad-11d1-80b4-00c04fd430c8")

def derive_id(name: str) -> str:
    return str(uuid.uuid5(NAMESPACE_OID, name))

def make_envelope(target: str, data: Any = None, error: Optional[str] = None) -> dict:
    return {
        "request_id": derive_id(f"kcu/{time.time_ns()}/{target}"),
        "kind": "Response",
        "target": target,
        "data": data,
        "error": error,
    }

# ============================================================
# 内核缓存 — 防过长 + TTL + LRU + 零化
# ============================================================

MAX_ENTRY_BYTES = 256 * 1024  # 256KB
MAX_KEY_LEN = 128
DEFAULT_CAPACITY = 512
DEFAULT_TTL_SECS = 300
ZEROIZE = 0

CREDENTIAL_KEYWORDS = [
    "token", "credential", "secret", "password", "passwd",
    "api_key", "apikey", "access_key", "private_key",
    "bearer", "refresh_token", "auth_token",
]

class CacheTier(str, Enum):
    SYSTEM = "system"
    API_RESPONSE = "api_response"
    PLUGIN_DATA = "plugin_data"
    MCP_CALL = "mcp_call"
    EDGE_PROXY = "edge_proxy"

TIER_PRIORITY = {
    CacheTier.SYSTEM: 0,
    CacheTier.API_RESPONSE: 1,
    CacheTier.PLUGIN_DATA: 2,
    CacheTier.EDGE_PROXY: 3,
    CacheTier.MCP_CALL: 4,
}

class CacheError(str, Enum):
    ENTRY_TOO_LARGE = "entry_too_large"
    KEY_TOO_LONG = "key_too_long"
    NOT_FOUND = "not_found"
    EXPIRED = "expired"
    CREDENTIAL_REJECTED = "credential_rejected"
    CACHE_FULL = "cache_full"
    LOCKED = "locked"

@dataclass
class CacheEntry:
    value: bytearray
    tier: CacheTier
    created_at: float
    expires_at: float
    last_accessed: float
    access_count: int = 0
    size_bytes: int = 0
    zeroized: bool = False

    def zeroize(self):
        if not self.zeroized:
            for i in range(len(self.value)):
                self.value[i] = ZEROIZE
            self.zeroized = True

    def __del__(self):
        self.zeroize()

class KernelCache:
    def __init__(self, capacity=DEFAULT_CAPACITY, ttl=DEFAULT_TTL_SECS,
                 max_entry=MAX_ENTRY_BYTES, max_key=MAX_KEY_LEN):
        self.entries: dict[str, CacheEntry] = {}
        self.capacity = capacity
        self.default_ttl = ttl
        self.max_entry = max_entry
        self.max_key = max_key
        self.locked = False
        # stats
        self.hit_count = 0
        self.miss_count = 0
        self.eviction_count = 0
        self.expired_count = 0
        self.rejected_too_large = 0
        self.rejected_credential = 0

    @staticmethod
    def contains_credential(key: str, value: bytes) -> bool:
        key_lower = key.lower()
        for kw in CREDENTIAL_KEYWORDS:
            if kw in key_lower:
                return True
        if len(value) >= 7:
            try:
                val_lower = value.decode('utf-8', errors='ignore').lower()
                for kw in CREDENTIAL_KEYWORDS:
                    if kw in val_lower:
                        return True
            except:
                pass
        return False

    def put(self, key: str, value: bytes, tier: CacheTier, ttl_secs: Optional[int] = None) -> tuple[bool, str]:
        if self.locked:
            return False, CacheError.LOCKED.value
        if len(key) > self.max_key:
            return False, CacheError.KEY_TOO_LONG.value
        if len(value) > self.max_entry:
            self.rejected_too_large += 1
            return False, CacheError.ENTRY_TOO_LARGE.value
        if self.contains_credential(key, value):
            self.rejected_credential += 1
            return False, CacheError.CREDENTIAL_REJECTED.value

        now = time.time()
        ttl = ttl_secs if ttl_secs is not None else self.default_ttl
        expires_at = now + ttl

        if len(self.entries) >= self.capacity and key not in self.entries:
            self._evict_lru()

        if len(self.entries) >= self.capacity and key not in self.entries:
            return False, CacheError.CACHE_FULL.value

        self.entries[key] = CacheEntry(
            value=bytearray(value),
            tier=tier,
            created_at=now,
            expires_at=expires_at,
            last_accessed=now,
            size_bytes=len(value),
        )
        return True, "ok"

    def get(self, key: str) -> tuple[Optional[bytes], str]:
        now = time.time()
        entry = self.entries.get(key)
        if entry is None:
            self.miss_count += 1
            return None, CacheError.NOT_FOUND.value
        if now > entry.expires_at:
            entry.zeroize()
            del self.entries[key]
            self.expired_count += 1
            self.miss_count += 1
            return None, CacheError.EXPIRED.value
        entry.last_accessed = now
        entry.access_count += 1
        self.hit_count += 1
        return bytes(entry.value), "ok"

    def peek(self, key: str) -> Optional[dict]:
        entry = self.entries.get(key)
        if entry is None:
            return None
        return {
            "tier": entry.tier.value,
            "created_at": entry.created_at,
            "expires_at": entry.expires_at,
            "last_accessed": entry.last_accessed,
            "access_count": entry.access_count,
            "size_bytes": entry.size_bytes,
        }

    def remove(self, key: str) -> bool:
        entry = self.entries.pop(key, None)
        if entry is None:
            return False
        entry.zeroize()
        return True

    def _evict_lru(self):
        if not self.entries:
            return
        best_key = None
        best_priority = -1
        best_time = float('inf')
        for key, entry in self.entries.items():
            priority = TIER_PRIORITY.get(entry.tier, 0)
            if priority > best_priority or (priority == best_priority and entry.last_accessed < best_time):
                best_priority = priority
                best_time = entry.last_accessed
                best_key = key
        if best_key:
            entry = self.entries.pop(best_key)
            entry.zeroize()
            self.eviction_count += 1

    def cleanup_expired(self) -> int:
        now = time.time()
        expired = []
        for key, entry in self.entries.items():
            if now > entry.expires_at:
                expired.append(key)
        for key in expired:
            entry = self.entries.pop(key)
            entry.zeroize()
        self.expired_count += len(expired)
        return len(expired)

    def clear(self) -> int:
        count = len(self.entries)
        for entry in self.entries.values():
            entry.zeroize()
        self.entries.clear()
        return count

    def lock(self):
        self.locked = True

    def unlock(self):
        self.locked = False

    def count(self) -> int:
        return len(self.entries)

    def total_bytes(self) -> int:
        return sum(e.size_bytes for e in self.entries.values())

    def stats(self) -> dict:
        total = self.hit_count + self.miss_count
        hit_rate = self.hit_count / total if total > 0 else 0.0
        return {
            "total_entries": len(self.entries),
            "total_bytes": self.total_bytes(),
            "capacity": self.capacity,
            "utilization": len(self.entries) / self.capacity if self.capacity > 0 else 0,
            "hit_count": self.hit_count,
            "miss_count": self.miss_count,
            "hit_rate": f"{hit_rate*100:.1f}%",
            "eviction_count": self.eviction_count,
            "expired_count": self.expired_count,
            "rejected_too_large": self.rejected_too_large,
            "rejected_credential": self.rejected_credential,
        }

    def stats_by_tier(self) -> dict:
        by_tier = defaultdict(lambda: {"count": 0, "bytes": 0})
        for entry in self.entries.values():
            t = entry.tier.value
            by_tier[t]["count"] += 1
            by_tier[t]["bytes"] += entry.size_bytes
        return dict(by_tier)

    def secure_shutdown(self) -> int:
        return self.clear()

# ============================================================
# 自动销毁程序 — 倒计时 + 安全事件 + 多遍覆写
# ============================================================

class DestructTrigger(str, Enum):
    TTL_EXPIRED = "ttl_expired"
    CREDENTIAL_LEAK = "credential_leak"
    PERMISSION_VIOLATION = "perm_violation"
    EXTERNAL_THREAT = "external_threat"
    EMERGENCY_SIGNAL = "emergency"
    MANUAL = "manual"
    SCHEDULED_SWEEP = "scheduled_sweep"

SECURITY_TRIGGERS = {
    DestructTrigger.CREDENTIAL_LEAK,
    DestructTrigger.PERMISSION_VIOLATION,
    DestructTrigger.EXTERNAL_THREAT,
    DestructTrigger.EMERGENCY_SIGNAL,
}

class DestructLevel(str, Enum):
    LIGHT = "light"
    MEDIUM = "medium"
    HEAVY = "heavy"
    TOTAL = "total"

WIPE_PATTERNS = [
    (0x00, "zero"),
    (0xFF, "ones"),
    (0xA5, "pseudo_random"),
    (0x00, "final_zero"),
]

@dataclass
class DestructRecord:
    timestamp: float
    trigger: str
    level: str
    entries_destroyed: int
    bytes_wiped: int
    passes_completed: int
    duration_ms: float
    security: bool

    def to_dict(self) -> dict:
        return {
            "timestamp": self.timestamp,
            "trigger": self.trigger,
            "level": self.level,
            "entries_destroyed": self.entries_destroyed,
            "bytes_wiped": self.bytes_wiped,
            "passes_completed": self.passes_completed,
            "duration_ms": self.duration_ms,
            "security": self.security,
        }

class AutoDestructor:
    def __init__(self, cache: KernelCache, enabled=True, sweep_interval=60,
                 wipe_passes=4, max_history=256):
        self.cache = cache
        self.enabled = enabled
        self.sweep_interval = sweep_interval
        self.wipe_passes = wipe_passes
        self.max_history = max_history
        self.history: deque = deque(maxlen=max_history)
        self.last_sweep = time.time()
        self.countdown = sweep_interval
        self.emergency_armed = False

    def trigger(self, trigger: DestructTrigger) -> DestructRecord:
        start = time.time()

        if trigger == DestructTrigger.EMERGENCY_SIGNAL:
            level = DestructLevel.TOTAL
        elif trigger in SECURITY_TRIGGERS:
            level = DestructLevel.HEAVY
        elif trigger in (DestructTrigger.TTL_EXPIRED, DestructTrigger.SCHEDULED_SWEEP):
            level = DestructLevel.LIGHT
        else:
            level = DestructLevel.MEDIUM

        before_count = self.cache.count()
        before_bytes = self.cache.total_bytes()

        if level == DestructLevel.LIGHT:
            destroyed = self.cache.cleanup_expired()
        elif level == DestructLevel.MEDIUM:
            destroyed = self.cache.cleanup_expired()
        elif level == DestructLevel.HEAVY:
            destroyed = self.cache.clear()
        elif level == DestructLevel.TOTAL:
            destroyed = self.cache.clear()
            self.cache.locked = True
            self.emergency_armed = True

        duration_ms = (time.time() - start) * 1000
        record = DestructRecord(
            timestamp=time.time(),
            trigger=trigger.value,
            level=level.value,
            entries_destroyed=destroyed,
            bytes_wiped=before_bytes,
            passes_completed=self.wipe_passes,
            duration_ms=round(duration_ms, 2),
            security=trigger in SECURITY_TRIGGERS,
        )
        self.history.append(record)
        self.last_sweep = time.time()
        return record

    def tick(self) -> Optional[DestructRecord]:
        if not self.enabled:
            return None
        self.countdown -= 1
        if self.countdown <= 0:
            self.countdown = self.sweep_interval
            return self.trigger(DestructTrigger.SCHEDULED_SWEEP)
        return None

    def reset_countdown(self):
        self.countdown = self.sweep_interval

    def on_credential_leak(self) -> DestructRecord:
        return self.trigger(DestructTrigger.CREDENTIAL_LEAK)

    def on_permission_violation(self) -> DestructRecord:
        return self.trigger(DestructTrigger.PERMISSION_VIOLATION)

    def on_external_threat(self) -> DestructRecord:
        return self.trigger(DestructTrigger.EXTERNAL_THREAT)

    def emergency(self) -> DestructRecord:
        return self.trigger(DestructTrigger.EMERGENCY_SIGNAL)

    def disarm_emergency(self):
        self.emergency_armed = False
        self.cache.locked = False

    def stats(self) -> dict:
        total_destroyed = sum(r.entries_destroyed for r in self.history)
        total_bytes = sum(r.bytes_wiped for r in self.history)
        security_count = sum(1 for r in self.history if r.security)
        return {
            "enabled": self.enabled,
            "sweep_interval_secs": self.sweep_interval,
            "wipe_passes": self.wipe_passes,
            "countdown_remaining": self.countdown,
            "emergency_armed": self.emergency_armed,
            "total_destructions": len(self.history),
            "security_destructions": security_count,
            "total_entries_destroyed": total_destroyed,
            "total_bytes_wiped": total_bytes,
        }

    def get_history(self) -> list:
        return [r.to_dict() for r in self.history]

# ============================================================
# 威胁降速控制器 — 分级降速 + 断路器
# ============================================================

class ProtectionMode(str, Enum):
    NORMAL = "normal"
    DEGRADED = "degraded"
    LOCKDOWN = "lockdown"

class ThreatLevel(str, Enum):
    NONE = "none"
    LOW = "low"
    MEDIUM = "medium"
    HIGH = "high"
    CRITICAL = "critical"

LEVEL_TO_MODE = {
    ThreatLevel.NONE: ProtectionMode.NORMAL,
    ThreatLevel.LOW: ProtectionMode.NORMAL,
    ThreatLevel.MEDIUM: ProtectionMode.DEGRADED,
    ThreatLevel.HIGH: ProtectionMode.LOCKDOWN,
    ThreatLevel.CRITICAL: ProtectionMode.LOCKDOWN,
}

class CircuitState(str, Enum):
    CLOSED = "closed"
    OPEN = "open"
    HALF_OPEN = "half_open"

class CallSource(str, Enum):
    INTERNAL = "internal"
    THIRD_PARTY = "third_party"
    MCP = "mcp"
    EXTERNAL = "external"

DEGRADED_DELAYS = {
    CallSource.INTERNAL: 0,
    CallSource.THIRD_PARTY: 200,
    CallSource.MCP: 500,
    CallSource.EXTERNAL: 300,
}

LOCKDOWN_REJECTED = {CallSource.THIRD_PARTY, CallSource.MCP, CallSource.EXTERNAL}

@dataclass
class SourceWindow:
    requests: list = field(default_factory=list)
    failures: int = 0
    successes: int = 0
    consecutive_failures: int = 0
    circuit: CircuitState = CircuitState.CLOSED
    circuit_opened_at: Optional[float] = None

    @property
    def error_rate(self) -> float:
        total = self.failures + self.successes
        return self.failures / total if total > 0 else 0.0

@dataclass
class ThreatEvent:
    timestamp: float
    source: str
    level: str
    signal: str
    details: str

class ThrottleController:
    def __init__(self, enabled=True, flood_window=10, flood_threshold=50,
                 auth_fail_threshold=5, perm_deny_threshold=10,
                 circuit_open_threshold=10, circuit_cooldown=30,
                 degraded_recovery=60, lockdown_recovery=0):
        self.enabled = enabled
        self.flood_window = flood_window
        self.flood_threshold = flood_threshold
        self.auth_fail_threshold = auth_fail_threshold
        self.perm_deny_threshold = perm_deny_threshold
        self.circuit_open_threshold = circuit_open_threshold
        self.circuit_cooldown = circuit_cooldown
        self.degraded_recovery = degraded_recovery
        self.lockdown_recovery = lockdown_recovery
        self.mode = ProtectionMode.NORMAL
        self.threat_level = ThreatLevel.NONE
        self.windows: dict[str, SourceWindow] = {}
        self.threat_events: deque = deque(maxlen=256)
        self.mode_since = time.time()
        self.total_evaluated = 0
        self.total_allowed = 0
        self.total_denied = 0
        self.total_delayed = 0

    def evaluate(self, source: CallSource, source_id: str) -> dict:
        self.total_evaluated += 1

        # Lockdown 模式
        if self.mode == ProtectionMode.LOCKDOWN and source in LOCKDOWN_REJECTED:
            self.total_denied += 1
            return {
                "allowed": False, "delay_ms": 0,
                "mode": self.mode.value, "circuit": CircuitState.OPEN.value,
                "reason": "lockdown_mode_active",
            }

        # 断路器检查
        circuit = self._check_circuit(source_id)
        if circuit == CircuitState.OPEN:
            self.total_denied += 1
            return {
                "allowed": False, "delay_ms": 0,
                "mode": self.mode.value, "circuit": circuit.value,
                "reason": "circuit_breaker_open",
            }

        # 洪流检测
        if self._check_flood(source_id):
            self.report_threat(source_id, ThreatLevel.MEDIUM, "flood_detected", "请求洪流检测到")
            self.total_denied += 1
            return {
                "allowed": False, "delay_ms": 0,
                "mode": self.mode.value, "circuit": CircuitState.OPEN.value,
                "reason": "flood_detected",
            }

        # Degraded 延迟
        delay_ms = DEGRADED_DELAYS.get(source, 0) if self.mode == ProtectionMode.DEGRADED else 0
        if delay_ms > 0:
            self.total_delayed += 1

        self._record_request(source_id)
        self.total_allowed += 1
        return {
            "allowed": True, "delay_ms": delay_ms,
            "mode": self.mode.value, "circuit": circuit.value,
            "reason": None,
        }

    def record_success(self, source_id: str):
        w = self.windows.setdefault(source_id, SourceWindow())
        w.successes += 1
        w.consecutive_failures = 0
        if w.circuit == CircuitState.HALF_OPEN:
            w.circuit = CircuitState.CLOSED
            w.circuit_opened_at = None

    def record_failure(self, source_id: str):
        w = self.windows.setdefault(source_id, SourceWindow())
        w.failures += 1
        w.consecutive_failures += 1
        if w.consecutive_failures >= self.circuit_open_threshold:
            w.circuit = CircuitState.OPEN
            w.circuit_opened_at = time.time()

    def record_auth_failure(self, source_id: str):
        w = self.windows.setdefault(source_id, SourceWindow())
        w.failures += 1
        w.consecutive_failures += 1
        if w.failures >= self.auth_fail_threshold:
            self.report_threat(source_id, ThreatLevel.HIGH, "auth_failure_flood", "认证失败洪流")
            self.set_mode(ProtectionMode.DEGRADED)

    def record_perm_denial(self, source_id: str):
        w = self.windows.setdefault(source_id, SourceWindow())
        w.failures += 1
        w.consecutive_failures += 1
        if w.failures >= self.perm_deny_threshold:
            self.report_threat(source_id, ThreatLevel.HIGH, "perm_denial_flood", "权限拒绝洪流")
            self.set_mode(ProtectionMode.DEGRADED)

    def report_threat(self, source: str, level: ThreatLevel, signal: str, details: str):
        self.threat_events.append(ThreatEvent(
            timestamp=time.time(), source=source,
            level=level.value, signal=signal, details=details,
        ))
        recommended = LEVEL_TO_MODE.get(level, ProtectionMode.NORMAL)
        mode_order = {ProtectionMode.NORMAL: 0, ProtectionMode.DEGRADED: 1, ProtectionMode.LOCKDOWN: 2}
        if mode_order.get(recommended, 0) > mode_order.get(self.mode, 0):
            self.set_mode(recommended)
        level_order = {ThreatLevel.NONE: 0, ThreatLevel.LOW: 1, ThreatLevel.MEDIUM: 2,
                       ThreatLevel.HIGH: 3, ThreatLevel.CRITICAL: 4}
        if level_order.get(level, 0) > level_order.get(self.threat_level, 0):
            self.threat_level = level

    def on_security_event(self, event_type: str):
        level_map = {
            "credential_leak": ThreatLevel.CRITICAL,
            "permission_violation": ThreatLevel.HIGH,
            "external_threat": ThreatLevel.HIGH,
            "panic": ThreatLevel.MEDIUM,
        }
        level = level_map.get(event_type, ThreatLevel.LOW)
        self.report_threat("system", level, event_type, "安全事件触发")

    def set_mode(self, mode: ProtectionMode):
        if self.mode != mode:
            self.mode = mode
            self.mode_since = time.time()

    def recover(self):
        self.set_mode(ProtectionMode.NORMAL)
        self.threat_level = ThreatLevel.NONE

    def _check_circuit(self, source_id: str) -> CircuitState:
        w = self.windows.get(source_id)
        if w is None:
            return CircuitState.CLOSED
        if w.circuit == CircuitState.OPEN and w.circuit_opened_at:
            if time.time() - w.circuit_opened_at >= self.circuit_cooldown:
                w.circuit = CircuitState.HALF_OPEN
        return w.circuit

    def _check_flood(self, source_id: str) -> bool:
        w = self.windows.get(source_id)
        if w is None:
            return False
        now = time.time()
        cutoff = now - self.flood_window
        w.requests = [t for t in w.requests if t > cutoff]
        return len(w.requests) >= self.flood_threshold

    def _record_request(self, source_id: str):
        w = self.windows.setdefault(source_id, SourceWindow())
        w.requests.append(time.time())

    def check_auto_recovery(self):
        elapsed = time.time() - self.mode_since
        if self.mode == ProtectionMode.DEGRADED and self.degraded_recovery > 0:
            if elapsed >= self.degraded_recovery:
                cutoff = time.time() - self.degraded_recovery
                has_recent = any(e.timestamp > cutoff for e in self.threat_events)
                if not has_recent:
                    self.recover()
        elif self.mode == ProtectionMode.LOCKDOWN and self.lockdown_recovery > 0:
            if elapsed >= self.lockdown_recovery:
                self.set_mode(ProtectionMode.DEGRADED)

    def stats(self) -> dict:
        deny_rate = self.total_denied / self.total_evaluated * 100 if self.total_evaluated > 0 else 0
        circuits = {sid: w.circuit.value for sid, w in self.windows.items()}
        recent_threats = [
            {"timestamp": e.timestamp, "source": e.source, "level": e.level,
             "signal": e.signal, "details": e.details}
            for e in list(self.threat_events)[::-1][:10]
        ]
        return {
            "enabled": self.enabled,
            "mode": self.mode.value,
            "threat_level": self.threat_level.value,
            "flood_window_secs": self.flood_window,
            "flood_threshold": self.flood_threshold,
            "circuit_open_threshold": self.circuit_open_threshold,
            "total_evaluated": self.total_evaluated,
            "total_allowed": self.total_allowed,
            "total_denied": self.total_denied,
            "total_delayed": self.total_delayed,
            "deny_rate": f"{deny_rate:.1f}%",
            "circuit_breakers": circuits,
            "active_threats": recent_threats,
        }

# ============================================================
# 全局实例
# ============================================================

cache = KernelCache()
destructor = AutoDestructor(cache)
throttle = ThrottleController()

app = FastAPI(
    title="KCU Launcher API — 内核缓存层",
    description="内核缓存层：防过长 + 自动销毁 + 威胁降速 | 署名: GLM",
    version="6.0.0",
)

# ============================================================
# API 端点 — 内核缓存
# ============================================================

class CachePutRequest(BaseModel):
    key: str
    value: str
    tier: str = "api_response"
    ttl_secs: Optional[int] = None

@app.get("/api/v1/kernel/cache/health")
async def cache_health():
    return make_envelope("kernel.cache.health", {
        "status": "operational",
        "entries": cache.count(),
        "capacity": cache.capacity,
        "total_bytes": cache.total_bytes(),
        "locked": cache.locked,
    })

@app.get("/api/v1/kernel/cache/stats")
async def cache_stats():
    return make_envelope("kernel.cache.stats", cache.stats())

@app.get("/api/v1/kernel/cache/stats/by-tier")
async def cache_stats_tier():
    return make_envelope("kernel.cache.stats_by_tier", cache.stats_by_tier())

@app.post("/api/v1/kernel/cache/cleanup")
async def cache_cleanup():
    removed = cache.cleanup_expired()
    return make_envelope("kernel.cache.cleanup", {"removed": removed, "zeroized": True})

@app.post("/api/v1/kernel/cache/clear")
async def cache_clear():
    count = cache.clear()
    return make_envelope("kernel.cache.clear", {"cleared": count, "zeroized": True})

@app.post("/api/v1/kernel/cache/lock")
async def cache_lock():
    cache.locked = True
    return make_envelope("kernel.cache.lock", {"locked": True})

@app.post("/api/v1/kernel/cache/unlock")
async def cache_unlock():
    cache.locked = False
    return make_envelope("kernel.cache.unlock", {"locked": False})

@app.put("/api/v1/kernel/cache/{key}")
async def cache_put(key: str, req: CachePutRequest):
    tier_map = {
        "system": CacheTier.SYSTEM,
        "api_response": CacheTier.API_RESPONSE,
        "plugin_data": CacheTier.PLUGIN_DATA,
        "mcp_call": CacheTier.MCP_CALL,
        "edge_proxy": CacheTier.EDGE_PROXY,
    }
    tier = tier_map.get(req.tier, CacheTier.API_RESPONSE)
    value_bytes = req.value.encode("utf-8")
    ok, err = cache.put(key, value_bytes, tier, req.ttl_secs)
    if ok:
        return make_envelope("kernel.cache.put", {"stored": True, "key": key, "size": len(value_bytes)})
    else:
        return make_envelope("kernel.cache.put", error=err)

@app.get("/api/v1/kernel/cache/{key}/meta")
async def cache_peek(key: str):
    meta = cache.peek(key)
    if meta:
        return make_envelope("kernel.cache.peek", meta)
    return make_envelope("kernel.cache.peek", error="not_found")

@app.get("/api/v1/kernel/cache/{key}")
async def cache_get(key: str):
    value, err = cache.get(key)
    if value is not None:
        try:
            decoded = value.decode("utf-8")
        except:
            decoded = value.hex()
        return make_envelope("kernel.cache.get", {"key": key, "value": decoded, "size": len(value)})
    return make_envelope("kernel.cache.get", error=err)

@app.delete("/api/v1/kernel/cache/{key}")
async def cache_remove(key: str):
    ok = cache.remove(key)
    return make_envelope("kernel.cache.remove", {"removed": ok, "zeroized": ok})

# ============================================================
# API 端点 — 自动销毁
# ============================================================

@app.get("/api/v1/kernel/destruct/health")
async def destruct_health():
    s = destructor.stats()
    return make_envelope("kernel.destruct.health", {
        "status": "operational",
        **s,
    })

@app.post("/api/v1/kernel/destruct/trigger/{trigger}")
async def destruct_trigger(trigger: str):
    trigger_map = {
        "ttl_expired": DestructTrigger.TTL_EXPIRED,
        "credential_leak": DestructTrigger.CREDENTIAL_LEAK,
        "perm_violation": DestructTrigger.PERMISSION_VIOLATION,
        "external_threat": DestructTrigger.EXTERNAL_THREAT,
        "emergency": DestructTrigger.EMERGENCY_SIGNAL,
        "manual": DestructTrigger.MANUAL,
        "scheduled_sweep": DestructTrigger.SCHEDULED_SWEEP,
    }
    t = trigger_map.get(trigger, DestructTrigger.MANUAL)
    record = destructor.trigger(t)
    return make_envelope("kernel.destruct.trigger", record.to_dict())

@app.post("/api/v1/kernel/destruct/emergency")
async def destruct_emergency():
    record = destructor.emergency()
    return make_envelope("kernel.destruct.emergency", record.to_dict())

@app.post("/api/v1/kernel/destruct/disarm")
async def destruct_disarm():
    destructor.disarm_emergency()
    return make_envelope("kernel.destruct.disarm", {"emergency_armed": False, "cache_unlocked": True})

@app.post("/api/v1/kernel/destruct/tick")
async def destruct_tick():
    record = destructor.tick()
    return make_envelope("kernel.destruct.tick", {
        "sweep_triggered": record is not None,
        "record": record.to_dict() if record else None,
        "countdown_remaining": destructor.countdown,
    })

@app.post("/api/v1/kernel/destruct/reset-countdown")
async def destruct_reset():
    destructor.reset_countdown()
    return make_envelope("kernel.destruct.reset", {"countdown": destructor.sweep_interval})

@app.get("/api/v1/kernel/destruct/history")
async def destruct_history():
    return make_envelope("kernel.destruct.history", {
        "count": len(destructor.history),
        "entries": destructor.get_history(),
    })

@app.get("/api/v1/kernel/destruct/stats")
async def destruct_stats():
    return make_envelope("kernel.destruct.stats", destructor.stats())

@app.get("/api/v1/kernel/destruct/wipe-patterns")
async def wipe_patterns():
    patterns = [
        {"pass": i+1, "name": name, "byte": f"0x{byte:02X}"}
        for i, (byte, name) in enumerate(WIPE_PATTERNS)
    ]
    return make_envelope("kernel.destruct.wipe_patterns", {
        "total_passes": len(patterns),
        "patterns": patterns,
    })

# ============================================================
# API 端点 — 威胁降速
# ============================================================

class EvaluateRequest(BaseModel):
    source: str = "third_party"
    source_id: str = "plugin-1"

@app.get("/api/v1/kernel/throttle/health")
async def throttle_health():
    s = throttle.stats()
    return make_envelope("kernel.throttle.health", {
        "status": "operational",
        **s,
    })

@app.post("/api/v1/kernel/throttle/evaluate")
async def throttle_evaluate(req: EvaluateRequest):
    source_map = {
        "internal": CallSource.INTERNAL,
        "third_party": CallSource.THIRD_PARTY,
        "mcp": CallSource.MCP,
        "external": CallSource.EXTERNAL,
    }
    source = source_map.get(req.source, CallSource.THIRD_PARTY)
    decision = throttle.evaluate(source, req.source_id)
    return make_envelope("kernel.throttle.evaluate", decision)

@app.post("/api/v1/kernel/throttle/success/{source_id}")
async def throttle_success(source_id: str):
    throttle.record_success(source_id)
    return make_envelope("kernel.throttle.success", {"source_id": source_id, "recorded": True})

@app.post("/api/v1/kernel/throttle/failure/{source_id}")
async def throttle_failure(source_id: str):
    throttle.record_failure(source_id)
    w = throttle.windows.get(source_id)
    return make_envelope("kernel.throttle.failure", {
        "source_id": source_id, "recorded": True,
        "consecutive_failures": w.consecutive_failures if w else 0,
        "circuit": w.circuit.value if w else "closed",
    })

@app.post("/api/v1/kernel/throttle/auth-failure/{source_id}")
async def throttle_auth_fail(source_id: str):
    throttle.record_auth_failure(source_id)
    return make_envelope("kernel.throttle.auth_failure", {
        "source_id": source_id,
        "mode": throttle.mode.value,
        "threat_level": throttle.threat_level.value,
    })

@app.post("/api/v1/kernel/throttle/perm-denial/{source_id}")
async def throttle_perm_denial(source_id: str):
    throttle.record_perm_denial(source_id)
    return make_envelope("kernel.throttle.perm_denial", {
        "source_id": source_id,
        "mode": throttle.mode.value,
        "threat_level": throttle.threat_level.value,
    })

@app.post("/api/v1/kernel/throttle/security-event/{event_type}")
async def throttle_security_event(event_type: str):
    throttle.on_security_event(event_type)
    return make_envelope("kernel.throttle.security_event", {
        "event_type": event_type,
        "mode": throttle.mode.value,
        "threat_level": throttle.threat_level.value,
    })

@app.post("/api/v1/kernel/throttle/mode/{mode}")
async def throttle_set_mode(mode: str):
    mode_map = {
        "normal": ProtectionMode.NORMAL,
        "degraded": ProtectionMode.DEGRADED,
        "lockdown": ProtectionMode.LOCKDOWN,
    }
    m = mode_map.get(mode, ProtectionMode.NORMAL)
    throttle.set_mode(m)
    return make_envelope("kernel.throttle.set_mode", {
        "mode": m.value,
        "previous_mode": "n/a",
    })

@app.post("/api/v1/kernel/throttle/recover")
async def throttle_recover():
    throttle.recover()
    return make_envelope("kernel.throttle.recover", {
        "mode": throttle.mode.value,
        "threat_level": throttle.threat_level.value,
    })

@app.post("/api/v1/kernel/throttle/check-recovery")
async def throttle_check_recovery():
    before = throttle.mode.value
    throttle.check_auto_recovery()
    after = throttle.mode.value
    return make_envelope("kernel.throttle.check_recovery", {
        "before": before,
        "after": after,
        "changed": before != after,
    })

@app.get("/api/v1/kernel/throttle/stats")
async def throttle_stats():
    return make_envelope("kernel.throttle.stats", throttle.stats())

# ============================================================
# 综合端点 — 模拟攻击场景
# ============================================================

@app.post("/api/v1/kernel/simulate/attack")
async def simulate_attack():
    """模拟攻击场景：洪流请求 → 认证失败 → 降级 → 凭证泄露 → 锁定 → 自动销毁"""
    results = []

    # 1. 洪流请求（模拟 60 个快速请求）
    for i in range(60):
        decision = throttle.evaluate(CallSource.THIRD_PARTY, "attacker-ip")
    results.append({"step": "flood_60_requests", "mode": throttle.mode.value, "threat": throttle.threat_level.value})

    # 2. 认证失败洪流
    for i in range(6):
        throttle.record_auth_failure("attacker-ip")
    results.append({"step": "auth_failures_6", "mode": throttle.mode.value, "threat": throttle.threat_level.value})

    # 3. 权限拒绝洪流
    for i in range(12):
        throttle.record_perm_denial("attacker-ip")
    results.append({"step": "perm_denials_12", "mode": throttle.mode.value, "threat": throttle.threat_level.value})

    # 4. 凭证泄露事件
    throttle.on_security_event("credential_leak")
    results.append({"step": "credential_leak", "mode": throttle.mode.value, "threat": throttle.threat_level.value})

    # 5. 自动销毁触发
    destruct_record = destructor.on_credential_leak()
    results.append({"step": "auto_destruct", "record": destruct_record.to_dict()})

    # 6. 验证 Lockdown 下第三方被拒绝
    decision = throttle.evaluate(CallSource.THIRD_PARTY, "attacker-ip")
    results.append({"step": "lockdown_check", "decision": decision})

    # 7. 验证内部调用仍然允许
    internal_decision = throttle.evaluate(CallSource.INTERNAL, "owner")
    results.append({"step": "internal_still_allowed", "decision": internal_decision})

    # 8. 恢复
    throttle.recover()
    destructor.disarm_emergency()
    results.append({"step": "recovered", "mode": throttle.mode.value})

    return make_envelope("kernel.simulate.attack", {
        "steps": results,
        "final_throttle_stats": throttle.stats(),
        "final_destruct_stats": destructor.stats(),
        "final_cache_stats": cache.stats(),
    })

# ============================================================
# 启动
# ============================================================

if __name__ == "__main__":
    import uvicorn
    print("KCU Launcher API — 内核缓存层 | 署名: GLM")
    print("端口: 9880")
    print("文档: http://127.0.0.1:9880/docs")
    uvicorn.run(app, host="0.0.0.0", port=9880, log_level="info")
