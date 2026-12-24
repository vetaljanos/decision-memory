# P-003: Lexical search by default, a local embedding model as an option

Summary: The first version searches by words (BM25) by default and offers semantic search with a local embedding model that the user turns on separately; an external embedding API is not part of it.
Status: in-force
Supersedes: -
Superseded-by: -
Date: 2026-12-23
Source: user message (answer to BACKLOG Q2)

## User's words
Asked «Нужен ли в первой версии поиск по смыслу (эмбеддинги)?», the user chose «Локальная модель опцией», described as: «Поиск по словам по умолчанию, модель на 130 МБ включается отдельно. Лучше на реальных запросах, но поиск около 100 мс, а проверенная модель плохо работает с русским.»

The alternatives offered were «Только по словам» and «Внешний API опцией».

## Decision
- Without any setup, search is BM25 only and needs no model, network or key.
- Semantic search with a model that runs on the user's machine is part of the first version and is off until the user enables it.
- Which model is used is not decided here.

Evidence shown to the user: a relevant record in the top 5 in 83.3% of cases with BM25 and 84.3% with the local model; 52.6% against 63.2% on the 38 real lookups.

## Acceptance criterion
After installation a search works offline with no model present. With the model enabled, record texts and queries do not leave the machine.
