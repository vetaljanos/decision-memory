# P-014: The macOS check of a pull request runs on the owner's machine

Summary: The macOS check of a pull request runs on the owner's Mac and is reported to GitHub as a commit status; no self-hosted runner is connected.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-25
Source: user message

## User's words
«а я могу свою машину использовать для макос проверки? Но без демона постоянно подключенного...» Offered (1) a local check with only a status sent to GitHub, recommended, or (2) a temporary self-hosted runner, the user answered: «1».

## Decision
A script runs the formatting, clippy and test checks on the owner's Mac and sets the commit status `check (macos-local)`, which `main` requires in place of the hosted macOS check. CI keeps Linux and Windows. No self-hosted runner is used, because pull requests from forks of a public repository could run their code on it. The executables of a release, also those for macOS, are still built and tested on GitHub's machines [P-012].

## Acceptance criterion
A pull request cannot be merged into `main` without a successful `check (macos-local)` status on its last commit, the CI workflow has no macOS job, and the repository has no self-hosted runner.
