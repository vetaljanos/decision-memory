# decision-memory

A command-line tool that keeps a project's decisions as Markdown records and finds the relevant ones, for AI agents and for people.

- The records are plain Markdown files in your repository. There is no database: the search index is built in memory on every run.
- Each decision has an ID, a one-line summary, a status and links to the decisions it replaces or is replaced by.
- `init` writes instructions for coding agents, so that they search the decisions before a task and record new ones.
- The search works offline, by words.

## Install

Download the archive for your system from the [releases page](https://github.com/vetaljanos/decision-memory/releases), unpack it and put `decision-memory` into a directory on your `PATH`. It needs no Rust, Python or Node.

| System | Archive name ends with |
|---|---|
| macOS, Apple silicon | `aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `x86_64-apple-darwin.tar.gz` |
| Linux, x86-64 | `x86_64-unknown-linux-musl.tar.gz` |
| Linux, ARM64 | `aarch64-unknown-linux-musl.tar.gz` |
| Windows, x86-64 | `x86_64-pc-windows-msvc.zip` |

On macOS and Linux, with the target from the table:

```sh
target=aarch64-apple-darwin
version=$(curl -fsSL https://api.github.com/repos/vetaljanos/decision-memory/releases/latest | sed -n 's/.*"tag_name": *"v\([^"]*\)".*/\1/p')
curl -fsSL "https://github.com/vetaljanos/decision-memory/releases/download/v$version/decision-memory-$version-$target.tar.gz" | tar -xz
mkdir -p ~/.local/bin
mv "decision-memory-$version-$target/decision-memory" ~/.local/bin/
```

`~/.local/bin` must be on your `PATH`. `decision-memory --version` shows whether it worked.

`SHA256SUMS` holds the checksums. The executables are not signed by Apple or Microsoft, so the system may warn about them. On macOS, `xattr -d com.apple.quarantine decision-memory` lifts the block on a file downloaded with a browser.

### From source

With a recent stable [Rust](https://www.rust-lang.org/tools/install) toolchain:

```sh
git clone https://github.com/vetaljanos/decision-memory.git
cd decision-memory
cargo install --path . --locked
```

This repository uses Git's SHA-256 object format, so it needs a Git version that supports it.

## Use

Set up a project, in its root directory:

```console
$ decision-memory init
Decision memory is set up in /work/shop
  created decision-memory.toml
  created docs/decisions/.gitkeep
  created AGENTS.md
  created CLAUDE.md
```

`--dir` and `--prefix` choose another directory and ID prefix. `--language en` or `--language ru` sets the language of the decisions (see [Settings](#settings)).

Record a decision and find it again:

```console
$ decision-memory add "Store sessions in signed cookies" --summary "Sessions live in signed cookies, not in a server-side store."
D-001 D-001-store-sessions-in-signed-cookies.md

$ decision-memory search where do sessions live
D-001 [in-force] Sessions live in signed cookies, not in a server-side store.
  cites: — | cited-by: —
```

| Command | What it does |
|---|---|
| `init` | Sets up a project, or brings its agent instructions up to date |
| `add TITLE --summary TEXT` | Creates a decision with the next free ID and the current date; `--body FILE` or `--body -` adds the text |
| `search TEXT` | Finds the decisions that match best |
| `list` | Lists all decisions with their status and summary; `--status STATUS` limits it to one status |
| `show ID` | Shows one decision with its status and links |
| `supersede NEW OLD` | Records in both decisions that the new one replaces the old one; `--partial` for a part of it |
| `next-id` | Prints the next free ID |

Every command takes `--json` for output that programs can read, and `--help`. `decision-memory --version` prints the version.

## Agents

`init` keeps a marked block in `AGENTS.md` and leaves the rest of the file alone. Claude Code gets it through `CLAUDE.md`. Qwen Code reads `AGENTS.md` only in a trusted folder.

## Settings

`decision-memory.toml` in the project root:

| Key | Meaning | Default |
|---|---|---|
| `decision_dir` | Directory of the records | `docs/decisions` |
| `id_prefix` | What the IDs start with | `D` |
| `language` | Language of the records, `en` or `ru` | not checked |
| `layouts` | `single-file` (one decision per file), `multi-decision` (sections `## <ID>` in a file), or both | `["single-file"]` |
| `spec_sources` | Directories and `*.md` files whose sections `search` finds too | none |

With `language` set, `add` refuses a title, summary or body in the other language, and the instructions from `init` tell agents to translate the user's words. Text in code spans within a line and closed code fences is not checked, and English terms in Russian text are fine. Languages are told apart by script only: Russian from English, but not English from German.

After you change a setting, run `decision-memory init` again to update the agent instructions. When the existing records are clearly in one language and the key is not set, `init` proposes the value.

## Licence

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT licence](LICENSE-MIT), at your option.
