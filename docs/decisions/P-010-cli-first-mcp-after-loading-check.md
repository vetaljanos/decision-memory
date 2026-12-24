# P-010: Delivered as a command-line tool; MCP only after the agent loading check

Summary: The first version is delivered as a command-line tool only; an MCP mode is considered after the agent loading check (B-011), and only as a mode of the same executable.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-24
Source: user message

## User's words
The user asked: «а каким образом лучше предоставлять приложение? Стоит ли делать возможность подключения как mcp или оставить как cli? Панель нужна подумать?» Given the recommendation and asked «согласны ли вы с «CLI сейчас, MCP после `B-011`, вместо панели — `list`»», the user answered: «согласен.»

## Decision
The first version is a command-line tool and nothing else: no MCP server, and `init` writes no MCP settings. Whether to add MCP is taken up after B-011 has shown whether Claude Code and Codex run a search from the instruction block; the reason to add it is an agent that does not, or a client without a terminal that the user wants to support. If it is built, it is a subcommand of `decision-memory` that speaks MCP over standard input and output, not a second executable or a daemon.

## Acceptance criterion
`decision-memory --help` of the first version lists no MCP command, and after `init` no MCP server configuration of any agent exists or has changed.
