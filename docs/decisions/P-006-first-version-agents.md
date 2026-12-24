# P-006: `init` supports Qwen Code, Claude Code and AGENTS.md agents

Summary: In the first version `init` sets up a project for Qwen Code, Claude Code, and Codex and other agents that read AGENTS.md; Cursor's own rule format is not included.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-23
Source: user message (answer to BACKLOG Q4)

## User's words
Asked «Для каких агентов init в первой версии настраивает проект?», the user chose «Qwen Code, Claude Code, Codex и AGENTS.md» and left out the fourth option, «Cursor».

## Decision
`init` can write the agent instructions for Qwen Code, for Claude Code, and into AGENTS.md for Codex and other agents that read that file.

## Acceptance criterion
After `init` in an empty project, each of Qwen Code, Claude Code and Codex loads the instructions and can run a search from them.
