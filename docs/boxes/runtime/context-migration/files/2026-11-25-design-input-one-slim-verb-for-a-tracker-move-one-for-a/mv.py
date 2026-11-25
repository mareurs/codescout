#!/usr/bin/env python3
"""mv.py move OLD [NEWDIR]   | mv.py fixout OLD NEW
move: doc(move) OLD into NEWDIR (default docs/research), repoint inbound citations, fix outbound
relative links, verify against HEAD, commit exact names. Prints a one-screen report."""
import json, os, re, subprocess, sys
ROOT = '/home/marius/work/claude/codescout'
SCR = '/home/marius/.cache/cc-tmp/claude-1000/-home-marius-work-claude-codescout/166477e8-bb8f-48f9-9305-fb2060dc9977/scratchpad'
MV = SCR + '/moves.json'
os.chdir(ROOT)
EXCL = ('.codescout/audit/', 'docs/evals/data/', 'docs/issues/archive/', 'docs/trackers/tracker-hygiene-log.md', 'CLAUDE.md', '.codescout/memories/')

def sh(cmd, check=True):
    r = subprocess.run(cmd, shell=True, capture_output=True, text=True)
    if check and r.returncode:
        sys.exit(f'FAIL {cmd}\n{r.stdout}\n{r.stderr}')
    return r.stdout

def moves():
    return json.load(open(MV)) if os.path.exists(MV) else {}

def save_moves(m):
    json.dump(m, open(MV, 'w'), indent=1)

LINK = re.compile(r'(\]\()([^)\s#]+)(#[^)\s]*)?(\))')

def fix_outbound(old, new, text):
    m = moves(); od, nd = os.path.dirname(old), os.path.dirname(new); log = []
    def rep(mo):
        t = mo.group(2)
        if re.match(r'^[A-Za-z][A-Za-z0-9+.-]*:', t) or t.startswith(('/', '#')):
            return mo.group(0)
        ab = os.path.normpath(os.path.join(od, t))
        fin = m.get(ab) or (ab if os.path.exists(ab) else None)
        if fin is None:
            log.append('UNRESOLVED ' + t); return mo.group(0)
        nt = os.path.relpath(fin, nd)
        if nt != t: log.append(f'{t} -> {nt}')
        return mo.group(1) + nt + (mo.group(3) or '') + mo.group(4)
    return LINK.sub(rep, text), log

def repoint(old, new, prev, nid, files_hint):
    changed = []; skipped = []
    for f in files_hint:
        if f.startswith(EXCL) or f in (new, old) or not os.path.exists(f) or not f.endswith('.md'):
            continue
        if sh(f'git status --porcelain -- "{f}"', False).strip():
            skipped.append(f + ' (dirty)'); continue
        s = open(f).read(); o = s; fd = os.path.dirname(f) or '.'
        for a, b in [(old, new), (os.path.relpath(old, fd), os.path.relpath(new, fd))]:
            s = re.sub(r'(?<![\w./-])' + re.escape(a) + r'(?![\w-])', b, s)
        if prev in s: s = s.replace(prev, nid)
        if s != o:
            open(f, 'w').write(s); changed.append(f)
    return changed, skipped

def commit(subject, body, files):
    for f in files: sh(f'git add -- "{f}"')
    q = ' '.join(f'"{f}"' for f in files)
    msg = subject + '\n\n' + body + '\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\n'
    open(SCR + '/msg.txt', 'w').write(msg)
    sh(f'git commit -q -F {SCR}/msg.txt -- {q}')
    return sh('git log -1 --format="%h %s"').strip()

if sys.argv[1] == 'fixout':
    old, new = sys.argv[2], sys.argv[3]
    s = open(new).read(); t, log = fix_outbound(old, new, s)
    open(new, 'w').write(t)
    print('outbound:', *log, sep='\n  ')
    if t != s:
        print(commit(f'docs(research): links in {os.path.basename(new)} resolve from its new folder',
                     'The relative links were written for docs/trackers/.', [new]))
    sys.exit()

old = sys.argv[2]; ndir = sys.argv[3] if len(sys.argv) > 3 else 'docs/research'
src = open(old).read()
prev = re.search(r"^id: '?([0-9a-f]{16})'?", src, re.M).group(1)
stem = os.path.basename(old)
date = sh(f'git log --diff-filter=A --format=%cs -- "{old}"').split()[-1]
new = f'{ndir}/{stem}' if re.match(r'\d{4}-\d\d-\d\d-', stem) else f'{ndir}/{date}-{stem}'
r = json.loads(sh(f"codescout call doc '{json.dumps(dict(action='move', id=prev, new_rel_path=new))}' 2>/dev/null"))
assert r.get('moved'), r
nid = r['id']
m = moves(); m[old] = new; save_moves(m)
hint = sorted(set(r['inbound_path_citations'] + r['inbound_id_citations']))
changed, skipped = repoint(old, new, prev, nid, hint)
s = open(new).read(); t, log = fix_outbound(old, new, s); open(new, 'w').write(t)
dl = sh(f'git show "HEAD:{old}" | diff - "{new}" | grep -c "^[<>]"', False).strip()
print(f'MOVED {old} -> {new}  id {prev} -> {nid}')
print('repointed:', *changed, sep='\n  ')
if skipped: print('SKIPPED:', *skipped, sep='\n  ')
print('outbound fixed:', *log, sep='\n  ')
print('lines differing from HEAD in the moved file (2 = id only):', dl)
print(commit(f'docs(trackers): {os.path.basename(old)[:-3]} moves to {ndir} as a report',
             f'doc(move) minted id {nid} (was {prev}). Citations of the old path and id point at the new ones.',
             [old, new] + changed))
left = sh(f'git grep -n "{old}" -- . ":!.codescout/audit" ":!docs/evals/data" ":!docs/issues/archive" | cut -c1-130', False)
print('still citing old path:\n' + left)
