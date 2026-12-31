#!/usr/bin/env python3
"""Writes docs/fields.md: every field that a recipe can set, with its type, its default and its comment in the source.

    python3 tools/field_reference.py          write docs/fields.md
    python3 tools/field_reference.py --check  fail if it is out of date
"""
import pathlib, re, sys
ROOT = pathlib.Path(__file__).resolve().parent.parent
CORE = ROOT / 'crates/sylva-core/src'
FILES = [CORE / 'recipe.rs', *sorted(CORE.glob('form_*.rs'))]
src = {f: f.read_text().split('#[cfg(test)]')[0] for f in FILES}
every = '\n'.join(src.values())
snake = lambda n: re.sub(r'(?<=[a-z0-9])(?=[A-Z])', '_', n).lower()

def body(text, start):
    depth, i = 0, text.index('{', start)
    for k in range(i, len(text)):
        depth += (text[k] == '{') - (text[k] == '}')
        if depth == 0: return text[i + 1:k]

def docs_above(text, at):
    out = []
    for line in reversed(text[:at].rstrip('\n').split('\n')):
        t = line.strip()
        if t.startswith('///'): out.append(t[3:].strip())
        elif not t.startswith('#['): break
    return ' '.join(reversed(out))

structs, enums = {}, {}
for text in src.values():
    for m in re.finditer(r'^pub (struct|enum) (\w+)[^;{(]*\{', text, re.M):
        kind, name, inside = m[1], m[2], body(text, m.start())
        doc, items, about, attr = docs_above(text, m.start()), [], [], ''
        for line in inside.split('\n'):
            t = line.strip()
            if t.startswith('///'): about.append(t[3:].strip())
            elif t.startswith('#['): attr += t
            elif kind == 'struct' and (f := re.match(r'pub (?:r#)?(\w+): (.+?),?$', t)):
                items.append((f[1], f[2], ' '.join(about), attr)); about, attr = [], ''
            elif kind == 'enum' and (f := re.match(r'(\w+)', t)) and line.startswith('    ') and not line.startswith('     '):
                items.append((snake(f[1]), t, ' '.join(about), attr)); about, attr = [], ''
        (structs if kind == 'struct' else enums)[name] = (doc, items)

functions = {m[1]: re.sub(r'\s+', ' ', body(every, m.start())).strip() for m in re.finditer(r'^\s*fn (\w+)\(\) -> [^{]+\{', every, re.M)}

def defaults(name):
    m = re.search(rf'^impl Default for {name} \{{', every, re.M)
    if not m: return {}
    inside, out, depth, part = body(every, m.start()), {}, 0, ''
    inside = body(inside, inside.index('-> Self'))
    s = re.search(r'Self \{', inside)
    if not s: return {}
    for c in body(inside, s.start()) + ',':
        if c in '([{': depth += 1
        if c in ')]}': depth -= 1
        if c == ',' and depth == 0:
            if f := re.match(r'\s*(?://[^\n]*\n\s*)*(\w+):\s*(.*)$', part, re.S): out[f[1]] = re.sub(r'\s+', ' ', f[2]).strip()
            part = ''
        else: part += c
    return out

def shown(v):
    v = re.sub(r'(?:crate::)?\w+::(?:new|default)\(\)', '', v); v = re.sub(r'^vec!\[(.*)\]$', r'[\1]', v)
    v = re.sub(r'"(.*?)"\.(?:into|to_string|to_owned)\(\)', r'"\1"', v); v = re.sub(r'^Some\((.*)\)$', r'\1', v)
    v = re.sub(r'\b[A-Z]\w+::([A-Z]\w*)', lambda m: '"' + snake(m[1]) + '"', v)
    v = '' if v in ('None', '""') else v
    return v if len(v) <= 70 else 'see the source'

def plain(t):
    t = t.replace('crate::', '').replace('std::collections::', '')
    for a, b in ((r'^Option<(.*)>$', r'\1'), (r'\[f32; (\d+)\]', r'\1 numbers'), (r'\[usize; (\d+)\]', r'\1 whole numbers'), (r'\bf32\b', 'number'), (r'\b(?:u16|u32|u64|usize|i32|u8)\b', 'whole number'),
                 (r'\bbool\b', 'true or false'), (r'BTreeMap<String, (.*)>', r'named tables of \1'), (r'\bString\b', 'text'), (r'^Vec<(.*)>$', r'list of \1')): t = re.sub(a, b, t)
    return t

def anchor(t):
    return re.sub(r'\b([A-Z]\w+)\b', lambda m: f'[{m[1]}](#{m[1].lower()})' if m[1] in structs or m[1] in enums else m[1], t)

cell = lambda s: s.replace('|', '\\|').replace('\n', ' ')
def table(name):
    doc, items = structs[name]; d = defaults(name); out = [f'### {name}', '']
    if doc: out += [doc, '']
    out += ['| Field | Takes | Default | Meaning |', '|---|---|---|---|']; last = ''
    for field, kind, about, attr in items:
        if 'serde(skip)' in attr or 'rename = ' in attr and not (r := re.search(r'rename = "(\w+)"', attr)): continue
        if r := re.search(r'rename = "(\w+)"', attr): field = r[1]
        v = shown(d.get(field, ''))
        if not v and (f := re.search(r'default = "(\w+)"', attr)): v = shown(functions.get(f[1], ''))
        if about: last = field
        elif (t := re.search(r'\b([A-Z]\w+)\b', kind.replace('Option', '').replace('Vec', '').replace('BTreeMap', '').replace('String', ''))) and t[1] in structs: about = structs[t[1]][0].split('. ')[0]
        elif last and name != 'SpeciesRecipe': about = f'After `{last}`.'
        out.append(f'| `{field}` | {cell(anchor(plain(kind)))} | {"`" + cell(v) + "`" if v else ""} | {cell(about)} |')
    return out + ['']

order, todo = [], ['SpeciesRecipe']
while todo:
    n = todo.pop(0)
    if n in order: continue
    order.append(n)
    if n in structs: todo += [t for _, kind, _, _ in structs[n][1] for t in re.findall(r'\b([A-Z]\w+)\b', kind) if t in structs or t in enums]
    else: todo += [t for _, line, _, _ in enums[n][1] for t in re.findall(r'\b([A-Z]\w+)\b', line)[1:] if t in structs or t in enums]
lines = ['# Every field of a recipe', '',
    '<!-- Made from the comments in crates/sylva-core/src by tools/field_reference.py; do not edit it by hand. -->', '[The guide](guide.md) explains how to use them.', '',
    '- Lengths are in metres and angles in degrees, unless a field says otherwise.',
    '- A field without a default may be left out if it is a table or a list; the recipe\'s own top fields without one are needed.',
    '- "After `x`" means that the field has no comment of its own; the comment of `x` above it often covers both.', '']
for n in order:
    if n in structs: lines += table(n); continue
    doc, items = enums[n]; lines += [f'### {n}', '']
    if doc: lines += [doc, '']
    lines += [f'- `"{f}"`' + (f': {a}' if a else '') for f, _, a, _ in items] + ['']
text = '\n'.join(lines).rstrip('\n') + '\n'; out = ROOT / 'docs/fields.md'
if '--check' in sys.argv: sys.exit(0 if out.exists() and out.read_text() == text else 'docs/fields.md is out of date: run python3 tools/field_reference.py')
out.write_text(text); print(len(order), 'tables and lists,', sum(len(structs[n][1]) for n in order if n in structs), 'fields')
