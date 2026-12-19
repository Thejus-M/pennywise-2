"""Every category key the import sets must exist in the built-in list."""
import sys, tomllib, pathlib
sys.path.insert(0, str(pathlib.Path(__file__).parent))
import common

SEED = pathlib.Path(__file__).resolve().parents[2] / "rules/categories/IN.toml"


def seed_keys():
    out = set()
    for t in tomllib.loads(SEED.read_text())["category"]:
        out.add(t["key"])
        out.update(f"{t['key']}.{c['key']}" for c in t.get("children", []))
    return out


def test_every_mapped_key_exists():
    keys = seed_keys()
    for name, (top, subs) in common.KEYMAP.items():
        assert common.mapped_key(name, "") in keys, name
        for sub in subs:
            assert common.mapped_key(name, sub) in keys, (name, sub)


def test_made_list_is_not_overwritten_by_split_result():
    src = pathlib.Path(common.__file__).read_text()
    assert 'made = api.cmd("split.set"' not in src
