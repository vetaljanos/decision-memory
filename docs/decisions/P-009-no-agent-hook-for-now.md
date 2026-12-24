# P-009: No agent hook for now

Summary: For now the product has no agent hook: `init` writes only the instruction block, and an agent runs the search itself.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-24
Source: user message

## User's words
Asked «а хук внедрен в приложение?» and told that there is none (`init` writes only the instruction block; a hook that runs the search for the agent would be a new feature), the user answered: «ладно, пока без хука.»

## Decision
Until the user asks for one, the product provides no hook for any agent: `init` writes no hook settings, and the executable has no hook mode. Agents search because the instruction block tells them to.

## Acceptance criterion
After `init` in an empty project no hook configuration of Qwen Code, Claude Code or Codex exists or has changed, and `decision-memory --help` lists no hook command.
