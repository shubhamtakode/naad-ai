# Contributing to Naad

Thank you for helping build Naad. This document covers local development and **optional tooling** that reduces token use when coding with Cursor, Copilot-style agents, or MCP-aware assistants.

## Prerequisites

- Rust toolchain (see `rust-toolchain.toml`)
- **Linux:** `libasound2-dev` for microphone capture (`cpal`)
- **Windows:** MSVC / C++ Build Tools (Visual Studio Build Tools) for native `cpal` dependencies — not ALSA
- Architecture overview: [ARCHITECTURE.md](ARCHITECTURE.md)
- Repo map for agents: [../AGENTS.md](../AGENTS.md)

```bash
cargo build
cargo test
cargo run -p naad-daemon   # localhost API
cargo run -p naad-cli -- status
```

## Code graph (token-efficient reviews & edits)

Naad is a small Rust workspace, but agents still burn context re-reading files. We recommend **[code-review-graph](https://github.com/tirth8205/code-review-graph)** — a Tree-sitter knowledge graph (Rust is supported) exposed via MCP so tools can fetch blast radius and minimal review context instead of whole files.

### 1. Cursor plugin (recommended in Cursor)

1. Open **Cursor Settings → Plugins** (or the marketplace).
2. Install the **code-review-graph** plugin from [tirth8205/code-review-graph](https://github.com/tirth8205/code-review-graph) (MCP namespace is typically `Code-review-graph`).
3. Ensure **Python 3.10+** is on your `PATH`.

### 2. Python CLI

Install the backend (pick one):

```bash
pip install code-review-graph
# or: pipx install code-review-graph
# or: uv pip install code-review-graph
```

From the repository root:

```bash
code-review-graph build    # first-time parse (~seconds for this repo)
code-review-graph status   # sanity check
code-review-graph update   # after pulls or large edits
```

The graph is stored locally in `.code-review-graph/graph.db` (gitignored). Hooks can keep it updated on save/commit when using the VS Code/Cursor extension.

### 3. MCP in Cursor (project template)

This repo ships a template at [`.cursor/mcp.json.example`](../.cursor/mcp.json.example). The default uses **`uvx`** so you do not need `code-review-graph` on `PATH` (common Windows pitfall with pip `Scripts`).

To enable project-local MCP:

```bash
cp .cursor/mcp.json.example .cursor/mcp.json
```

Windows (cmd): `copy .cursor\mcp.json.example .cursor\mcp.json`  
Windows (PowerShell): `Copy-Item .cursor/mcp.json.example .cursor/mcp.json`

Restart Cursor or reload MCP servers. Merge with your existing `mcp.json` if you already use other servers — do not commit secrets.

If you installed the CLI globally, you may use `"command": "code-review-graph"` with `"args": ["serve"]` instead of `uvx`.

### 4. VS Code / Cursor extension (optional UI)

Recommended extension: **`tirth8205.code-review-graph`** (marketplace name: **Code Review Graph**).

- Visualizes dependencies and blast radius from `.code-review-graph/graph.db`
- See [.vscode/extensions.json](../.vscode/extensions.json) for workspace recommendations

Requires the Python CLI above; use the extension command palette to build the graph if the DB is missing.

### 5. Agent skills / slash commands

With the plugin installed, skills such as **build-graph**, **review-delta**, and **review-pr** apply. In chat you can ask:

- “Build the code review graph for this project”
- “Review my changes since last commit using the graph”

### 6. Ignore patterns (indexing)

| File | Purpose |
|------|---------|
| [`.cursorignore`](../.cursorignore) | Excludes build artifacts and large binaries from Cursor indexing |
| [`.code-review-graphignore`](../.code-review-graphignore) | Excludes paths from graph parsing |

Adjust if you add model weights or local audio under the repo (prefer keeping them outside the tree).

## Pull requests

- Branch from `main` or the current foundation branch if noted in the PR you are stacking on.
- Keep changes focused; match existing crate boundaries in [AGENTS.md](../AGENTS.md).
- No secrets, API keys, or personal `config.toml` / databases in commits.

## Questions

Open a GitHub issue on [shubhamtakode/naad-ai](https://github.com/shubhamtakode/naad-ai) for design questions; refer to the project PRD and ARCHITECTURE docs when proposing larger changes.