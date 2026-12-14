---
kind: box
title: Measures
summary: Standard, re-runnable measurements of how well codescout answers, each with a fixed question set, a script and dated results to compare.
---

# Measures

A measure has a protocol that stays fixed and results that you compare over time. Put the
protocol and the script in a `probe` entry. Put each run in a `measurement` entry that names the
probe, the index version and the build.

Ad-hoc probes of the system's state stay in `quality/probes`. A measure belongs here when it
scores answers against expected answers fixed before the run.
