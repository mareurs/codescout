"""Find assistant tool_use blocks of read_file with json_path == $.symbols[0], in one transcript.

Read-only. For the first match: the sent input verbatim, the assistant text of that record, and a
summary of the previous 6 message records (text, tool_use names, tool_result heads).
"""
import json
import sys

PATH = sys.argv[1]
NEEDLE = '$.symbols[0]'


def summarize(rec):
    msg = rec.get('message') or {}
    content = msg.get('content')
    out = []
    if isinstance(content, list):
        for b in content:
            t = b.get('type')
            if t == 'text':
                out.append('text: ' + b['text'][:500].replace('\n', ' '))
            elif t == 'tool_use':
                out.append('tool_use: ' + str(b.get('name')) + ' ' + json.dumps(b.get('input'))[:220])
            elif t == 'tool_result':
                c = b.get('content')
                if isinstance(c, list):
                    c = ' '.join(x.get('text', '') for x in c if isinstance(x, dict))
                out.append('tool_result: ' + str(c)[:700].replace('\n', ' '))
    elif isinstance(content, str):
        out.append('str: ' + content[:300].replace('\n', ' '))
    return out


prev = []
with open(PATH, 'r', encoding='utf-8', errors='replace') as f:
    for idx, line in enumerate(f):
        if '"tool_use"' not in line and '"tool_result"' not in line and '"text"' not in line:
            continue
        try:
            rec = json.loads(line)
        except Exception:
            continue
        msg = rec.get('message') or {}
        content = msg.get('content')
        hit = False
        if rec.get('type') == 'assistant' and isinstance(content, list):
            for b in content:
                if b.get('type') == 'tool_use' and 'read_file' in str(b.get('name')):
                    inp = b.get('input') or {}
                    if inp.get('json_path') == NEEDLE:
                        hit = True
        if hit:
            print('=== HIT line', idx, 'ts', rec.get('timestamp'))
            n = 0
            for b in content:
                if b.get('type') == 'text':
                    print('TEXT:', b['text'][:2000])
                elif b.get('type') == 'tool_use':
                    n += 1
                    if n <= 3 or n % 20 == 0:
                        print('TOOL_USE', n, b.get('name'), json.dumps(b.get('input')))
            print('tool_use blocks in this record:', n)
            print('--- previous message records')
            for p in prev:
                print(p[0], p[1], p[2])
            break
        s = summarize(rec)
        if s:
            prev.append((idx, rec.get('type'), s))
            prev = prev[-6:]
