import json
import os
import sys
root = sys.argv[1]
out = sys.argv[2]
sys.path.insert(0, root)
from modmatch.matcher import match_pairs
from modmatch.sources import ModItem
KEYS=("pid","slug","title","authors","description","icon_url","downloads","loaders","mc_versions","categories","modid","url","hashes")
def mk(s,r): return ModItem(source=s,**{k:r.get(k) for k in KEYS})
DATA = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "data")
so=json.load(open(DATA+"/stress_sodium.json")); cr=json.load(open(DATA+"/stress_create.json"))
res = {}
for t in ("sodium","carpet"):
    a=[mk("modrinth",r) for r in so[t]["modrinth"]]; b=[mk("curseforge",r) for r in so[t]["curseforge"]]
    for c in match_pairs(a,b,with_icon=False):
        res["%s|%s|%s|%s"%(t,c["a"].slug,c["b"].slug,c["a"].pid)]={"s":round(c["score"],4),"k":c["kind"]}
a=[mk("modrinth",r) for r in cr["modrinth"]]; b=[mk("curseforge",r) for r in cr["curseforge"]]
for c in match_pairs(a,b,with_icon=False):
    res["create|%s|%s|%s"%(c["a"].slug,c["b"].slug,c["a"].pid)]={"s":round(c["score"],4),"k":c["kind"]}
json.dump(res, open(out, "w"))
print(len(res))
