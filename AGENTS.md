# AGENTS.md — Yaro

Rules for every AI coding agent (Cursor, Claude, Freebuff, Codex, Windsurf, etc.).
Follow these before writing or editing code.

## Mission

Yaro is a **high-performance full-stack web framework in pure Rust**.

- Default: stdlib + custom code. Add a crate only when the human explicitly allows it
- YAML config, custom HTTP / router / templates / CLI
- Compete with Bun.js on measurable speed — **never claim superiority without paired reproducible benchmarks**

## Hard constraints

1. **Crates follow the human.** Default is no external dependencies: keep `Cargo.toml` `[dependencies]` empty and use stdlib + custom code. Add, keep, or remove a crate only when the human says so in the current task (for example: use this library / do not use libraries / I allow this crate / I do not allow this crate). Do not add a crate on your own.
2. **Do not break the scaffold project shape** used by `yaro create project` and app development:

```text
my_project/
├── config.yml
├── urls.yml
├── view.yml
├── locale/          # optional i18n YAML
├── template/
│   └── home.html
├── public/
│   ├── css/
│   ├── js/
│   └── images/
└── src/
 └── main.rs
```

3. **Short, clean, standard Rust.** Small modules, clear names, no clever abstractions, no duplicate logic, no noisy comments, `rustfmt`-friendly.
4. **Security over micro-opts.** Path traversal, request validation, and safe file joins stay mandatory.
5. **Work by priority** (do not skip): P0 Core → P1 Web → P2 CLI → P3 Quality. Finish and test before moving on.
6. **No fake/incomplete features.** A feature is done only with working code + tests.

## Mandatory workflow (every change)

When you **add or edit** framework code, you MUST do all of the following in the same task:

### 1) Tests

- **All tests live under `tests/` only.** Do not add `#[cfg(test)]` modules or `#[test]` functions inside `src/`.
- Use Rust’s built-in `#[test]` in `tests/*.rs`. Add a test crate only when the human explicitly allows it.
- Cover the changed behavior (unit and/or integration) through the crate’s public API.
- For security-sensitive paths (static files, templates, HTTP parsing): add/keep security tests under `tests/`.
- Run `cargo test` and fix failures before finishing.

### 2) Docs (`docs/`)

- Update or add the matching HTML page under `docs/` (multi-page site: `install.html`, `url.html`, `view.html`, …).
- Update `docs/search.json` (`title`, `href`, `tags`, `summary`, `section`) when pages change.
- Keep the neo-brutal docs UI (`docs/assets/style.css`, `search.js`) intact unless the task is explicitly about docs design.
- Do not revive the old SPA (`app.js` / `content.js`).

### 3) Checklist / honesty

- Update `CHECKLIST.md` if a priority item status changes.
- Do not invent RPS/latency wins vs Bun without a real paired benchmark on the same machine.

## Performance rules

Target Bun-class speed with honest measurement:

- Minimize allocations and copies
- Cache parsed YAML and compiled templates
- Efficient static file serving + concurrent connections
- Avoid unnecessary locks
- Fast startup and lean runtime memory
- Prefer simple hot paths over abstraction layers

Measure with `cargo test --test perf_harness -- --nocapture` (and release builds for serious numbers).

## Code style

```rust
// ❌ BAD — abstraction for its own sake, extra deps without permission
// ✅ GOOD — small function, explicit types, std by default

fn mime_from_path(path: &Path) -> &'static str { /* extension match */ }
```

- Prefer `&str` / borrowed data on hot paths when safe
- Explicit errors over silent `unwrap` in library code
- Match existing module layout under `src/` (`http`, `yaml`, `config`, `router`, `template`, `static_files`, `i18n`, `view`, `app`, `cli`)

## CLI & production package

Keep these commands working and documented:

- `yaro create project <name>`
- `yaro run [dir]`
- `yaro build [dir]`

Production layout (directory ≠ binary):

```text
build/<name>/
├── <name>          # executable → ./<name>
├── config.yml
├── urls.yml
├── view.yml
├── template/
├── public/
└── locale/         # optional i18n catalogs
```

## What not to do

- Do not install crates (`cargo add`, rewriting deps) unless the human explicitly allows that crate in the current task
- Do not restructure user projects away from the YAML + `template/` + `public/` model
- Do not skip tests or docs “to save time”
- Do not put tests inside `src/` (`#[cfg(test)]` / inline `#[test]` are forbidden)
- Do not expand scope into unrelated refactors
- Do not commit unless the human asks

## Done definition

A change is complete only when:

1. Code is short, clean, and compiles
2. `cargo test` passes (including new/updated tests under `tests/` only)
3. `docs/` + `search.json` reflect the change
4. Scaffold / create-project structure is preserved
5. Dependencies match the human’s instruction: none added by default; only crates they explicitly allowed
