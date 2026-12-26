# shellcheck shell=bash
# Sourced by stale-servers.sh and peer-sessions.sh: which server under a launcher the session
# talks to (docs/superpowers/specs/2026-12-25-server-swaps-itself-design.md).
#
# It is the newest one, with one exception. A new server that has proven itself waits, with no
# time limit, for a moment to take over, and until then the old one answers. A launcher ends its
# old server 60 s after a change. So when an older server still lives beside a newest one that
# started more than LAUNCHER_CHANGE_SECS ago, the change has not come: the older one is talked to
# and the newest one waits.
#
# TEST SEAM
#   CODESCOUT_LAUNCHER_CHANGE_SECS  the limit, so that a suite need not wait for it
LAUNCHER_CHANGE_SECS="${CODESCOUT_LAUNCHER_CHANGE_SECS:-90}"
