# P-011: No panel; a `list` command gives the overview

Summary: No panel or other graphical interface is built; a `list` command shows all decisions with their status.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-24
Source: user message

## User's words
The user asked: «Панель нужна подумать?» Given the recommendation (no panel now; a `list` command with ID, status, summary and a filter by status covers most of the need, a static HTML export can follow if wanted) and asked «согласны ли вы с «CLI сейчас, MCP после `B-011`, вместо панели — `list`»», the user answered: «согласен.»

## Decision
The product gets a `list` command for people who need an overview: every decision with its ID, status and summary, with a filter by status. No panel, web page served by the tool or other graphical interface is built until the user asks for one. This adds a command to those of P-004; whether it is part of the first version is not decided here.

## Acceptance criterion
`decision-memory list` prints every record of the store with its ID, status and summary, and can be limited to one status; the repository holds no web or graphical interface.
