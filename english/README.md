# Easy Terminal · English edition

Learn the command behind the letters. Type `lx-en tar -xzvf` to see what each flag does, or quote a whole pipeline to follow how data moves between programs.

## What's new in 2.2.0

Seven new packs cover shell builtins, SSH, diagnostics, monitoring, gaming, graphics and files. Use `lx-en --packs` to see them.

```sh
lx-en SSH
lx-en --abbr pid
lx-en /usr
lx-en --error 'bash: ./app: Permission denied'
lx-en docker run -v
lx-en docker compose down -v
```

Uppercase abbreviations open reference entries. Lowercase commands such as `ssh` still open command cards. Try `--dir /var/log` or quote an exact error message. Context rules match the leading subcommands shown above. Global options before the verb may fall back to generic definitions.

## Install on Linux x86-64

From the extracted directory, run these commands. If building from source, first run `cargo build --release` and use `target/release/lx-en` as the source file.

```sh
install -Dm755 ./lx-en "$HOME/.local/bin/lx-en"
export PATH="$HOME/.local/bin:$PATH"
lx-en --help
```

## Try it

```sh
lx-en ls -lah
lx-en tar -xzvf archive.tar.gz
lx-en 'ps aux | grep nginx 2>&1'
lx-en '2>&1'
lx-en chmod 755
lx-en --search disk usage
lx-en --packs
```

Quote operators so your shell passes them to the assistant. Review examples before running them. Warnings cover only selected patterns.

## Optional shell integration

Use `eval "$(lx-en init zsh)"` in Zsh or `eval "$(lx-en init bash)"` in Bash. Press **Alt+K** to explain the current line. Use `lx-en --hotkey show` to check the binding. Integration remembers the previous command for `--last` and `--fix`.

## Vocabulary and privacy

The 12 embedded packs cover 356 commands. This compact edition includes flag expansions and 470 example commands. Selected entries also include detailed flag definitions or memory aids.

Lookups can be stored in the local notebook. Avoid entering secrets. Data lives under `~/.local/share/lx-en` (override with `LX_EN_DATA_DIR`), and project entries use `.lx-en.json`. Try `lx-en --add mytool --en "My Tool" --desc "Inspect a project"`.

By default, lookups use the local dictionary. Only enable `LX_EN_PROBE_HELP=1` if you trust local executables to run with --help. The optional `--add NAME --ai` and `LX_EN_AI=1` features may send command names to an installed AI provider.
