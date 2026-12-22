<div align="center">

# Yaro

**Full-stack web framework for Rust**

YAML routes and views. HTML templates. Static files. i18n. One CLI.

**Docs:** [uoxone.github.io/yaro](https://uoxone.github.io/yaro/)

**Chat:** [t.me/ooo_framework](https://t.me/ooo_framework) — questions? come talk in the group

</div>

---

## Install

```bash
cargo install yaro
```

## Create and run

```bash
yaro create project my_site
cd my_site
yaro run
```

Open [http://127.0.0.1:8000](http://127.0.0.1:8000).

## What you get

- `urls.yml` and `view.yml` for routes and pages
- HTML templates with `extends`, `block`, and `include`
- Static files from `public/`
- Optional YAML locales in `locale/`
- `yaro build` for a deployable folder with one binary

HTTP/1.1 is served with `hyper` on Tokio.

## From GitHub

```bash
git clone https://github.com/uoxone/yaro.git
cd yaro
cargo install --path .
```

## Remove

```bash
cargo uninstall yaro
```

## Git commit guidelines

| Prefix | When |
| --- | --- |
| ✨ `feat:` | a new feature |
| 🔧 `fix:` | a bug fix |
| ♻️ `refactor:` | a change that does not add a feature or fix a bug |
| 🗑️ `remove:` | code or packages removed |
