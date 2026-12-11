"""Equivalent public comparators used to isolate the complete sort's dispatch cost."""
from pathlib import Path
w=Path(__file__).parent
s=(w/'consumer.rails').read_text()
a=s.index('│ │ ? a.rank = b.rank');b=s.index('│ ╵',a)
direction_first="""│ │ ? rule.down →
│ │ ┆ ? a.rank > b.rank → ■ before
│ │ ┆ ? a.rank < b.rank → ■ after
│ │ ┆ ■ equal
│ │ ? a.rank < b.rank → ■ before
│ │ ? a.rank > b.rank → ■ after
│ │ ■ equal
"""
normalized="""│ │ left: u32 := ? rule.down → u32.max - a.rank │ a.rank
│ │ right: u32 := ? rule.down → u32.max - b.rank │ b.rank
│ │ ? left < right → ■ before
│ │ ? left > right → ■ after
│ │ ■ equal
"""
for label,body in [('direction',direction_first),('normalize',normalized)]:
    (w/(label+'.rails')).write_text(s[:a]+body+s[b:])
start=s.index('implement ordering.comparator');stop=s.index('control arrange(',start)
method=s[start:stop]
fixed=s[:start]+"struct ascending {}\nstruct descending {}\n"
for name,op,other in [('ascending','<','>'),('descending','>','<')]:
    block=method[:method.index('│ │ ? a.rank = b.rank')]+f"""│ │ ? a.rank {op} b.rank → ■ before
│ │ ? a.rank {other} b.rank → ■ after
│ │ ■ equal
│ ╵
╵
"""
    fixed+=block.replace('for direction','for '+name).replace('rule: &direction','rule: &'+name)
fixed+=s[stop:].replace('│ forward ordering.sort(source, rule)','''│ ? rule.down →
│ ┆ decreasing := descending {}
│ ┆ forward ordering.sort(source, &decreasing)
│ increasing := ascending {}
│ forward ordering.sort(source, &increasing)''')
(w/'fixed.rails').write_text(fixed)
