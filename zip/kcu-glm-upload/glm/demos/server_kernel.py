#!/usr/bin/env python3
"""
KCU Launcher REST API — 内核层 (Kernel Guard Layer)
====================================================

崩溃转退出码 + 凭证防泄露：
1. 退出码 — 34 条退出码，12 个分类
2. 崩溃处理 — panic 消息擦除 + 退出码推断
3. 凭证擦除 — Bearer/UUID/Base64/路径/环境变量
4. 安全金库 — 零化内存 + 常量时间比较
5. 内核守卫 — 包裹主循环 + 安全退出

署名: GLM
许可: GPL-3.0
"""

import time
import uuid
import re
import os
import sys
import signal
import traceback
from typing import Any, Optional, Callable
from dataclasses import dataclass, field
from collections import deque
from enum import Enum

from fastapi import FastAPI, Request, HTTPException
from fastapi.responses import JSONResponse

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
# 退出码定义
# ============================================================

class ExitCategory(Enum):
    SUCCESS = "success"
    GENERIC = "generic"
    CONFIG = "config"
    CORE = "core"
    API = "api"
    PLUGIN = "plugin"
    EDGE = "edge"
    PERMISSION = "permission"
    CREDENTIAL = "credential"
    MEMORY = "memory"
    IO = "io"
    SIGNAL = "signal"
    UNKNOWN = "unknown"

    @property
    def is_security(self):
        return self in (ExitCategory.CREDENTIAL, ExitCategory.PERMISSION)

    @property
    def is_recoverable(self):
        return self not in (ExitCategory.CREDENTIAL, ExitCategory.MEMORY, ExitCategory.CORE)

EXIT_CODES = [
    {"code": 0, "category": "success", "name": "OK", "desc": "正常退出", "security": False},
    {"code": 1, "category": "generic", "name": "GENERIC_ERROR", "desc": "通用错误", "security": False},
    {"code": 2, "category": "generic", "name": "INVALID_USAGE", "desc": "命令行参数错误", "security": False},
    {"code": 3, "category": "config", "name": "CONFIG_MISSING", "desc": "配置文件缺失", "security": False},
    {"code": 4, "category": "config", "name": "CONFIG_INVALID", "desc": "配置格式无效", "security": False},
    {"code": 5, "category": "config", "name": "CONFIG_PERMISSION", "desc": "配置文件权限错误", "security": False},
    {"code": 10, "category": "core", "name": "CORE_ENVELOPE_ERROR", "desc": "信封系统错误", "security": False},
    {"code": 11, "category": "core", "name": "CORE_DISPATCH_ERROR", "desc": "调度器错误", "security": False},
    {"code": 12, "category": "core", "name": "CORE_PANIC", "desc": "内核不可恢复 panic", "security": False},
    {"code": 13, "category": "core", "name": "CORE_LAN_CHANNEL", "desc": "LAN 通道错误", "security": False},
    {"code": 20, "category": "api", "name": "API_BIND_FAILED", "desc": "API 端口绑定失败", "security": False},
    {"code": 21, "category": "api", "name": "API_HANDLER_PANIC", "desc": "API 处理器 panic", "security": False},
    {"code": 22, "category": "api", "name": "API_ROUTER_ERROR", "desc": "路由器错误", "security": False},
    {"code": 23, "category": "api", "name": "API_AUTH_FAILURE", "desc": "认证系统故障", "security": True},
    {"code": 30, "category": "plugin", "name": "PLUGIN_LOAD_FAILED", "desc": "插件加载失败", "security": False},
    {"code": 31, "category": "plugin", "name": "PLUGIN_RUNTIME_PANIC", "desc": "插件运行时 panic", "security": False},
    {"code": 32, "category": "plugin", "name": "PLUGIN_ABI_MISMATCH", "desc": "插件 ABI 版本不匹配", "security": False},
    {"code": 40, "category": "edge", "name": "EDGE_GATEWAY_ERROR", "desc": "边缘网关故障", "security": False},
    {"code": 41, "category": "edge", "name": "EDGE_SYNC_ERROR", "desc": "跨设备同步错误", "security": False},
    {"code": 42, "category": "edge", "name": "EDGE_PAIRING_ERROR", "desc": "设备配对错误", "security": False},
    {"code": 50, "category": "permission", "name": "PERM_SYSTEM_ERROR", "desc": "权限系统故障", "security": True},
    {"code": 51, "category": "permission", "name": "PERM_VIOLATION", "desc": "权限违规（安全）", "security": True},
    {"code": 52, "category": "permission", "name": "PERM_CATALOG_CORRUPT", "desc": "权限目录损坏", "security": True},
    {"code": 60, "category": "credential", "name": "VAULT_COMPROMISED", "desc": "凭证金库被篡改", "security": True},
    {"code": 61, "category": "credential", "name": "CREDENTIAL_LEAK_DETECTED", "desc": "检测到凭证泄露", "security": True},
    {"code": 62, "category": "credential", "name": "VAULT_INIT_FAILED", "desc": "凭证金库初始化失败", "security": True},
    {"code": 63, "category": "credential", "name": "TOKEN_STORE_CORRUPT", "desc": "Token 存储损坏", "security": True},
    {"code": 70, "category": "memory", "name": "OOM", "desc": "内存不足", "security": False},
    {"code": 71, "category": "memory", "name": "STACK_OVERFLOW", "desc": "栈溢出", "security": False},
    {"code": 72, "category": "memory", "name": "MEMORY_CORRUPTION", "desc": "内存损坏", "security": False},
    {"code": 80, "category": "io", "name": "FS_ERROR", "desc": "文件系统错误", "security": False},
    {"code": 81, "category": "io", "name": "NETWORK_ERROR", "desc": "网络错误", "security": False},
    {"code": 82, "category": "io", "name": "DISK_FULL", "desc": "磁盘空间不足", "security": False},
    {"code": 90, "category": "signal", "name": "SIGTERM", "desc": "收到 SIGTERM 信号", "security": False},
    {"code": 91, "category": "signal", "name": "SIGINT", "desc": "收到 SIGINT (Ctrl+C)", "security": False},
    {"code": 92, "category": "signal", "name": "SIGHUP", "desc": "收到 SIGHUP 信号", "security": False},
    {"code": 99, "category": "unknown", "name": "UNCLASSIFIED", "desc": "未分类崩溃", "security": False},
    {"code": 100, "category": "unknown", "name": "CATCH_ALL", "desc": "兜底捕获", "security": False},
]

EXIT_CODE_BY_CODE = {e["code"]: e for e in EXIT_CODES}

def from_panic_message(msg: str) -> dict:
    """根据 panic 消息推断退出码"""
    lower = msg.lower()
    if any(k in lower for k in ["token", "credential", "secret", "password"]):
        return EXIT_CODE_BY_CODE[61]
    if any(k in lower for k in ["oom", "out of memory", "alloc"]):
        return EXIT_CODE_BY_CODE[70]
    if any(k in lower for k in ["stack overflow", "recursion"]):
        return EXIT_CODE_BY_CODE[71]
    if any(k in lower for k in ["corruption", "corrupted", "poison"]):
        return EXIT_CODE_BY_CODE[72]
    if any(k in lower for k in ["envelope", "dispatch"]):
        return EXIT_CODE_BY_CODE[10]
    if any(k in lower for k in ["lan_channel", "channel"]):
        return EXIT_CODE_BY_CODE[13]
    if any(k in lower for k in ["bind", "listen", "port"]):
        return EXIT_CODE_BY_CODE[20]
    if any(k in lower for k in ["router", "route"]):
        return EXIT_CODE_BY_CODE[22]
    if "plugin" in lower:
        if "load" in lower: return EXIT_CODE_BY_CODE[30]
        if "abi" in lower: return EXIT_CODE_BY_CODE[32]
        return EXIT_CODE_BY_CODE[31]
    if any(k in lower for k in ["edge", "gateway"]):
        return EXIT_CODE_BY_CODE[40]
    if any(k in lower for k in ["permission", "denied"]):
        return EXIT_CODE_BY_CODE[51]
    if any(k in lower for k in ["io", "file", "fs"]):
        return EXIT_CODE_BY_CODE[80]
    if any(k in lower for k in ["network", "socket", "connect"]):
        return EXIT_CODE_BY_CODE[81]
    if any(k in lower for k in ["index out of bounds", "slice"]):
        return EXIT_CODE_BY_CODE[72]
    if any(k in lower for k in ["unwrap", "called option", "none"]):
        return EXIT_CODE_BY_CODE[12]
    return EXIT_CODE_BY_CODE[99]

# ============================================================
# 凭证擦除器
# ============================================================

DEFAULT_KEYWORDS = ["token", "credential", "secret", "password", "passwd", "api_key",
                    "apikey", "access_key", "private_key", "auth", "bearer",
                    "session_id", "refresh_token", "owner_token", "plugin_token"]
SENSITIVE_PATH_KEYWORDS = ["token", "credential", "secret", "auth", ".ssh", "key"]

UUID_PATTERN = re.compile(r'[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}')
BEARER_PATTERN = re.compile(r'[Bb]earer\s+[A-Za-z0-9\-._~+/]+=*')
BEARER_KV_PATTERN = re.compile(r'bearer[=:]\s*[A-Za-z0-9\-._~+/]+', re.IGNORECASE)
BASE64_PATTERN = re.compile(r'[A-Za-z0-9+/]{32,}={0,2}')
ENV_PATTERN = re.compile(r'(?i)(token|credential|secret|password|passwd|api_key|apikey|access_key|private_key|auth|bearer|session_id|refresh_token|owner_token|plugin_token)[=:]\s*\S+')

REPLACEMENT = "[REDACTED]"

def scrub_message(msg: str) -> dict:
    """擦除消息中的敏感数据"""
    safe = msg
    types_detected = []
    count = 0

    # Bearer token
    new = BEARER_PATTERN.sub(REPLACEMENT, safe)
    new = BEARER_KV_PATTERN.sub(f"bearer={REPLACEMENT}", new)
    if new != safe:
        count += 1
        types_detected.append("bearer_token")
        safe = new

    # UUID
    new = UUID_PATTERN.sub(REPLACEMENT, safe)
    if new != safe:
        count += 1
        types_detected.append("uuid")
        safe = new

    # Base64 密钥
    new = BASE64_PATTERN.sub(REPLACEMENT, safe)
    if new != safe:
        count += 1
        types_detected.append("base64_key")
        safe = new

    # 环境变量
    def env_replace(m):
        nonlocal count
        return f"{m.group(1).lower()}={REPLACEMENT}"
    new = ENV_PATTERN.sub(env_replace, safe)
    if new != safe:
        count += 1
        types_detected.append("env_var")
        safe = new

    # 敏感路径
    for kw in SENSITIVE_PATH_KEYWORDS:
        path_pattern = re.compile(r'[/\\][^/\\\s]*' + kw + r'[^/\\\s]*', re.IGNORECASE)
        new = path_pattern.sub(REPLACEMENT, safe)
        if new != safe:
            count += 1
            if "path" not in types_detected:
                types_detected.append("path")
            safe = new

    # 截断
    original_len = len(msg)
    if len(safe) > 512:
        safe = safe[:512] + "...[TRUNCATED]"

    return {
        "safe_message": safe,
        "redacted_count": count,
        "detected_types": types_detected,
        "original_len": original_len,
        "scrubbed_len": len(safe),
    }

# ============================================================
# 安全凭证金库
# ============================================================

VAULT_MAX = 64
_vault: dict[str, dict] = {}  # id -> {kind, actor_id, value, created_at, expires_at, zeroized}
_vault_locked = False
_vault_seq = 0

def vault_store(kind: str, actor_id: str, value: str, ttl_secs: int = None) -> str:
    """存入凭证"""
    global _vault_seq, _vault_locked
    if _vault_locked:
        return None
    if len(_vault) >= VAULT_MAX:
        return None
    _vault_seq += 1
    now = int(time.time())
    entry_id = f"vault_{now:x}_{_vault_seq}"
    _vault[entry_id] = {
        "id": entry_id,
        "kind": kind,
        "actor_id": actor_id,
        "value": value,  # 在真实实现中用 bytearray 以便零化
        "created_at": now,
        "expires_at": now + ttl_secs if ttl_secs else None,
        "zeroized": False,
    }
    return entry_id

def vault_verify(entry_id: str, expected_value: str) -> bool:
    """验证凭证（常量时间比较）"""
    entry = _vault.get(entry_id)
    if not entry or entry["zeroized"]:
        return False
    # 过期检查
    if entry["expires_at"] and time.time() > entry["expires_at"]:
        vault_revoke(entry_id)
        return False
    # 常量时间比较
    a = entry["value"].encode()
    b = expected_value.encode()
    if len(a) != len(b):
        return False
    result = 0
    for x, y in zip(a, b):
        result |= x ^ y
    return result == 0

def vault_revoke(entry_id: str) -> bool:
    """零化并移除"""
    global _vault_seq
    entry = _vault.pop(entry_id, None)
    if not entry:
        return False
    # 模拟零化
    entry["value"] = "\x00" * len(entry["value"])
    entry["zeroized"] = True
    return True

def vault_list() -> list:
    """列出条目（不含值）"""
    return [{"id": e["id"], "kind": e["kind"], "actor_id": e["actor_id"],
             "created_at": e["created_at"], "expires_at": e["expires_at"],
             "zeroized": e["zeroized"]} for e in _vault.values()]

def vault_secure_shutdown() -> int:
    """零化所有凭证"""
    global _vault
    count = len(_vault)
    for e in _vault.values():
        e["value"] = "\x00" * len(e.get("value", ""))
        e["zeroized"] = True
    _vault.clear()
    return count

# ============================================================
# 崩溃处理器
# ============================================================

_panic_history: deque = deque(maxlen=128)

def handle_panic(msg: str, location: str = None) -> dict:
    """处理 panic — 擦除 + 推断退出码"""
    scrub = scrub_message(msg)
    # 注意：退出码从原始消息推断（仅内存中），不从擦除后的消息推断
    # 因为擦除后关键词已被替换为 [REDACTED]，无法检测
    exit_code = from_panic_message(msg)

    # 决定动作
    cat = exit_code["category"]
    if cat in ("credential", "permission", "memory", "core", "signal"):
        action = "exit"
    elif cat in ("api", "plugin", "edge"):
        action = "restart"
    else:
        action = "exit"

    info = {
        "timestamp": int(time.time()),
        "raw_message": msg,  # 仅内存中
        "safe_message": scrub["safe_message"],
        "exit_code": exit_code["code"],
        "exit_name": exit_code["name"],
        "category": cat,
        "security": exit_code["security"],
        "redacted_count": scrub["redacted_count"],
        "detected_types": scrub["detected_types"],
        "location": location,
        "action": action,
    }
    _panic_history.append(info)
    return info

# ============================================================
# 内核守卫
# ============================================================

_guard_config = {
    "production_mode": True,
    "max_restarts": 3,
    "restart_cooldown_secs": 5,
    "zeroize_on_exit": True,
    "record_history": True,
}
_guard_restarts = 0

def guard_protect(func: Callable, *args, **kwargs) -> dict:
    """包裹执行，捕获崩溃"""
    global _guard_restarts
    start = time.time()
    try:
        result = func(*args, **kwargs)
        duration = int((time.time() - start) * 1000)
        zeroized = vault_secure_shutdown() if _guard_config["zeroize_on_exit"] else 0
        return {
            "exit_code": 0,
            "exit_name": "OK",
            "category": "success",
            "success": True,
            "panic_info": None,
            "restart_count": _guard_restarts,
            "zeroized_credentials": zeroized,
            "duration_ms": duration,
            "result": str(result) if result is not None else None,
        }
    except Exception as e:
        msg = str(e)
        location = f"{sys.exc_info()[2].tb_frame.f_code.co_filename}:{sys.exc_info()[2].tb_lineno}" if sys.exc_info()[2] else None
        info = handle_panic(msg, location)
        duration = int((time.time() - start) * 1000)
        zeroized = vault_secure_shutdown() if _guard_config["zeroize_on_exit"] else 0
        return {
            "exit_code": info["exit_code"],
            "exit_name": info["exit_name"],
            "category": info["category"],
            "success": False,
            "panic_info": info,
            "restart_count": _guard_restarts,
            "zeroized_credentials": zeroized,
            "duration_ms": duration,
        }

# ============================================================
# FastAPI 应用
# ============================================================

app = FastAPI(
    title="KCU Launcher REST API — 内核层",
    version="0.1.0",
    description="KCU Launcher for PC — Kernel Guard Layer (Crash→ExitCode + Credential Protection)\n\n署名: GLM\n许可: GPL-3.0",
)

@app.exception_handler(HTTPException)
async def handler(request: Request, exc: HTTPException):
    if isinstance(exc.detail, dict):
        return JSONResponse(status_code=exc.status_code, content=exc.detail)
    return JSONResponse(status_code=exc.status_code, content=make_envelope("error", error=str(exc.detail)))

# ============================================================
# 退出码 API
# ============================================================

@app.get("/api/v1/kernel/exit-codes")
async def exit_codes_list():
    """列出所有退出码"""
    categories = {}
    for e in EXIT_CODES:
        categories.setdefault(e["category"], {"total": 0, "security": 0})
        categories[e["category"]]["total"] += 1
        if e["security"]:
            categories[e["category"]]["security"] += 1
    return make_envelope("kernel.exit_codes", data={
        "total": len(EXIT_CODES),
        "categories": categories,
        "codes": EXIT_CODES,
    })

@app.get("/api/v1/kernel/exit-codes/{code}")
async def exit_code_detail(code: int):
    """获取单个退出码详情"""
    e = EXIT_CODE_BY_CODE.get(code)
    if not e:
        return make_envelope("kernel.exit_code.detail", error="not_found")
    return make_envelope("kernel.exit_code.detail", data=e)

@app.post("/api/v1/kernel/exit-codes/infer")
async def exit_code_infer(request: Request):
    """从 panic 消息推断退出码"""
    body = await request.json()
    msg = body.get("message", "")
    result = from_panic_message(msg)
    return make_envelope("kernel.exit_code.infer", data={
        "input_message": msg,
        "inferred_code": result["code"],
        "inferred_name": result["name"],
        "category": result["category"],
        "security": result["security"],
    })

# ============================================================
# 凭证擦除 API
# ============================================================

@app.post("/api/v1/kernel/scrub")
async def scrub_api(request: Request):
    """擦除消息中的敏感数据"""
    body = await request.json()
    msg = body.get("message", "")
    result = scrub_message(msg)
    return make_envelope("kernel.scrub", data=result)

@app.post("/api/v1/kernel/scrub/check")
async def scrub_check(request: Request):
    """检查消息是否包含敏感数据（不修改）"""
    body = await request.json()
    msg = body.get("message", "")
    lower = msg.lower()
    sensitive = any(kw in lower for kw in DEFAULT_KEYWORDS)
    # UUID 检测
    if not sensitive and UUID_PATTERN.search(msg):
        sensitive = True
    return make_envelope("kernel.scrub.check", data={
        "contains_sensitive": sensitive,
        "message_length": len(msg),
    })

# ============================================================
# 凭证金库 API
# ============================================================

@app.post("/api/v1/kernel/vault/store")
async def vault_store_api(request: Request):
    """存入凭证"""
    body = await request.json()
    kind = body.get("kind", "custom")
    actor_id = body.get("actor_id", "")
    value = body.get("value", "")
    ttl = body.get("ttl_secs")
    entry_id = vault_store(kind, actor_id, value, ttl)
    if not entry_id:
        return make_envelope("kernel.vault.store", error="vault_full_or_locked")
    # 返回 ID 但不返回值
    return make_envelope("kernel.vault.store", data={
        "entry_id": entry_id,
        "kind": kind,
        "actor_id": actor_id,
        "stored": True,
    })

@app.post("/api/v1/kernel/vault/verify")
async def vault_verify_api(request: Request):
    """验证凭证"""
    body = await request.json()
    entry_id = body.get("entry_id", "")
    expected = body.get("expected_value", "")
    result = vault_verify(entry_id, expected)
    return make_envelope("kernel.vault.verify", data={"matched": result})

@app.delete("/api/v1/kernel/vault/{entry_id}")
async def vault_revoke_api(entry_id: str):
    """零化并移除凭证"""
    result = vault_revoke(entry_id)
    if not result:
        return make_envelope("kernel.vault.revoke", error="not_found")
    return make_envelope("kernel.vault.revoke", data={"entry_id": entry_id, "revoked": True, "zeroized": True})

@app.get("/api/v1/kernel/vault")
async def vault_list_api():
    """列出所有条目（不含值）"""
    entries = vault_list()
    return make_envelope("kernel.vault.list", data={
        "entries": entries,
        "count": len(entries),
        "max": VAULT_MAX,
    })

@app.post("/api/v1/kernel/vault/secure-shutdown")
async def vault_shutdown_api():
    """零化所有凭证（安全退出）"""
    count = vault_secure_shutdown()
    return make_envelope("kernel.vault.shutdown", data={"zeroized_count": count})

@app.post("/api/v1/kernel/vault/lock")
async def vault_lock_api():
    """锁定金库"""
    global _vault_locked
    _vault_locked = True
    return make_envelope("kernel.vault.lock", data={"locked": True})

@app.post("/api/v1/kernel/vault/unlock")
async def vault_unlock_api():
    """解锁金库"""
    global _vault_locked
    _vault_locked = False
    return make_envelope("kernel.vault.unlock", data={"locked": False})

# ============================================================
# 崩溃处理 API
# ============================================================

@app.post("/api/v1/kernel/panic/handle")
async def panic_handle_api(request: Request):
    """处理 panic 消息（擦除 + 推断退出码）"""
    body = await request.json()
    msg = body.get("message", "")
    location = body.get("location")
    info = handle_panic(msg, location)
    return make_envelope("kernel.panic.handle", data=info)

@app.get("/api/v1/kernel/panic/history")
async def panic_history_api():
    """panic 历史"""
    entries = list(_panic_history)
    return make_envelope("kernel.panic.history", data={
        "entries": entries,
        "total": len(entries),
        "security_count": sum(1 for e in entries if e["security"]),
    })

@app.get("/api/v1/kernel/panic/stats")
async def panic_stats_api():
    """panic 统计"""
    entries = list(_panic_history)
    by_category = {}
    for e in entries:
        by_category.setdefault(e["category"], 0)
        by_category[e["category"]] += 1
    return make_envelope("kernel.panic.stats", data={
        "total_panics": len(entries),
        "security_panics": sum(1 for e in entries if e["security"]),
        "by_category": by_category,
        "vault_entries": len(_vault),
        "restart_count": _guard_restarts,
    })

# ============================================================
# 内核守卫 API
# ============================================================

@app.post("/api/v1/kernel/guard/protect")
async def guard_protect_api(request: Request):
    """包裹执行一个函数（模拟）"""
    body = await request.json()
    scenario = body.get("scenario", "success")

    if scenario == "success":
        result = guard_protect(lambda: "ok")
    elif scenario == "panic_memory":
        result = guard_protect(lambda: (_ for _ in ()).throw(RuntimeError("out of memory in allocation")))
    elif scenario == "panic_credential":
        result = guard_protect(lambda: (_ for _ in ()).throw(RuntimeError("Bearer token_abc123 leaked in log")))
    elif scenario == "panic_plugin":
        result = guard_protect(lambda: (_ for _ in ()).throw(RuntimeError("plugin load failed: abi mismatch")))
    elif scenario == "panic_core":
        result = guard_protect(lambda: (_ for _ in ()).throw(RuntimeError("envelope serialization error")))
    elif scenario == "panic_unknown":
        result = guard_protect(lambda: (_ for _ in ()).throw(RuntimeError("something weird happened")))
    else:
        result = guard_protect(lambda: "ok")

    return make_envelope("kernel.guard.protect", data=result)

@app.get("/api/v1/kernel/guard/config")
async def guard_config_api():
    """守卫配置"""
    return make_envelope("kernel.guard.config", data=_guard_config)

@app.post("/api/v1/kernel/guard/config")
async def guard_config_update(request: Request):
    """更新守卫配置"""
    body = await request.json()
    for key in ["production_mode", "max_restarts", "restart_cooldown_secs", "zeroize_on_exit", "record_history"]:
        if key in body:
            _guard_config[key] = body[key]
    return make_envelope("kernel.guard.config", data={"status": "updated", **_guard_config})

@app.get("/api/v1/kernel/guard/health")
async def guard_health_api():
    """内核守卫健康状态"""
    return make_envelope("kernel.guard.health", data={
        "status": "operational",
        "production_mode": _guard_config["production_mode"],
        "max_restarts": _guard_config["max_restarts"],
        "zeroize_on_exit": _guard_config["zeroize_on_exit"],
        "panic_count": len(_panic_history),
        "security_panic_count": sum(1 for e in _panic_history if e["security"]),
        "vault_entries": len(_vault),
        "vault_max": VAULT_MAX,
        "exit_codes_defined": len(EXIT_CODES),
        "restart_count": _guard_restarts,
    })

@app.post("/api/v1/kernel/guard/secure-shutdown")
async def guard_shutdown_api():
    """安全退出 — 零化所有凭证"""
    count = vault_secure_shutdown()
    _panic_history.clear()
    return make_envelope("kernel.guard.shutdown", data={
        "zeroized_credentials": count,
        "history_cleared": True,
        "exit_code": 0,
    })

# ============================================================
# 启动
# ============================================================

if __name__ == "__main__":
    import uvicorn
    print("=" * 60)
    print("KCU Launcher REST API — 内核层 (Kernel Guard)")
    print("署名: GLM | 许可: GPL-3.0")
    print("=" * 60)
    print(f"退出码: {len(EXIT_CODES)} 条, {len([e for e in EXIT_CODES if e['security']])} 条安全相关")
    print(f"凭证金库: 最大 {VAULT_MAX} 条")
    print(f"生产模式: {_guard_config['production_mode']}")
    print(f"监听: http://127.0.0.1:9879")
    print(f"API 文档: http://127.0.0.1:9879/docs")
    print("=" * 60)
    uvicorn.run(app, host="127.0.0.1", port=9879, log_level="info")
