#!/usr/bin/env python3
"""106: generate docs/api/api-reference.md from the API catalogue and docs table.

Reads only local source files; writes the reference document. Idempotent.
"""
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
CAT = ROOT / 'src/plugins/api_catalog.rs'
DOCS = ROOT / 'src/plugins/api_docs.rs'
INVOKE = ROOT / 'src/plugins/api_invoke.rs'
OUT = ROOT / 'docs/api/api-reference.md'

ENTRY = re.compile(
    r'\("([a-z0-9._\-]+)",\s*"([a-z0-9_\-]+)",\s*"(outer|inner|core)",\s*"([a-z_,]+)"\)'
)
DOC = re.compile(
    r'\("([a-z0-9._\-]+)",\s*"([^"]*)",\s*"([^"]*)",\s*"([^"]*)"\)'
)
REGISTER = re.compile(r'r\.register\("([a-z0-9._\-]+)",\s*([a-z0-9_]+)\)')


def main():
    cat_text = CAT.read_text(encoding='utf-8')
    rows = ENTRY.findall(cat_text)
    if not rows:
        print('API_REFERENCE_FAIL reason=no_catalog_rows')
        return 1
    docs = {d[0]: d for d in DOC.findall(DOCS.read_text(encoding='utf-8'))}
    ids = [r[0] for r in rows]
    if len(set(ids)) != len(ids):
        print('API_REFERENCE_FAIL reason=duplicate_id')
        return 1
    missing = [i for i in ids if i not in docs]
    extra = [i for i in docs if i not in set(ids)]
    if missing or extra:
        print('API_REFERENCE_FAIL reason=doc_mismatch missing=%d extra=%d' % (len(missing), len(extra)))
        return 1
    registered = REGISTER.findall(INVOKE.read_text(encoding='utf-8').split('#[cfg(test)]')[0])
    stability = {'outer': 'stable', 'inner': 'beta', 'core': 'internal'}

    domains = []
    by_domain = {}
    for rid, dom, tier, flags in rows:
        if dom not in by_domain:
            by_domain[dom] = []
            domains.append(dom)
        by_domain[dom].append((rid, tier, flags))

    lines = []
    lines.append('# KCU Launcher API 参考')
    lines.append('')
    lines.append('> 本文件由 `scripts/api_reference.py` 从 `src/plugins/api_catalog.rs` 与')
    lines.append('> `src/plugins/api_docs.rs` 生成，请勿手工修改；改契约请改源表后重跑脚本。')
    lines.append('')
    lines.append('## 概览')
    lines.append('')
    lines.append('| 项 | 值 |')
    lines.append('| --- | --- |')
    lines.append('| API 总数 | %d |' % len(rows))
    lines.append('| 功能域 | %d |' % len(domains))
    lines.append('| 分层 | outer %d / inner %d / core %d |' % (
        sum(1 for r in rows if r[2] == 'outer'),
        sum(1 for r in rows if r[2] == 'inner'),
        sum(1 for r in rows if r[2] == 'core')))
    lines.append('| 内置可执行处理器 | %d |' % len(registered))
    lines.append('| 契约版本 | 1.0.0 |')
    lines.append('')
    lines.append('### 分层与稳定性')
    lines.append('')
    lines.append('| 层 | 稳定性 | 可见范围 |')
    lines.append('| --- | --- | --- |')
    lines.append('| `outer` | stable | 所有插件默认可用（受标记约束） |')
    lines.append('| `inner` | beta | 仅 owner 认证的插件与 owner |')
    lines.append('| `core` | internal | 仅抽象调用，永不直接读、永不离开本机 |')
    lines.append('')
    lines.append('### 标记含义')
    lines.append('')
    lines.append('| 标记 | 含义 |')
    lines.append('| --- | --- |')
    lines.append('| `read` / `write` | 只读 / 写入语义 |')
    lines.append('| `destructive` + `confirm` | 破坏性操作，需用户确认；owner 可一键授权 |')
    lines.append('| `selfdeny` | 目标解析为调用者自身时拒绝（含别名与委托链尾） |')
    lines.append('| `deny_all` | 任何角色任何条件都拒绝 |')
    lines.append('| `protected` + `localonly` + `audit` | 核心保护层：只可抽象调用、仅本机、写审计 |')
    lines.append('| `direct_read_denied` | 直接读取永远拒绝 |')
    lines.append('| `abstract` | 仅返回执行码，不返回凭据原文 |')
    lines.append('| `owner` | 仅 owner 可调用 |')
    lines.append('| `certified` | 需要 owner 认证的内层插件 |')
    lines.append('| `network` / `model` / `ui` / `lifecycle` | 语义分类标记 |')
    lines.append('')
    lines.append('### 统一调用响应字段')
    lines.append('')
    lines.append('`ok` · `allowed` · `code` · `decision` · `api` · `tier` · `request_id` · `audit_seq` · `result`')
    lines.append('')
    lines.append('待确认时额外返回 `pending_id`；凭据类核心 API 的 `result.token` 恒为 `null`。')
    lines.append('')
    lines.append('### 内置可执行处理器')
    lines.append('')
    for rid, handler in registered:
        lines.append('- `%s` → `%s`' % (rid, handler))
    lines.append('')

    for dom in domains:
        lines.append('## %s' % dom)
        lines.append('')
        lines.append('| API | 层 | 稳定性 | 标记 | 说明 | 参数 | 返回 |')
        lines.append('| --- | --- | --- | --- | --- | --- | --- |')
        for rid, tier, flags in by_domain[dom]:
            d = docs[rid]
            lines.append('| `%s` | %s | %s | %s | %s | %s | %s |' % (
                rid, tier, stability[tier], flags.replace(',', ', '), d[1], d[2], d[3]))
        lines.append('')

    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text('\n'.join(lines) + '\n', encoding='utf-8')
    print('API_REFERENCE_OK apis=%d domains=%d handlers=%d out=%s' % (
        len(rows), len(domains), len(registered), OUT.relative_to(ROOT)))
    return 0


if __name__ == '__main__':
    sys.exit(main())
