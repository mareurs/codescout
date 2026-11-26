#!/usr/bin/env python3
"""gen.py TRACKER BOX LIFETIME [none_status]  -> writes the mapping to $GIT/tracker-migration/TRACKER.toml, prints a summary.
Heuristics only; apply's refusals settle the rest."""
import json, os, re, subprocess, sys
ROOT = '/home/marius/work/claude/codescout'; os.chdir(ROOT)
b, box, life = sys.argv[1], sys.argv[2], sys.argv[3]
none_status = sys.argv[4] if len(sys.argv) > 4 else ('done' if life == 'stream' else 'open')
path = f'docs/trackers/{b}.md'
gitdir = subprocess.run('git rev-parse --absolute-git-dir', shell=True, capture_output=True, text=True).stdout.strip()
os.makedirs(gitdir + '/tracker-migration', exist_ok=True)
inv = json.loads(subprocess.run(f'codescout trackers inventory {path} --json --project . 2>/dev/null', shell=True, capture_output=True, text=True).stdout)
s = inv['sources'][0]

def cls(raw):
    r = raw.lower().strip()
    if re.match(r'(blocked)', r): return 'blocked'
    if re.match(r'(superseded|replaced)', r): return 'superseded'
    if re.match(r'(promoted|promote-when|drafted|promote)', r): return 'promoted'
    if re.match(r'(dropped|rejected|not shipped|wontfix|retired|abandoned)', r): return 'dropped'
    if re.match(r'(fixed|validated|mitigated|done|closed|complete|shipped|invariant|resolved|recorded|observed|check-shipped|active)', r): return 'done'
    return 'open'

sv = s['status_values']
smap = {k: cls(k) for k in sv}
prefixes = sorted({re.sub(r'-[0-9a-zA-Z]+$', '', r['token']) for r in s['records']})
kindmap = {'F': 'finding', 'W': 'win', 'D': 'decision', 'L': 'lesson'}
if all(p in kindmap for p in prefixes) and len(prefixes) > 1:
    ek = '{ ' + ', '.join(f'{p} = "{kindmap[p]}"' for p in prefixes) + ' }'
    kinds = sorted({kindmap[p] for p in prefixes})
else:
    k = {'F': 'finding'}.get(prefixes[0], 'finding') if len(prefixes) == 1 else 'finding'
    ek = f'"{k}"'; kinds = [k]
origins = {r.get('status_origin') for r in s['records'] if r.get('raw_status')}
lines = []
lines.append(f'readme_body = "Migrated from {path}. See the entries."')
lines.append('status_source = "body_label"')
if any(not r.get('raw_status') for r in s['records']) or s.get('no_status'):
    lines.append(f'status_none = "{none_status}"')
lines.append(f'entry_kind = {ek}')
if s.get('sidecar') or inv.get('sidecar'):
    lines.append('sidecar = "retire"')
lines.append(f'\n[[sources]]\npath = "{path}"\nkind = "file"')
lines.append(f'\n[target]\nbox = "{box}"\nlifetime = "{life}"')
lines.append('\n[schema]\nentry_kinds = [' + ', '.join(f'"{k}"' for k in kinds) + ']\ninitial_status = "open"\nhot_cap = 12\nstale_after = "30d"')
lines.append('\n[schema.statuses]\nopen = "open"\nblocked = "blocked"\ndone = "terminal"\ndropped = "terminal"\npromoted = "terminal"\nsuperseded = "terminal"')
if smap:
    lines.append('\n[status_map]')
    for k, v in smap.items(): lines.append(f'{json.dumps(k)} = "{v}"')
first_h1 = True
for sec in s['sections']:
    fl = sec['first_line'].strip()
    if fl == '' or re.search(r'index', fl, re.I) or re.search(r'template', fl, re.I): to = 'drop'
    else: to = 'readme'
    lines.append(f'\n[[sections]]\nsource = "{path}"\nstart = {sec["start"]}\nto = "{to}"')
for p in s.get('possibles', []):
    line = p['line'] if isinstance(p, dict) else p
    lines.append(f'\n[[possibles_inside]]\nsource = "{path}"\nline = {line}')
out = f'{gitdir}/tracker-migration/{b}.toml'
open(out, 'w').write('\n'.join(lines) + '\n')
print(out)
print('prefixes', prefixes, 'kinds', kinds, 'statuses', json.dumps(smap, ensure_ascii=False)[:300])
print('code mentions:', sorted({m['file'] for m in inv['mentions']['code']}))
