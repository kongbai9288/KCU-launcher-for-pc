//! 搜索处理器 — query / filters
//!
//! 对齐 `core::search_filter`
//!
//! 署名: GLM

use crate::core::envelope::{Envelope, Kind};
use crate::api_server::router::RouteContext;
use crate::plugins::api_registry::ApiRegistry;
use std::sync::{Arc, Mutex};

/// GET /api/v1/search?q={query} — 全局搜索
pub fn query(ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    // 从路径中提取查询参数（简化实现，实际从 query string 解析）
    let q = ctx.body.get("q").and_then(|v| v.as_str()).unwrap_or("");

    Envelope::new(Kind::Response, "search.query")
        .with("query", q)
        .with("count", "0")
}

/// GET /api/v1/search/filters — 过滤器列表
pub fn filters(_ctx: &RouteContext, _registry: &Arc<Mutex<ApiRegistry>>) -> Envelope {
    Envelope::new(Kind::Response, "search.filters")
        .with("categories", "instance,plugin,download,mod,world")
        .with("sort_options", "relevance,name,date,size")
}
