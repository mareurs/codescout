#!/usr/bin/env bash
P=${PROBE_DIR:-/tmp/phaseB-probe}
name=$1; title=$2; body=$3; cap=${4:-200}
S=$P/probes/$name
rm -rf "$S" "$P/iso-$name"; mkdir -p "$S/docs/trackers/ledgers/capped" "$P/iso-$name/xdg"
: > "$P/iso-$name/workspace.toml"
export LIBRARIAN_DB=$P/iso-$name/catalog.db LIBRARIAN_WORKSPACE=$P/iso-$name/workspace.toml XDG_DATA_HOME=$P/iso-$name/xdg
export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@e.com GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@e.com
cd "$S" || exit 9
git init -q
printf -- '---\ntitle: Capped\ncommit: new-entries\nentry_cap: %s\nentry_kinds: [note]\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\nBody.\n' "$cap" > docs/trackers/ledgers/capped/readme.md
printf '.codescout/\n' > .gitignore
git add -A; git commit -qm first
codescout box capped add --title "$title" --text body - < "$body"
echo "exit=$?"
git status --porcelain
for f in docs/trackers/ledgers/capped/2*.md; do [ -f "$f" ] || continue; echo "== $f body bytes:"; awk 'BEGIN{n=0} /^---$/{n++; next} n>=2' "$f" | wc -c; done
git log --oneline | head -3
