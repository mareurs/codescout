"""Print the REPL code and the tool results of the agent between two timestamps (read-only)."""
import json
import sys

PATH, T0, T1 = sys.argv[1], sys.argv[2], sys.argv[3]
with open(PATH, 'r', encoding='utf-8', errors='replace') as f:
    for idx, line in enumerate(f):
        try:
            rec = json.loads(line)
        except Exception:
            continue
        ts = rec.get('timestamp') or ''
        if not (T0 <= ts <= T1):
            continue
        content = (rec.get('message') or {}).get('content')
        if not isinstance(content, list):
            continue
        for b in content:
            t = b.get('type')
            if t == 'tool_use':
                inp = b.get('input') or {}
                code = inp.get('code') if isinstance(inp, dict) else None
                print(f'--- {idx} {ts} tool_use {b.get("name")}')
                print(code if code else json.dumps(inp)[:600])
            elif t == 'tool_result':
                c = b.get('content')
                if isinstance(c, list):
                    c = ' '.join(x.get('text', '') for x in c if isinstance(x, dict))
                print(f'--- {idx} {ts} tool_result')
                print(str(c)[:900])
            elif t == 'text' and rec.get('type') == 'assistant':
                print(f'--- {idx} {ts} assistant text')
                print(b['text'][:600])
