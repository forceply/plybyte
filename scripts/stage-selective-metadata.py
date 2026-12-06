#!/usr/bin/env python3
"""Isolated CI source substitution. Never use on a production database."""
from pathlib import Path
p = Path("crates/plybyte-native/src/unified_api.rs")
s = p.read_text()
for old, new in [("P0LAB06", "P0SEL06"), ("P0LAB05", "P0SEL05")]:
    assert s.count('b"' + old) == 1
    s = s.replace('b"' + old, 'b"' + new)
p.write_text(s)
p = Path("crates/plybyte-native/src/metadata_index.rs")
s = p.read_text()
anchor = "    k.insert(with_id(duplicate_prefix(b)?, h.id));"
assert s.count(anchor) == 1
s = s.replace(anchor, anchor + "\n    k.retain(|key| matches!(key[0], WHITE | BLACK | DUP));")
anchor = "            if *mode == TextMatch::Contains {"
assert s.count(anchor) == 1
s = s.replace(anchor, "            if !matches!(field, Field::White | Field::Black | Field::EitherPlayer) || *mode == TextMatch::Contains {")
a = s.index("        Filter::Year { min, max } =>")
b = s.index("        Filter::And(fs)", a)
s = s[:a] + "        Filter::Year { .. } | Filter::EloBoth { .. } | Filter::Result(_) => None,\n" + s[b:]
# Remove unused helper only in the experiment.
a = s.index("fn numbers(")
b = s.index("/// None means", a)
s = s[:a] + s[b:]
p.write_text(s)
