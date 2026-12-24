# P-004: Commands of the first version

Summary: The first version covers search, showing a record, the next free ID, superseding a decision with both records updated, creating a record, and project setup with one `init` command.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-23
Source: user message (answer to BACKLOG Q3)

## User's words
Asked «Какие команды входят в первую версию?», the user chose «Ещё и создание записей», described as: «То же и команда создания записи. В прежнем инструменте команду add убрали как ненужную или вредную.»

«То же» refers to the option «Как сейчас + init»: «Поиск, просмотр, следующий номер, замена решения (правит обе записи) и настройка проекта одной командой init.»

## Decision
The first version provides search, show, next ID, supersede, record creation and `init`. Supersede updates both the new and the old record. Command names other than `init` are not decided here.

## Acceptance criterion
Each of the six operations is available in the released executable, and after one supersede command the links and statuses of both records agree.
