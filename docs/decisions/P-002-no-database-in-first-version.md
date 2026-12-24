# P-002: No database in the first version

Summary: The first version uses no database: it reads the Markdown records and builds the search index in memory on every run.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-23
Source: user message (answer to BACKLOG Q1)

## User's words
Asked «Обходимся в первой версии без базы данных?», the user chose «Без базы».

Earlier the user wrote: «Есть еще сомнения в sqlite. Не в выборе базы, а именно в необходимости базы.»

## Decision
The first version links no database engine and keeps no lexical index on disk. Every search reads the records and builds the index in memory.

Evidence shown to the user: a prototype returned the same top 5 with and without SQLite in all 232 evaluation cases. Lexical search took 17 ms without and 11 ms with SQLite on 98 records, 171 against 130 ms on 1,000, and about 2 s with either on 10,000.

## Acceptance criterion
The dependency tree of the released executable contains no database engine, and a search on a fresh checkout works without a build step.
