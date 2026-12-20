"""modmatch —— 把多个模组平台的同一模组聚合成一条结果。"""
from .sources import (ModItem, Source, Modrinth, CurseForge, JsonSource, LocalSource,
                      SourceError, load_sources, register, make_source)
from .matcher import (aggregate, aggregate_multi, match_pairs, load_model, score,
                      hash_match, slug_shortcut)

__all__ = ["ModItem", "Source", "Modrinth", "CurseForge", "JsonSource", "LocalSource",
           "SourceError", "load_sources", "register", "make_source",
           "aggregate", "aggregate_multi", "match_pairs", "load_model", "score",
           "hash_match", "slug_shortcut"]
__version__ = "1.13"
