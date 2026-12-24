# P-012: Releases are versioned from 1.0.0 and built automatically

Summary: Releases carry version numbers, the present state is 1.0.0, and the released executables are built automatically.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-24
Source: user message

## User's words
«Как релизы готовить? Хочу:
1. Версионность (текущую версию назвать как 1.0.0)
2. Авто сборку»

## Decision
Every release has a version number. The state of the product on this day becomes version 1.0.0, so the first version has the commands it has now. The executables of a release are built by automation, not by hand.

## Acceptance criterion
`decision-memory --version` prints the version of the package, the first release is 1.0.0, and its executables come from an automated build.
