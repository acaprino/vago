# Vago: find, install and keep the coding-agent harnesses

Status: proposed, nothing is built.

- 2026-12-08, the owner decided on a separate app ("Io farei proprio un altro applicativo invece") and named it
  **Vago**, after Vago Biotech in Oni, the lab where the simulated-life dolls are built, repaired and recycled.
- 2026-12-08, the owner narrowed the first version: no security sandbox for now; "un semplice installer e finder di
  sistema delle harness, a riga di comando ma anche interfaccia grafica, che permette di installare, ripristinare,
  pulire, resettare o installare in un formato portable con un launcher suo, un ambiente autonomo, isolato, dove per
  isolato intendo non a livello di sistema ma in una cartella portable". This document is that version.
- 2026-12-08, the owner settled three of its open decisions ("Sì alle prime 3") and then changed the first ("il reset
  cancella tutto subito, no backup"): reset deletes the whole home at once, login included, with no copy and no undo,
  keeping only the program parts that live inside it; portable copies of Pi and DeepSeek Harness carry their own Node;
  a portable Codex is offered only if phase 5's gate passes. They are recorded under "Decided" at the end.
- The facts per harness (install methods, how to tell them apart on disk, uninstall, repair, updates and their
  switches, what a home holds and what of it is disposable, portable recipes, open questions) are in
  [2026-12-08-vago-harness-facts.md](2026-12-08-vago-harness-facts.md), collected on 2026-12-08 from the vendors' pages
  and from Mukade's, Muro's and Shinatama's records. A rule below that names a harness's file or switch takes it
  from there. A fact marked [U] there is unverified and is marked [U] here too: Vago takes no step that rests on it,
  and refuses the operation that needs that step, until a recorded run verifies it.
- An earlier draft (boxes with the system program, Shinatama's placement, `vago-box.json`) was reviewed by four
  readers against Mukade, Muro and Shinatama; what still applies (the extraction from Mukade, Muro's bundling, the
  repository's rules) is kept below.
- 2026-12-08, this design was reviewed by five readers against the facts reference, Mukade, Muro, Shinatama and the
  suite rules; each finding was checked by two skeptics, and the surviving findings are folded in below.
- 2026-12-09, the owner settled Muro's tagline ("Harness plugin manager and harmonizer"), tightened reset recovery,
  Windows console Ctrl+C handling and path canonicalisation, and created `acaprino/vago` with this document; then
  revised moving a portable folder: once created, a portable copy is completely decoupled from Vago — the user can cut,
  paste, rename, copy or delete it anywhere (including another drive or computer without Vago), `vago-launch`
  automatically relocates the harness's internal absolute paths inside the folder on first start at a new path, and
  Vago can still rediscover it through `vago scan`. No open decisions remain.

## Problem Statement

Four places in the suite each hold a part of what a computer's coding-agent programs are, and none of them owns it.

- Mukade finds harness programs and their stores (`catalog/harnesses.json`, `src/exe.rs`, `src/detect/`) because it
  must find the stores to move sessions. Its desktop app also installs them (`src/serve/sandbox.rs`: the vendor's
  installer in a terminal, or an unpinned npm "sandbox" with a home of its own), although its guide says it installs
  none (`docs/usage.md:72-73`) and the installs were never run for real (`next.md:64`). Nothing pins a version, turns a
  self-updater off, repairs, cleans, resets or uninstalls.
- Mukade's live runner (`tests/live/run.mjs`) is the only tested install engine of the suite: exact versions, side by
  side, on Linux. It is test tooling and ships to nobody.
- Muro manages plugins and calls itself "Harness manager", but installs no agent (Muro `README.md:102`). It finds
  harnesses only through the `mukade.exe` it bundles (Muro `crates/muro-desktop-runtime/src/cli.rs:108-131`).
- Shinatama has its own program discovery (`crates/adapter/src/catalog.rs`, `KNOWN_PROGRAMS`) and a designed, not
  built, private copy of a program (ADR-0012 v2, `program = own`).

What a user asks for ("which agents do I have and where", "install Codex", "Claude Code is broken, fix it", "free the
space its logs take", "start Pi from zero", "give me a Claude Code in a folder of its own, with its own login, that
never touches my main one") has no home.

## Scope of the first version

In:

- **Find** every harness installation on the computer: the copies on the system (each with its install method,
  version, executable and home) and the portable copies Vago knows or finds.
- **On the system**, through the vendor's own method: install, update, repair, clean, reset, uninstall, each where the
  facts it rests on are verified ("Support per harness" says which).
- **Portable**: install a harness into one self-contained folder that holds its program, its runtime when it needs one,
  its home, a native launcher and a marker; once created, the folder is decoupled from Vago — it can be moved, renamed,
  copied to another drive or computer, and run without Vago, while `vago scan` can still find it at any time, and Vago
  can update, roll back, repair, clean, reset or remove it when pointed at it. Which harnesses get one, and in which
  phase, is in "Support per harness".
- A command line and a window, the window being a client of the command line.

Out, each a later decision:

- A security sandbox (confining what an agent may read, write or reach). A portable copy is kept apart by its
  variables in a folder, not confined: what a harness keeps outside its home (Antigravity's login in the OS keyring,
  Claude Code's keyless Console sign-ins) stays shared with the system installation, and the programs the agent runs
  (git, ssh, the shell, npm) inherit the copy's variables and read the user's real profile, except where a recipe
  moves a profile-wide one (OpenCode's `XDG_*`, which the recipe's plugin restores for its shell tool; Antigravity's
  `USERPROFILE` and `HOME` [U]). "What stays outside" lists each.
- A portable copy that runs the system program with a private home (Shinatama's "System + Box").
- Shinatama's use of Vago.
- Background update checks: updates are looked up when the user asks.
- A release for macOS and Linux: the first version is published for Windows x64 only (phase 1). The macOS and Linux
  rules below are written into the code, and Verify, which runs on Linux, tests the Linux ones.

## Words

- **Harness**: a coding agent known to the catalog (Claude Code, Codex, OpenCode, Pi, Hermes, DeepSeek Harness,
  Antigravity CLI), by Mukade's ids (`claude_code`, `codex`, `opencode`, `pi`, `hermes`, `deepseek_harness`,
  `antigravity`). Mukade's two other ids, `antigravity_ide` and `vscode_copilot`, name programs whose stores Mukade
  reads and Vago does not manage.
- **Installation**: one copy of a harness's program, with the home it uses. A **system** installation was put there by
  a vendor method (native installer, npm global, WinGet, Homebrew, a package repository, a vendor's managed or source
  installer); several can exist for one harness and share one home. A **portable** installation is a folder made by
  Vago. A **bundled** copy is one another program ships inside itself (the VS Code extension's Claude Code, the agy
  the Antigravity IDE starts): Vago shows it and does not manage it.
- **Home**: the folder (and for Claude Code, when `CLAUDE_CONFIG_DIR` is not set, the `.claude.json` beside it) where a
  harness keeps its login, configuration, sessions, plugins, caches and logs. Which folder it is comes from every
  source the harness reads (Vago's environment, the user's persistent environment, Claude Code's settings), as
  "Finding the harnesses" says. Other programs can use the same home, its **co-tenants**: the Codex and DeepSeek
  Harness desktop apps, Claude Code's IDE extensions and desktop app, the Antigravity IDE and app, and Hermes's named
  profiles, each a home of its own inside the root home, with its own gateway.
- **Repair** is what the owner called "ripristinare": the program is reinstalled at the same version by the same
  method, and the user's data in the home (login, configuration, sessions, plugins) is not touched. The only parts
  of a home a repair rewrites are the program's own (Codex's standalone releases, Pi's managed install) and what the
  vendor's installer records about itself there (Claude Code's install method in `.claude.json`), which the plan
  shows. Where the method cannot reinstall the installed version, repair is refused and update offered. Going back to
  the previous version is `rollback`, for a portable copy only.
- **Clean** deletes only the entries the facts reference marks disposable and verified. **Reset** deletes the whole
  home at once, login included, with no copy and no undo; it keeps only the program parts that live inside the home,
  because deleting them would uninstall the program.

## Operations

| operation | on a system installation | on a portable installation |
|---|---|---|
| install | the vendor's method for this OS (a choice when there are several), at the latest or a given version | a version folder in a new folder, plus runtime, home, launcher and marker |
| update | the vendor's update for the method found (`claude update`, `npm install -g <package>@latest`, the standalone script again, `pi update`, `hermes update`, `agy update`, `winget upgrade`, `brew upgrade`), to the latest or a given version; a version older than the installed one is refused, because the installed one may have migrated the store | the new version beside the current one, checked, then switched; an older one is refused, as on the system (going back is `rollback`) |
| repair | the same version again by the same method; the user's data in the home is not touched. A release folder the vendor would reuse without checking it (Codex's standalone and Pi's managed, both [U]) is renamed aside first, then deleted once the new one passes its check, or put back if it fails. A method that installs only the latest (Pi's managed) repairs only when the latest is the installed version; otherwise Vago offers update | the current version reinstalled into a fresh folder, checked, then swapped |
| rollback | no in the first version: the vendor keeps earlier versions (Claude Code's `versions/`, Codex's standalone releases, Pi's `install/releases/`), but switching to one by hand is unproven and the vendor's updater may move it on | back to the previous version folder |
| clean | delete what the catalog marks disposable and verified, in the home and outside it | the same inside the folder (entries outside it, shared with the system installation, are left to its clean), plus the portable's `cache\`, its `tmp\` except the harness's own temporary data (Claude Code's `tmp\claude\`: scratchpads and pasted images), and versions older than the previous one |
| reset | delete the home, login included, keeping only the program parts that live in it: a fresh home holding them is swapped in, then the old one is deleted; no copy is kept | the same inside the folder |
| uninstall | the vendor's uninstall for the method found; the user's data in the home stays | delete the folder |
| run | start it in a terminal (DeepSeek Harness, which has no terminal UI: `dsh web`) | start its launcher in a terminal (the same) |

Every operation that changes something follows the same rules:

- **A plan first.** The command computes what it will run, write, move, stop and delete, with sizes, and prints it;
  `--dry-run` stops there, `--json` prints it as JSON for the window. Without `--yes` it asks before acting. The plan
  also lists what a vendor's installer does besides installing, which the catalog records per method: Codex's script
  puts its folder on the user `PATH`, ahead of an npm or bun Codex, and offers to uninstall that copy; Claude Code's
  native installer makes the version it is given the auto-update channel and records its method in `.claude.json`;
  Pi's managed installer migrates an npm Pi by uninstalling it [U], so Vago refuses it while an npm Pi exists unless
  the user chooses the migration. A pinned install's change to the update channel is put back where the vendor
  documents how, and otherwise named in the plan.
- **The vendor's command is shown before it runs.** Installers run as `irm … | iex` or `curl … | sh` with whatever the
  vendor serves that day; Vago shows the command and the address and runs it in a terminal the user sees.
- **No elevation.** Vago runs nothing as administrator or with sudo. A method that needs it (apt, dnf) is shown as a
  command for the user to run. A vendor script that may ask for it by itself (Hermes's `install.sh` installs libatomic
  with sudo on glibc Linux) is marked so in the catalog and in the plan, runs only in the terminal the user sees, and
  `--yes` does not skip its confirmation.
- **The right home.** The plan names the home the operation acts on, the source it came from (see "Finding the
  harnesses") and any disagreement. Clean and reset refuse when the sources disagree or one is unreadable, when the
  folder holds no evidence of the harness (no store, configuration or login), or when it is a profile root or a drive
  root; reset's confirmation repeats the absolute path.
- **Not while the home is in use.** A home is in use, whichever copy the target names, while any of these holds: a
  process whose image lies under the program location of any copy that uses this home (bundled copies included), under
  the harness's release, daemon and service-copy folders (Codex's older standalone releases and
  `packages\app-server-daemon\releases`, OpenCode's binary copy in its cache), or under a portable's folder; a `node`
  or `python` process whose command line names a file there (a system Pi, DeepSeek Harness, an npm Codex, Hermes's
  gateway, run by `pythonw` on Windows); a vendor's run marker (Claude Code's `sessions/<pid>.json`, Hermes's
  `gateway.pid`, OpenCode's `service.json` in its state folder, Codex's daemon pid file
  `app-server-daemon/app-server-updater.pid`); a process that holds a file the operation deletes or replaces (the
  Restart Manager on Windows, open files and working folders on macOS and Linux), which for an entry outside the home
  includes the portable copies that write there; a running co-tenant of the home. The operation refuses and names the
  processes. A running DeepSeek Harness is found only by its command line; until a recorded run shows that this works,
  its reset is refused rather than left to the user's word.
- **Other programs in the home.** The catalog records the programs that share a harness's home: the Codex desktop
  app, the DeepSeek Harness desktop app, Claude Code's IDE extensions and desktop app, the Antigravity IDE and app,
  Hermes's named profiles and their gateways. The plan and the confirmation of clean and reset list each one with what
  of its data is deleted and the size (for the Codex desktop app, its threads and `sqlite/codex.db`).
- **Services are stopped first.** What a harness leaves running after its command exits is recorded in the catalog
  with its stop command and how to find it (a pid file, a port, a process): OpenCode's `serve --service`, Hermes's
  gateway (one per profile), Antigravity's `agy remote-control`. Before an update, repair, clean, reset or uninstall,
  of a system copy or a portable, Vago stops those of the home with the vendor's command run in the home's environment
  (`opencode service stop`, `hermes gateway stop` for each profile, `agy remote-control stop`), and the plan says what
  is stopped (Vago does not start it again). A service whose stop command is not recorded (Codex's app-server daemon,
  Claude Code's `claude --bg` sessions and `claude remote-control`) is not stopped: while it runs, the home is in use.
- **One at a time.** A lock per system harness in Vago's data folder, and one per portable in its `.vago\` folder.
- **A journal, written first.** Each step of an operation is appended to `journal.jsonl` in Vago's data folder before
  it runs, and its outcome after (what, when, plan, outcome); the window shows the journal as its history. A lock left
  by a process that is gone marks an interrupted operation: `list` and `describe` report it, and the next command that
  changes something deals with it before anything else. A reset whose new home is in place is finished (the
  `<home>.vago-deleting-<stamp>` folder deleted); one stopped earlier is reverted idempotently (the old folder renamed
  back if moved, each kept program entry moved back from `<home>.vago-new-<stamp>` into `<home>` by checking what is
  present on each side, then `<home>.vago-new-<stamp>` removed). A marker is written through a temporary
  file and a rename.
- **User data is deleted only by four operations**, each after its plan is shown and confirmed: `clean` (verified
  disposable entries only), `reset` (the whole home, no copy kept), `rollback --restore-data` (the databases put back
  lose what was written since the update) and removing a portable. Nothing else deletes.
- **Checked after.** Install, update, repair and reset end by running the program's `--version` with the home's
  environment (a portable's through its launcher); a failure is reported and journaled.

## Finding the harnesses

For each harness of the catalog, `vago list` gathers:

- every copy on `PATH` (`where.exe` / `which -a` semantics, in order), the catalog's known locations that are not on
  `PATH`, and the copies a vendor bundles elsewhere (the VS Code extension's Claude Code; the agy the Antigravity IDE
  starts, once a recorded run gives its path [U]), shown as "bundled, not managed";
- the **method** of each copy, from its signature on disk: for example Claude Code's native launcher is a byte-equal
  copy of `~/.local/share/claude/versions/<version>` (a symlink on macOS and Linux); a path under the npm global
  prefix's `node_modules` is npm; `WinGet\Links` is WinGet (recorded for agy); Codex's standalone install is a
  junction (a symlink on Unix) into `<CODEX_HOME>\packages\standalone`; a Hermes script install is a git checkout in
  its home. The rules per harness are in the facts reference. A copy no rule matches is shown with method `unknown`,
  and so is one that only a rule the facts mark [U] would name (a `WinGet\Packages`, Caskroom or Cellar path; Pi's
  managed `install/managed-install.json`), until a recorded run gives that rule a fixture;
- the **version** (the package's `package.json` for npm copies, without running anything; otherwise `--version` with a
  timeout and the variables of the copy's home, since OpenCode's writes a log line into the home it sees), and whether
  a newer one exists when the user asks (`--check-updates`: the npm registry, the vendor's release feed or manifest);
- the **home** it uses (below), the home's size, whether a login is present (by file, never read), and which of the
  programs the catalog records as sharing that home are present (the Codex and DeepSeek Harness desktop apps, Claude
  Code's IDE extensions and desktop app, the Antigravity IDE and app, Hermes's named profiles and their gateways).
  Copies whose homes resolve to one folder are shown as sharing it;
- the **status**: `ok`; `shadowed` (an earlier copy on `PATH` wins, or on Windows an old Claude Desktop's
  `Claude.exe` in `WindowsApps`, which is not Claude Code); `broken` (the executable fails `--version`, or is the
  placeholder npm 12 leaves when it skips Claude Code's postinstall), with repair offered; `running` (its home is in
  use: a process whose image is under one of the harness's program locations for that home, a node or python process
  whose command line names a file there, or a vendor's run marker naming a live process; who holds a single file is
  looked up only before an operation).

A system copy's home comes from every source the harness reads, because Vago's own environment is often not the one
the harness runs in (a window started from the dock or the Start menu lacks what a shell profile exports): Vago's
environment; the user's persistent environment (`HKCU\Environment` on Windows; on macOS and Linux the login shell's,
read once per run with `$SHELL -lic env`, stdin closed and a timeout); for Claude Code, the `env` block of its user and managed
settings (where the managed file lies on each OS is still to be added to the facts reference, and Claude Code's clean
and reset wait for it); else the catalog's default. A Hermes home also holds its named profiles, `profiles/<name>/`,
each a further home (`active_profile` names the one a bare `hermes` uses). A portable copy's home is the one its
marker names.

`describe` and every plan show the home, the source it came from and any source that says otherwise. All candidate home
paths are canonicalised (resolving symlinks, junctions and Windows 8.3 short paths) before comparing sources or checking
against the user's profile folder and drive roots. Clean and reset
act on a home only when it is certain: they refuse when the sources disagree or one could not be read (the login
shell timed out), when the home holds no evidence of the harness (no store, configuration or login), or when it is a
user's profile folder or the root of a drive. Reset's confirmation repeats the absolute path.

The portable copies are those in the list of known portables, and those `vago scan <folder>` finds by their marker
and adds to it. The list is a per-user file, `portables.json` in the user's application data (`%LOCALAPPDATA%\Vago`
on Windows, `~/Library/Application Support/Vago` on macOS, `${XDG_DATA_HOME:-~/.local/share}/vago` on Linux), not in
the data folder of the `vago` that runs: every `vago` reads it whatever its data folder, so the `vago` Muro bundles
lists the user's copies too. Only the commands that make, find, adopt or remove a portable write it, through a
temporary file and a rename. A listed folder that is gone, or no longer holds its marker, is shown with status
`missing`, not dropped.

Mukade's sandboxes have no marker and are recorded only in the `sandboxes.json` of the Mukade data folder that made
them (`mukade-data` beside that Mukade's executable, or its `MUKADE_DATA_DIR`), which Vago cannot guess. They are
found when the user points Vago at that folder: `vago scan <mukade-data>` reads its `sandboxes.json`, recognises by
its layout a sandbox the file does not list (`app\node_modules\<package>`, `home\`, a launcher whose text says it was
installed by Mukade), and keeps the folder in the same per-user list. They are shown as "made by Mukade", with the
home their launcher sets (for Claude Code `home\.claude`, not `home\`), until Vago adopts them (phase 8).

Detection opens no database and needs no login: it reads paths, links, `package.json` files, the environment and
settings sources above, the process list and version output, and starts nothing but the login shell and `--version`.

## What a home holds, and what clean and reset do

The catalog lists each harness's home as entries (a path, its kind: `login`, `config`, `sessions`, `plugins`,
`program`, `state`, `cache`, `log`, `temp`, `old-version`, `history`; whether it is disposable; its source), the
disposable places outside the home, the services the harness leaves running (how each is detected, and its stop
command when one is verified) and the home's co-tenants, the other programs that keep data in it. They come from the
facts reference.

Clean and reset act on a home, not on one copy: `vago reset claude_code@npm` resets the home that every system copy of
Claude Code and its co-tenants use, and the plan lists them. The home is the one the finder resolved from every source
the harness reads, and the plan shows it with its source. Both refuse when the sources disagree, when the folder holds
no evidence of the harness (no store, configuration or login), when it is a user profile folder or a drive root, while
the home is in use ("Not while the home is in use"), and while a co-tenant, or a service with no verified stop command,
runs. The plan and the confirmation name each co-tenant with what of its data is deleted and the size, and the
services to stop. Once the plan is confirmed, Vago stops them with the vendor's command and checks again before it
acts; it does not start them again.

- **Clean** deletes the entries of kinds `cache`, `log`, `temp` and `old-version` that the facts mark disposable and
  verified, and nothing of another kind. `--deep` adds `history` (for Claude Code `plans/`, `todos/`, `backups/`,
  `downloads/`, which the vendor calls disposable but a user may still want). Where the vendor has its own command for
  a part, Vago runs it instead, once it is verified (Hermes's `hermes pm gc` for its dependency environments and
  tools: the vendor says never to delete them by hand). Clean shows each entry with its size before it deletes.
- **Reset** deletes the whole home, the login included, and leaves a new one. Nothing is copied and there is no undo
  (the owner's decision). Only the entries the table lists as kept stay, because they are the installed program and
  not data: deleting them would uninstall it. The confirmation repeats the home's absolute path (both places for
  Claude Code's default home). A reset that needs a step resting on a [U] fact is refused until a recorded run
  verifies it. Reset is a swap, so that a failure leaves the old home or the new one, never half of each:
  1. Preflight, once the services are stopped: the refusals above, the home and the new folder on one volume, and the
     free space the new folder needs.
  2. Build `<home>.vago-new-<stamp>` on the same volume: journal and move each kept entry into it one by one, then
     write what the catalog puts into a new home.
  3. Rename the home to `<home>.vago-deleting-<stamp>` and the new folder to the home (for Claude Code's default home,
     also `~/.claude.json` to `~/.claude.json.vago-deleting-<stamp>`). The kept entries are back at their own paths,
     so the links into them (Codex's junction, Pi's entrypoint link) resolve again.
  4. Sign out where the vendor's logout also clears a keyring: `codex logout` for a login in the OS credential store,
     and `codex mcp logout <name>` for each MCP server the old configuration names, whose OAuth tokens `codex logout`
     leaves. A failure is reported.
  5. Delete what is named `*.vago-deleting-<stamp>`.
  6. Run `hermes pm repair` for a script-installed Hermes, then the program's `--version` with the home's environment,
     and report a failure.

  Each step (including each kept-entry move) is written to the journal before it runs. The next command that changes
  anything first carries an interrupted reset through: stopped before the new home was in place, it renames the old
  home back if needed, moves every kept entry still in `<home>.vago-new-<stamp>` back into `<home>` idempotently, and
  deletes the new folder; stopped later, it does the steps left. A login kept only in a keyring with no logout command (Claude
  Code's on macOS, Antigravity's) is not touched, and the plan says so.

| harness | login (deleted by reset) | kept by reset | clean (default kinds, verified) | services, co-tenants, notes |
|---|---|---|---|---|
| Claude Code | `.credentials.json` (macOS: the Keychain, not touched) | `local/`, a legacy local npm install, when present | `debug/`, `shell-snapshots/`, `child-logs/`, `logs/`, `image-cache/`, the plugin and skill `.trash/`; outside: the MCP logs in `%LOCALAPPDATA%\claude-cli-nodejs\Cache`, which every copy writes. Not `session-env/` or `sessions/<pid>.json` (state, which Claude Code sweeps itself), nor `%TEMP%\claude\` (scratchpads, pasted images) | the default home is two places, `~/.claude/` and `~/.claude.json`, swapped together; co-tenants: the VS Code extension (and its own CLI copy), the JetBrains plugin, the Claude desktop app; `claude --bg` sessions and `claude remote-control` have no verified stop command: while one runs, clean and reset refuse |
| Codex | `auth.json` and `.sandbox-secrets/`, or the OS credential store, cleared by `codex logout`; MCP OAuth tokens, cleared by `codex mcp logout <name>` | `packages\standalone`; `packages\app-server-daemon`, the daemon's copies (that Codex makes them again is unverified) | `log/`, `.sandbox/`, standalone releases other than the current and the previous one when no process runs from them, `.staging.*` | co-tenant: the Codex desktop app (its `sqlite/codex.db`, its projects tables in `state_5.sqlite`, the threads it shares); the app-server daemon has no verified stop command: while it runs, clean and reset refuse |
| OpenCode | `auth.json` (V1), and the credential table of `opencode.db` | none (a script install's `~/.opencode/bin` is outside the home) | `log/`, the cache folder (where the service keeps its copy of the binary) | the home is the `opencode` folder in each of the four XDG folders (data, config, state, cache), never the XDG folders themselves; `opencode service stop` runs first, for clean as for reset |
| Pi | `auth.json`, `mcp-auth.json` | the managed install's `bin/`, `install/`, `win-git-bash/` | `tmp/extensions/` unless PI_OFFLINE is set (always in a portable: offline, the cached copy is what loads), `install/staging/`, managed releases other than the current one | a Windows managed install points its bash tool at `win-git-bash` through `shellPath` in `settings.json`; writing it into the new home is untested [U], so the reset of a Windows managed Pi is refused until a recorded run verifies it |
| Hermes | `.env`, `auth.json` | `hermes-agent/`, `bin/`, `installs/`, `tools/` (the catalog records the last two as `program`, not the facts' `cache`, so that only `hermes pm gc` reduces them) | `logs/` except the newest `update_receipts/` entry, `cache/` except `cache/partials/`; `hermes pm gc` [U] (only `hermes pm repair` is established for 0.23.x) | `hermes gateway stop` runs first, for the root and for each profile; the named profiles (`profiles/<name>/`) are homes of their own inside the root, and a reset of the root deletes them and lists each; whether Hermes starts on a reset home is untested [U], so reset waits for a recorded run on the pinned version (the vendor's own, `hermes uninstall --data`, is not established for 0.23.x either) |
| DeepSeek Harness | `.credentials.yaml`, `.env` | none | nothing: no part of the home is known to be disposable, so clean refuses | reset is refused until a recorded run shows that a running dsh (node on its `lib/bin.js`) is detected [U]; co-tenant: the DeepSeek Harness desktop app, which shares `~/.dsh` (its `desktop` profile and the shared CLI state); the vendor's cleanup script, which deletes `~/.dsh` whatever DSH_HOME says, is never run |
| Antigravity CLI | none in the home: the login is in the OS keyring, shared by every copy, not touched | `builtin/`, the vendor's skills (that agy writes them again is unverified) | `cache/last_conversations.json` (not `cache/projects.json`, a mapping the user made), `updater/`; in the shared `~/.gemini/config`, plugin `.install-<n>/` staging | the home is `~/.gemini/antigravity-cli` only: `~/.gemini/antigravity` and `~/.gemini/config` belong to or are shared with its co-tenants, the Antigravity IDE and app, and reset does not touch them; `agy remote-control stop` runs first; a running self-updater refuses clean and reset |

## The portable copy

A **portable copy** is one folder that holds everything the harness needs to run apart from the system installation:

```
D:\Agents\claude-work\
  claude.exe                  the launcher (Vago's, named after the harness's command)
  vago-portable.json          what this is: program, versions, home, variables, guards, services
  versions\2.1.332\           one folder per installed version (npm --prefix, or the vendor's binary)
  versions\2.1.340\
  runtime\node-v24.x\         only when the harness needs Node or Python at run time
  home\                       the home: login, configuration, sessions, plugins (Codex: home\.codex)
  cache\  tmp\                npm cache, NODE_COMPILE_CACHE, TEMP and TMP
  .vago\                      lock, database copies taken before an update
```

### The launcher

`vago-launch` is a small native program of the Vago repository, copied into the folder under the harness's command
name (`claude.exe`, `codex.exe`, `opencode.exe`, `pi.exe`, `dsh.exe`, `hermes.exe`, `agy.exe`; without `.exe` on macOS
and Linux). It is completely decoupled from Vago: it never invokes `vago` and never reads or writes
`%LOCALAPPDATA%\Vago\portables.json` or any other file outside its own folder. It reads `vago-portable.json` beside
it; if the folder's current canonical path differs from `last_location`, it first relocates the harness's internal
absolute paths inside the folder according to the marker's `relocate` rules and updates `last_location` ("Movable,
copyable and decoupled from Vago", below). It then clears the inherited variables the marker names, sets the marker's
variables, refuses the guarded subcommands, adds the flags the marker lists, and runs the current version's program
with the arguments it was given. On macOS and Linux it execs the program: no child and no job, so the process, its
signals (Ctrl+C, Ctrl+Z) and its exit status are the program's. On Windows it starts the program on the same
console, installs a `SetConsoleCtrlHandler` callback returning `TRUE` to ignore CTRL_C and CTRL_BREAK (never
`SetConsoleCtrlHandler(NULL, TRUE)`, which child processes inherit and which would suppress Ctrl+C inside the harness:
Claude Code, Codex and Pi interrupt a turn with Ctrl+C), waits, and exits with the program's exit code unchanged. It
uses no kill-on-close job, so what the harness
starts on purpose to outlive it (Services, below) survives as it would from a shell. Its own messages (a refusal,
a relocation error, a broad ACL warning) go to stderr only: stdout is the program's, and hosts parse it (Muro reads
`claude plugin list --json`).

- It is native and not a `.cmd` because Muro refuses `.cmd`, `.bat` and `.ps1` as a harness executable, `cmd.exe`
  caps a command line at 8,191 characters, and batch quoting breaks arguments.
- The folder is autonomous after creation: it needs no Vago to run, move, rename, copy or delete, and adding it to
  `PATH` gives a `claude` that is the portable one. Vago is only an optional external tool to create it (or to scan,
  update, repair, clean, reset and remove it when pointed at the folder).
- Hosts start the launcher as the harness's executable (Mukade's resume, Muro's plugin commands), so they need not
  compose the variables themselves; `vago env` remains for a host that must start the program directly. The launcher's
  path and the home do not change on update, rollback or reset (the launcher reads `current` itself), so a host stores
  them once. The launcher sets the home variable from the marker over whatever a host passed, so a host that sets it
  too (Muro sets it to its target's root) must take that root from `vago list`'s `config.path`.
- **Guards** are the second line against self-updates, after the variables. A guard matches the subcommand, never a
  word anywhere in the arguments. The subcommand is the first argument that is neither an option nor an option's
  value; the marker's `options`, from the catalog, lists the harness's global options and which of them take a value
  (Codex's `-c`, `-m` and `-p` do). After an option it does not list, the next argument may be a value or the
  subcommand, and the launcher refuses if either reading meets a guard. A guard's `command` is one word or more
  (`["gateway", "install"]`); a guard with `unless` lets a call through when the arguments after the subcommand hold
  one of its entries (`<arg>` stands for any positional argument), unless they also hold one of its `always` entries.
  Refused: `claude update`, its alias `claude upgrade` and `claude install`; `codex update`, which from a portable npm
  copy installs into the user's global npm prefix; `opencode upgrade` and `opencode uninstall` (an unguarded OpenCode
  updater finds the user's global copy with `npm list -g` and updates that); `pi update` when it updates Pi itself
  (`{"command": ["update"], "unless": ["--extensions", "--models", "<arg>"], "always": ["self", "pi", "--self",
  "--all", "--force"]}`), so `pi update --extensions`, `--models` and `<source>` pass; `hermes update`, and
  `hermes gateway install`, which registers the gateway to start at logon; `agy update`. `claude plugin install` and
  `claude plugin marketplace update`, which Muro runs through the launcher, pass: their subcommand is `plugin`. A
  refused call exits with an error and prints the guard's `say` (`vago update <folder>`) on stderr.

### The marker

`vago-portable.json`, schema `vago.portable/1`:

```json
{
  "schema": "vago.portable/1",
  "requires": ["env", "unset", "guards", "relocate"],
  "harness": "claude_code",
  "name": "claude-work",
  "made_by": "vago 0.1.0",
  "last_location": "D:\\Agents\\claude-work",
  "home_path_limit": null,
  "home": "home",
  "program": {
    "source": "npm",
    "package": "@anthropic-ai/claude-code",
    "current": "2.1.340",
    "previous": "2.1.332",
    "versions": {
      "2.1.332": { "argv": ["versions/2.1.332/node_modules/@anthropic-ai/claude-code/bin/claude.exe"] },
      "2.1.340": { "argv": ["versions/2.1.340/node_modules/@anthropic-ai/claude-code/bin/claude.exe"] }
    },
    "runtime": null
  },
  "env": {
    "CLAUDE_CONFIG_DIR": { "home": "." },
    "CLAUDE_CODE_TMPDIR": { "path": "tmp" },
    "TEMP": { "path": "tmp" },
    "TMP": { "path": "tmp" },
    "NODE_COMPILE_CACHE": { "path": "cache/node" },
    "npm_config_cache": { "path": "cache/npm" },
    "DISABLE_AUTOUPDATER": { "value": "1" },
    "DISABLE_UPDATES": { "value": "1" }
  },
  "unset": [
    "CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_EXECPATH", "CLAUDE_CODE_MESSAGING_SOCKET", "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_INVOKED_SKILLS", "CLAUDE_CODE_SSE_PORT", "CLAUDE_EFFORT", "CLAUDE_PID", "CLAUDE_PROJECT_DIR",
    "CLAUDE_ENV_FILE", "AI_AGENT", "TRACEPARENT", "CLAUDE_SECURESTORAGE_CONFIG_DIR",
    { "name": "GIT_EDITOR", "if_value_matches": "<Claude Code's helper, from the catalog>" }
  ],
  "guards": [
    { "command": ["update"], "say": "self-update is disabled in portable mode (update with vago update <folder>)" },
    { "command": ["upgrade"], "say": "self-update is disabled in portable mode (update with vago update <folder>)" },
    { "command": ["install"], "say": "self-update is disabled in portable mode (update with vago update <folder>)" }
  ],
  "relocate": [
    { "path": "plugins/installed_plugins.json", "format": "json_paths" },
    { "path": "plugins/known_marketplaces.json", "format": "json_paths" }
  ],
  "login": ["home/.credentials.json"],
  "services": [
    { "name": "claude --bg sessions, claude remote-control", "stop": null }
  ]
}
```

- The variables, guards, `home_path_limit` and `relocate` rules are written from the catalog's recipe when the folder
  is made, so the folder runs and relocates itself without Vago. `relocate` entries are relative to `home` and name the
  files where the harness writes absolute paths inside its own home (e.g. Claude Code's `plugins/installed_plugins.json`
  and `plugins/known_marketplaces.json`; Pi's `sessions/**/*.jsonl` `parentSession` headers and `settings.json`;
  OpenCode's `config/opencode/opencode.json` `file://` URLs; Codex's `config.toml` and, if verified absolute in phase 5,
  `state_*.sqlite` `threads.rollout_path`). `vago repair <folder>` refreshes them from the current catalog.
- `env` values are typed: `{"path": …}` is resolved against the folder, `{"home": …}` against the marker's `home`,
  `{"value": …}` is literal.
- `home` is where the harness's home lies in the folder, fixed when the folder is made or adopted (`home` for a Claude
  Code made by Vago, `home/.codex` for Codex, `home/.claude` for a Mukade sandbox Vago adopted). Clean and reset act on
  it, and the variables that point at the home are written relative to it. `vago repair <folder>` rewrites the other
  variables, the unsets, the guards and the services from the current catalog, but never moves `home`: a change of a
  harness's home layout in the catalog is a migration with its own plan.
- `argv` is kept per version, because where a version puts its executable can change (Codex's native binary inside
  the npm package is found after the install and recorded then). Where there is a runtime it comes first (Pi: the
  folder's Node and the package's `cli.js`, read from its `bin`).
- `unset` holds exact names, never prefixes, as Shinatama ADR-0014 does: the markers a copy started from inside
  another agent would inherit (Shinatama P20; an inherited `CLAUDE_CODE_CHILD_SESSION` silently turns off transcript
  saving), and the variables that would send the program's state elsewhere or change what it runs
  (`CLAUDE_SECURESTORAGE_CONFIG_DIR`, Codex's `CODEX_SQLITE_HOME`, Pi's `PI_MANAGED_INSTALL_ROOT` and
  `PI_SELF_UPDATE_COMMAND`). An entry with `if_value_matches` is cleared only when its value matches (Claude Code's
  `GIT_EDITOR` when it points at Claude's helper).
- The user's own settings pass through: provider and model variables, proxies, `CODEX_CA_CERTIFICATE`,
  `CLAUDE_CODE_GIT_BASH_PATH`. So do the variables that outrank the copy's own login (for Claude Code
  `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_OAUTH_TOKEN`, `CLAUDE_CODE_USE_BEDROCK`, `_VERTEX` and
  `_FOUNDRY`, and `ANTHROPIC_PROFILE` [U]; the catalog lists them per harness) and those that would move a part of the
  home elsewhere (`CLAUDE_CODE_PLUGIN_CACHE_DIR` and the like [U]). `describe` and the window name each one set in
  Vago's or the user's persistent environment, so a key exported in the shell does not silently replace the copy's
  login.
- Vago writes the marker to a temporary file in the folder and renames it over the old one, so an interrupted update
  or rollback leaves the old marker or the new one, never part of one.
- A reader refuses a marker whose `requires` names a key it does not know; other new keys are ignored.

### What making one does

`vago install <harness> --portable <folder> [--version <v>]`:

1. Refuses a folder that is not empty, or whose path is longer than the harness's `home_path_limit`: the longest
   folder path for which the deepest fixed path the recipe puts under it stays within the OS limit. For Codex,
   `<folder>\home\.codex\app-server-control\app-server-control.sock` must stay under about 108 characters, so the
   folder can have at most about 50 (Shinatama D15 saw a 163-character socket path fail).
2. Creates the folder with an owner-only ACL (0700 on macOS and Linux) before it writes anything: the login is a
   plain-text file in `home\`. When a folder is later moved or copied onto another drive or removable medium whose
   destination ACL is broader (including FAT32/exFAT), `describe`, `list` and the launcher warn on stderr about the
   broader ACL rather than refusing to start, so moving the folder never locks the user out.
3. Installs the runtime when the harness needs one at run time (Node for Pi and DeepSeek Harness, and for Codex until
   its native binary is started without `codex.js`; Python through uv for Hermes), from the vendor's official archive,
   checked against the vendor's published checksums.
4. Installs the program: npm with `--prefix versions\<v>`, exact versions only, run with the copy's whole environment
   (the marker's variables and unsets, which put `npm_config_cache`, `NODE_COMPILE_CACHE`, `TEMP` and `TMP` in the
   folder, plus `npm_config_update_notifier=false`): with only its own cache, Claude Code's install wrote 538 files to
   `%TEMP%\node-compile-cache`, and OpenCode's postinstall runs `opencode --version`, which writes the user's real
   log. The user's npmrc stays in force for its registry, proxy, certificates and authentication, and Vago never
   writes to it (no `--location=user`); the recipe's script and optional-dependency switches are given on the command
   line, so an npmrc with `ignore-scripts` or `omit=optional` cannot leave a placeholder
   (`--ignore-scripts=false --include=optional` for Claude Code and OpenCode, whose binaries come from them;
   `--ignore-scripts` for Pi). npm is run by the Node of Vago's tools folder, so that no system Node is needed: the
   version the catalog pins, downloaded from nodejs.org on first need and checked against the SHA-256 the catalog
   records (the release zip carries no Node). Its npm is one the records used, below 12: npm 12 skips Claude Code's
   postinstall and leaves a placeholder, and an install with it waits for a recorded run [U] (with the package's
   `install.cjs` run after the install). Or the vendor's binary or archive where that is the source (Antigravity's
   manifest, checked against its SHA-512).
5. Writes the home files the recipe needs (Codex's `config.toml` with `cli_auth_credentials_store = "file"`,
   `mcp_oauth_credentials_store = "file"` and `check_for_update_on_startup = false`, proposed and untested [U]: phase
   5's gate proves them before a portable Codex is offered; OpenCode's `opencode.json` with `"update": "disable"`, and
   in `config/opencode/plugins/` the plugin that restores the user's own `XDG_*` for the shell tool's children
   (Shinatama D17); the empty folders some harnesses want before their first start), the marker and the launcher.
6. Runs `<launcher> --version`, checks that it names the version, and adds the folder to the per-user list of
   portable copies.

Login happens at the first start, inside the portable, with the harness's own command.

### Rules and limits

- **Updates.** `vago update <folder> [--to <v>]` installs beside the current version, checks it, copies into `.vago\`
  the home's databases as the catalog lists them (Codex's `state_*.sqlite`, `thread_history_1.sqlite` and
  `sqlite/codex.db`, OpenCode's `opencode.db` and `opencode-<channel>.db`, Hermes's `state.db`), then switches
  `current`. They are SQLite in WAL mode, whose `-wal` and `-shm` belong to the live data, so a copy is taken with
  SQLite's backup API or `VACUUM INTO`, never by copying the main file alone, and checked with
  `PRAGMA integrity_check`. `rollback` switches back; `--restore-data` also puts the copied databases back, for a
  harness whose older version cannot open a migrated store. It loses what was written since, so it has its own plan
  and confirmation, and it moves each current database with its `-wal` and `-shm` into `.vago\` as a set before it
  puts the copy back, never writing over them. Two versions are kept; older ones are left to `clean`. A running
  version is never replaced (Windows locks a running `claude.exe`: npm over it exits 0 and the folder reports the new
  version, but npm cannot remove the running exe and leaves a stray `.claude-code-*` folder, Shinatama D16).
- **Movable, copyable and decoupled from Vago.** A portable folder is truly portable: once created, the user can move,
  rename, copy or delete it anywhere (including another drive, removable storage or another computer without Vago), and
  Vago can still find it whenever the user runs `vago scan`. `vago-launch` never calls Vago and never reads or writes
  `%LOCALAPPDATA%\Vago\portables.json`; it touches only files inside its own folder. Because harnesses themselves write
  absolute paths inside `home\` (Claude Code's `plugins/installed_plugins.json` and `plugins/known_marketplaces.json`;
  Pi's `parentSession` headers and `settings.json`; OpenCode's `file://` entries in `opencode.json`; Codex's
  `config.toml` and possibly `state_*.sqlite` `threads.rollout_path`), `vago-launch` compares the folder's canonical
  current path with `last_location` on every start:
  - When equal: zero overhead, immediate launch.
  - When different: `vago-launch` acquires `.vago\`'s lock, checks `home_path_limit` if set (refusing with the exact
    length limit if exceeded, e.g. Codex's ~108-character socket path), then rewrites every path value inside the
    marker's `relocate` targets that matches the `<last_location>` path prefix (handling Windows `\`, `/` and `file://`
    forms at path boundaries, skipping paths that already start with the new location so an interrupted move into a
    subfolder is idempotent, and never touching external paths such as user project repositories). Each modified file is
    written through a temporary file and renamed atomically, and `last_location` in `vago-portable.json` is updated
    last via temporary file and rename, so an interrupted relocation retries cleanly on the next start.
  - Copying a folder creates an independent copy holding a copy of the login: each folder relocates only itself, with
    no shared registry or ID clash.
  - Known OS/harness physical limits remain explicit: on macOS Claude Code's Keychain login is keyed outside the folder
    to `sha256(CLAUDE_CONFIG_DIR)` (on Windows `.credentials.json` lives inside `home\` and moves cleanly with the
    folder). `vago describe` reports `"moved": true` with both paths if a folder was moved and has not been launched
    yet; any mutating Vago command runs the same shared relocation routine before acting. Hosts such as Muro and Vago's
    `portables.json` do not track OS moves automatically: `vago scan <folder>` rediscovers moved or copied folders at
    their new path.
- **What stays outside.** Known writes and reads outside the folder are recorded per harness and shown by `describe`
  and in the window. Those shared with the system installation are left to its clean, never deleted by a portable's.
  - Claude Code: its MCP logs under `%LOCALAPPDATA%\claude-cli-nodejs\Cache` (its switch is untested); `child-logs/`,
    the logs of `claude remote-control`, which stay in the user's `~/.claude` whatever `CLAUDE_CONFIG_DIR` says;
    keyless Console sign-ins and Anthropic profiles in `~/.config/anthropic` or `%APPDATA%\Anthropic`, shared with
    the system install; on macOS its login in the Keychain.
  - Codex: its MCP OAuth tokens in the keyring unless the file store is chosen (step 5), and its `~\.sbx-denybin`.
  - Antigravity: its login in the keyring, shared with every copy.
  - The user skills in `~/.agents/skills`, which Codex reads with no switch, OpenCode unless the test hook
    `OPENCODE_TEST_HOME` is set, Pi unless `--no-skills` or `HOME` is set, and DeepSeek Harness unless
    `DSH_AGENTS_HOME` works [U].
  - The user's git, ssh and shell configuration, which the harness's tools read, except where the copy's variables
    hide it from them: OpenCode's `XDG_*` reach git and hide `~/.config/git/config` (step 5's plugin restores them for
    the shell tool's children), and Antigravity's `USERPROFILE` and `HOME` [U] hide the user's git, ssh and npm
    configuration from the programs agy runs.
- **Services.** What a harness leaves running after its command exits outlives the launcher and is named in the
  marker's `services`, each with the vendor's stop command: OpenCode's `serve --service`, on a fixed port, the same
  for every copy and the system install (`opencode service stop`); Hermes's gateway (`hermes gateway stop`);
  Antigravity's `agy remote-control` (`agy remote-control stop`) and its self-updater, which the recipe turns off;
  Codex's app-server daemon, with its own update loop, and Claude Code's `claude --bg` sessions and
  `claude remote-control`, whose stop is not recorded [U]. Before an update, repair, clean, reset or removal, Vago
  stops each one running with its command in the copy's environment (OpenCode's service keeps a binary copy in the
  cache that clean deletes); while one with no recorded stop runs, the operation is refused. Where a flag avoids a
  service, the launcher adds it: `--standalone` to OpenCode's commands that accept it, and `--no-daemon` to Codex's
  start (Shinatama's smoke test passed on 0.166.0; whether it covers the TUI, `exec` and the app is [U], and phase 5's
  gate tests it).

## Support per harness in the first version

| harness | find | system install / update / uninstall | repair | clean | reset | portable |
|---|---|---|---|---|---|---|
| Claude Code | yes | native installer, npm, WinGet, Homebrew | same version: the native script with the version (it records the install method in `.claude.json` and sets the update channel from that target, which the plan shows; a `DISABLE_UPDATES` in the user's settings may block it [U]); npm `@<v>`, then `install.cjs` if `bin/claude.exe --version` fails (npm 12 leaves a placeholder); WinGet and Homebrew: none, the vendor names no reinstall | yes, once the facts reference records where its managed settings lie on each OS | yes, the same | yes, behind phase 5's gate. Tested: install, side by side, rollback and the update switches on Windows 2.1.311 and 2.1.312 (Shinatama D16), a private home with the system program (D15, D19), an npm install on Linux 2.1.332 without login. Not yet run: login persistence, the interactive mode, a week without self-update, macOS, an npm 12 install |
| Codex | yes | standalone script, npm, Homebrew (npm and Homebrew updates [U]); the script adds its folder to the user `PATH` (first when an npm copy conflicts) and offers to remove that copy, which the plan shows; uninstall of the standalone by Vago's steps [U] (the vendor has none) | `CODEX_RELEASE=<v>` script, with `releases\<v>-<target>` moved aside first [U] (a pinned run deletes `auto-update-version`, which the plan shows); npm `@<v>` [U]; Homebrew: none (no pin) | partial list | yes | behind phase 5's gate: none of its three update channels is proven off |
| OpenCode | yes | npm, script, Homebrew (updates by the same method [U]); uninstall by `opencode uninstall`, whose `--dry-run` gives the plan | the script with `--version <v> --no-modify-path`; npm `@<v>` [U]; Homebrew: none (no pin) | yes | yes | phase 7: the service's fixed port, the update switch, the `XDG_*` its shell tool's children inherit (Shinatama D17), 1.1 GB per version |
| Pi | yes | managed installer (`pi update`; uninstall by the installer's Uninstall choice, [U] on Windows), npm (update [U]); the managed installer may remove an npm Pi it finds [U], so while one exists it runs only when the user picks that migration | npm `@<v> --ignore-scripts` [U]; managed: only when the installed version is the latest, with `install/releases/<v>` moved aside and the installer run again [U], otherwise refused and update offered | yes | yes; a Windows managed Pi with a `shellPath`: refused until a recorded run verifies writing it back [U] | phase 7, with its own Node (22.19 or later) |
| DeepSeek Harness | yes | npm (install observed on Windows 0.2.2-rc.1; update and uninstall [U]) | npm `@<v>` [U] | refused | refused until a recorded run shows that a running dsh is detected (by its `node` command line) | phase 7, with its own Node (24.9 or later) |
| Hermes | yes | vendor script; `hermes update`; uninstall: `hermes gateway uninstall` for a registered gateway, then `hermes uninstall` [U], whose `--dry-run` gives the plan | the vendor script again, pinned with `--commit <sha>` (`-Commit`, with `-InstallDir` and `-HermesHome` matching; reading the commit from the checkout is [U]); `hermes pm repair` for its dependencies | yes; `hermes pm gc` [U] | refused until a recorded run shows that Hermes starts on the emptied home after `hermes pm repair` [U] | later: the recipe (git tag + `uv sync`) is verified on Linux only |
| Antigravity CLI | yes | script, WinGet (install observed; upgrade and uninstall [U]); `agy update`; a script copy is uninstalled by deleting the executable (the vendor has no uninstall; what `agy install` wrote on Windows is [U]) | no: the manifest serves only the current build | yes | `~/.gemini/antigravity-cli` only | later: whether `USERPROFILE` moves its store is disputed, its login cannot be per copy, and a moved `USERPROFILE` hides the user's git, ssh and npm configuration from the programs it runs |

A route marked [U] rests on an unverified fact: Vago refuses it, and says why, until a recorded run verifies it (the
gate of phase 4 or 7). Before any operation, OpenCode's service is stopped with `opencode service stop`, and the
gateway of every Hermes profile with `hermes gateway stop`.

## The command line

| command | what it does |
|---|---|
| `vago list [<harness>] [--check-updates] [--json]` | every installation: the system copies of every harness of the catalog (one record per copy, or one placeholder when none is found), and the portable copies |
| `vago describe <target> [--json]` | one installation: program, method, version; the home, where it came from and any source that disagrees, and its parts with sizes; login present; the credential variables set in the environment that outrank that login (passed through, not cleared); the other programs that share the home (for Hermes, its profiles and their gateways) with what of theirs it holds; what stays outside; services; status, and what is using the home |
| `vago scan <folder>...` | finds portable copies by their marker, and Mukade's sandboxes in a Mukade data folder (by its `sandboxes.json`, or by their layout), and adds them to the user's list of portables |
| `vago versions <harness> [--json]` | the versions the source offers, and the one Vago's own install check last passed |
| `vago install <harness> [--method <m>] [--version <v>]` | on the system, by the vendor's method |
| `vago install <harness> --portable <folder> [--version <v>]` | a portable copy |
| `vago update <target> [--to <v>]` | to the latest or the given version; a version older than the installed one is refused, because a newer one may have migrated the store; going back is `rollback`, for a portable only |
| `vago repair <target>` | the installed version again, by the same method; the user's data in the home is not touched |
| `vago rollback <folder> [--restore-data]` | a portable back to its previous version; `--restore-data` also puts back the databases copied before the update, which loses what was written since, so its plan lists that as a deletion |
| `vago clean <target> [--deep]` | deletes the verified disposable entries; `--deep` adds those of kind `history` |
| `vago reset <target>` | deletes the home, login included, except the program parts inside it; no copy, no undo; the confirmation repeats the home's absolute path |
| `vago uninstall <target>` | a system copy by its method (the home stays), or a portable folder |
| `vago adopt <folder>` | makes a Mukade sandbox a portable copy (phase 8), its store variables keeping the sandbox's paths (for Claude Code `home\.claude`); nothing under `home\` moves |
| `vago run <target> [-- <args>]` | in a terminal; DeepSeek Harness, which has no terminal interface, starts as `dsh web` when no arguments are given |
| `vago env <target> --json` | what a host needs to start the program itself, without the launcher: the current version's `argv`, the variables to set and the exact names to clear, paths absolute |
| `vago --identity` | `{name, version}` as one JSON object, as `mukade --identity` answers: Muro's build checks the tool it bundles with it |

A `<target>` is a harness id (its system installation; with several, `claude_code@npm` or the copy's executable
path), or a portable's folder or name. `update`, `repair` and `uninstall` act on that copy; `clean` and `reset` act on
its home, which other copies and programs may share (Claude Code's native and npm copies and its IDE extensions, the
Codex desktop app): the plan names each, with what of theirs is deleted, and the command refuses while any is in use.

Commands that change something take `--dry-run`, `--yes` and `--json` (the plan, then progress events, one JSON object
per line). `--yes` answers Vago's question, never a vendor's: a vendor script still runs in a terminal the user sees,
and the plan says when it may ask for sudo. Before anything else, such a command finishes or reverts an operation the
journal shows interrupted (it deletes a reset's `*.vago-deleting-*` folder, or undoes the swap). `list`, `describe`,
`versions`, `env` and `--identity` change nothing and take no lock; they report an interrupted operation and leave it,
and they are the only commands a host such as Muro runs.

`list --json` answers `{"schema": "vago.installations/1", "installations": [...]}`, in the finder's order: per
harness, the copies on `PATH` in order, then those at the catalog's other locations, then the bundled ones, then the
portables. A record has `harness`, `kind` (`system` or `portable`), `bundled` (a copy a vendor bundles elsewhere,
"bundled, not managed"), `method`, `name` (e.g. "Claude Code (claude-work)"), `folder` (a portable's, or null),
`executable` {path} (the copy's program, or a portable's launcher), `version`, `home` {path, source, conflicts} (where
the path came from, and what other sources say when they disagree, which makes clean and reset refuse), `config`
{path, source, default} (the plugin configuration folder: for Antigravity `~/.gemini/config`), `active` (first
on `PATH`), `status`. When no copy of a harness is found, its one record is a placeholder: `kind` `system`,
`executable` and `version` null, `status` `not_found`, `home` and `config` as the harness would use them. A new key
is not a breaking change; a removed or renamed one is a new schema.

A portable's `executable` and `config.path` lie in its folder and do not change on update, rollback or reset, so a
host such as Muro stores them once as its target's executable and root. The root is `config.path`, not the folder:
the launcher sets the home variable from the marker, whatever the host passed. A host that wants one copy per harness
(Muro's discovery, the Claude Code it runs, a plugin configuration's default) takes, among the `system` records that
are not `bundled`, the `active` one, else the first, else the placeholder; never a portable or a bundled copy.

## The library and who uses it

One Cargo workspace:

- `vago-core`: the catalog (programs, methods and their signatures, homes and their parts, the portable recipes,
  `home_path_limit`, services), compiled in (`include_str!`) so that Mukade stays one executable with nothing beside
  it; finding installations; reading versions (a `package.json`, else `--version` under a deadline runner of its own);
  reading a marker. No network, no install, no database, a small dependency set. Harnesses are keyed by string ids,
  and an unknown id parses. Its crate folder holds its own `LICENSE` and its `Cargo.toml` declares `license`:
  Shinatama's dependency check, which meets `vago-core` through `mukade`, reads license text only inside a crate's
  own folder.
- `vago-ops`: the operations, with their plans, process runner, locks, journal and downloads.
- `vago-launch`: the launcher. It depends only on the marker reader and internal path relocator of `vago-core`, touches
  nothing outside its own folder, and stays small.
- `vago` (the command line) and `apps/desktop` (the window, `vago-ui`).

| consumer | takes | how |
|---|---|---|
| Mukade | `vago-core` | a Cargo dependency on the tag of a published Vago release that holds it, moved by hand on `develop` once Mukade has adapted; while a move is under way, a full `rev` of Vago's `develop`, replaced by the tag before Mukade's release pull request. Mukade keeps `HarnessId` (its nine ids), `mukade::catalog` (its store half), `mukade::harnesses`, `harness_json` and `mukade.harnesses/1`, and re-exports the `vago-core` it was built with as `mukade::vago` |
| Muro | the `vago` command line | bundled as it bundles `mukade.exe` today (Muro ADR-0023), in place of Mukade: Vago's latest production release, never a pre-release, run only for read-only commands |

The repository is public, like Mukade and Muro: Mukade's Verify fetches `vago-core` from git without credentials, and
Muro's build downloads Vago's release. `vago-core` is not a suite library: `.github/scripts/suite.mjs` does not move
it (it moves Sigrid, Imago and `imago-shell` only, and is the same file in every app), and Mukade moves its pin by
hand.

## What moves out of Mukade

| Mukade today | where it goes |
|---|---|
| `catalog/harnesses.json`, the entries of the seven harnesses: `display`, `binary.name`, `binary.locations`, `binary.beside_store`, `config` | Vago's catalog, which adds what Mukade's lacks: the home variables, the npm package and the update switches, from the facts reference (`SandboxInstall` stays with `sandbox_install` until phase 8; its paths are relative to a sandbox profile and are not the recipe's) |
| the same file: `expansions`, with `Vars` and `expand` of `src/catalog.rs` | `vago-core`; `mukade::catalog` expands its store half with them |
| the same file: `store.*`, `binary.flag`, `binary.env`, `lineage`, `resume`, `interactive_*` | stays in Mukade; `mukade::catalog` reads both halves. A Mukade test checks that the store default of each harness Vago knows lies inside Vago's home default, that every Vago id is a Mukade id, and that every Mukade id but `antigravity_ide` and `vscode_copilot` is a Vago id |
| the same file: the whole entries of `antigravity_ide` and `vscode_copilot` (stores Mukade reads, programs Vago does not manage) | stay in Mukade; `mukade::catalog` and `mukade::exe` read them where Vago's catalog has no entry, so `binary_name` and `harnesses --json` still cover all nine ids |
| `src/exe.rs`: `binary_name`, `on_path`, `spawnable`, `is_batch`, `first_version`, npm `package_version`, `probe_version`, `resolve_source`, and the private helpers they call | `vago-core`, with the override variable as a parameter (`MUKADE_*_EXE` stays Mukade's) and, for `probe_version`, a deadline runner of its own (spawn, wait with a timeout, kill) |
| `src/exe.rs`: `run_*`, `stop_on_signals`, `kill_tree`, `resolve`, `env_var_name`, `version_of` and `version_of_in` (the `--version` cache of `src/cache.rs`, over `vago-core`'s reader); `src/cache.rs`, `src/portable.rs` | stay in Mukade |
| `src/detect/`, `scan`, `locate`, ADR-0001 | stay in Mukade: recognising a store needs its sessions. A scan counts `vago-portable.json` as evidence |
| `Harness::sandbox_install`, `system_install_command`, `src/serve/sandbox.rs` with its six serve requests and Tauri commands, `HarnessView.install_command` and `sandbox_package`, the Harnesses page's Install… button and its sandbox badge and menu, the desktop's Install dialog, the `sandboxes` check of `tests/serve.rs` | leave Mukade in phase 8. Before it stops reading `sandboxes.json`, Mukade's window adds each recorded sandbox's folder to its kept scan folders (`state.scan`), so the sandbox stays listed and stays a hop destination |
| the sandboxes themselves (`<mukade-data>/sandboxes/<harness>-<name>`, recorded in that folder's `sandboxes.json`) | adopted by Vago in phase 8, once `vago scan <mukade-data>` has found them. `vago adopt <sandbox>` writes the recipe's marker, except that for Claude Code its `home`, `CLAUDE_CONFIG_DIR` and `login` keep the sandbox's `home/.claude` (the recipe uses `home`; Codex's `home/.codex`, Pi's `home/.pi/agent`, DeepSeek Harness's `home/.dsh` and OpenCode's XDG folders under `home` already match it); moves `app\` to `versions\<v>\` (`<v>` from its `package.json`); replaces the `.cmd` or shell launcher with `vago-launch`; makes the folder owner-only. Nothing under `home\` moves, since the harness wrote absolute paths into it, and `repair` keeps the marker's paths. A sandbox of a harness Vago makes no portable copy of (Codex, if phase 5's gate fails) is left as it is |
| `tests/live_table.rs` and the `env`, `store` and `install` columns of `tests/live/harnesses.json` | stay in Mukade; in phase 8, when `sandbox_install` goes, the test drops its comparison with the adapter and keeps checking `store.env` against `mukade::catalog` |
| the live runner's install half and its pins | stay in Mukade: the pins are the versions its readers and writers were proved against |

## Mukade, Muro and a portable copy

- **Mukade.** A hop into a portable must write into its store and resume with its program.
  `detect::locate_installation` (the command line's `--root` and `--dest-root`, and `mukade ask`) and the scan's
  `Installation::new` (the window's scanned locations) first ask `vago-core` to read the path's marker; when it is a
  portable copy, the store is the one the marker's variables point at and the engine is the launcher. Mukade's window
  keeps the portable folders the user added among its kept scan folders.
- **Muro's discovery.** Muro reads `vago list --json` (`vago.installations/1`, its records under `installations`).
  `discover_one`, and through it `resolve_executable` (the Claude Code that runs Muro's AI adaptation, project and
  simulator runs) and the MCP placement's `config_default`, takes the `active` record of kind `system` that is not
  bundled, else the first such record; never a portable or a bundled copy; when no copy is found, the single
  placeholder record. Add harness offers every record, keyed by its executable path.
- **A portable copy in Muro** is an ordinary target: `executable` is its launcher (`<folder>\claude.exe`) and `root`
  the record's `config.path` (for Claude Code `<folder>\home`, for Antigravity `<folder>\home\.gemini\config`).
  Neither changes on update, rollback, repair or reset, so Muro stores them once and calls nothing before an
  operation. Muro keeps setting the harness's home variable from `root`; the launcher sets it from the marker and
  overrides what a host passed, so a host must take `root` from `config.path`. Muro never reads the marker itself. A
  target whose root no longer exists is shown as missing and skipped by the overlap check (today one missing root
  makes `save_target` fail for every target, Muro `service.rs:1016-1038`).
- **Muro's bundled Vago.** The known portable copies are a per-user file (`%LOCALAPPDATA%\Vago\portables.json` on
  Windows) that every `vago` reads, whatever its data folder, and Muro runs its bundled `vago` only for read-only
  commands: it lists the user's portable copies and writes nothing of theirs. Muro's build takes Vago's latest
  production release, never a pre-release, as ADR-0023 does for Mukade: from `Vago-<version>-windows-x64.zip` only
  `vago.exe` and `LICENSE` (Muro runs no operation, so it needs no launcher, window or Node), checked with
  `vago --identity` and with `vago list claude_code --json` answering `vago.installations/1`. These changes to Muro
  are listed in phase 8.

## The window

An Imago app on Sigrid's components only. One card per harness, listing its installations (system copies with their
method and status, portable copies); an inspector for the selected installation with what `describe` gives (program,
method, version, the home with its source and any disagreement between sources, the home's parts with sizes, login
present, the other programs that share the home, services, the credential variables that outrank its login, what
stays outside, versions kept); actions Install (system or portable), Check for updates, Update, Repair, Roll back,
Clean, Reset, Uninstall, Run, Open folder. Every action that changes something shows the command line's plan first
(what runs, what is stopped first, what is deleted, the sizes) and runs after the user confirms, with the progress
events streamed; when the command line refuses (sources of the home that disagree, a home in use, a program that
shares it running), the window shows the refusal and its reasons and offers no way past it. Reset's confirmation
repeats the absolute path of the home (for Claude Code also of `.claude.json`) and names what is lost for good
(sessions, configuration, plugins, the login) and, for each other program that shares the home, what of its own is
deleted (the Codex desktop app's threads and `sqlite/codex.db`, a Hermes profile), with the sizes. A rollback that
restores the data names the databases it puts back and says that what was written to them since the update is lost.
An operation that `list` reports interrupted is shown on its installation until the next command that changes
something finishes or reverts it. A History view lists the journal, that outcome included.

## Phases

Each phase ends with something usable and a check. None adds a heavy job to Verify. Vago's `.github/verify.json` has
one `checks` job on `ubuntu-latest`, as Muro's: `imago-check`, `sigrid-check apps/desktop/src`, the type check,
`npm test`, the Rust tests (catalog, finder, plan, journal and marker, on fixture homes and fixture `PATH`s, without
network) and `cargo clippy` for `x86_64-pc-windows-msvc`, which compiles the Windows-only code (ACLs, junctions,
WinGet paths, `HKCU\Environment`, the Restart Manager, the launcher's console handling) without a Windows runner; a
separate `windows` clippy job, as Mukade's, only if a dependency cannot be compiled for Windows on Linux. No browser,
no window, no build of the page or the app. What only Windows or a real install can prove is a manual run recorded
under Vago's `docs/verification`. Operations that change a real home are tried on a separate Windows user account,
not the owner's daily one.

1. **The repository.** The owner creates `acaprino/vago`, public, with `main` and `develop` and `main`'s ruleset, the
   suite's release workflows, the Verify above, the `imago` block and `sigrid-check.config.json`, and `suite.yml`,
   `suite.mjs` and `.github/suite.json` (naming `verify.yml`) from any app. Once Vago carries `suite.yml` and is active
   on `develop`, it joins the list of apps in the first
   line of `suite.yml` and `suite.mjs` by the same one-line change on `develop` of every app that carries them (and in
   the suite paragraph of their AGENTS.md), so the files stay byte-identical, and joins the repositories that a Sigrid
   or Imago release notifies with `suite-release`, if those releases keep such a list. The first version is published
   for Windows x64 only, the one build of the suite's release; its Linux paths are tested by Verify, and a macOS or
   Linux build is one more job in `release.yml`, as its header allows. v0.1.0 is published from `main` before
   anything pins or bundles Vago, with what the repository then builds: the `vago` command line answering
   `--identity`, and `LICENSE`.
2. **`vago-core`, no behaviour change in Mukade.** The program half of the catalog and of `exe.rs` move; Mukade depends
   on it. `vago-core`'s crate folder holds its own `LICENSE` and its `Cargo.toml` declares `license`: Shinatama's
   dependency check reads license text only inside a crate's own folder. The Vago side ends with a release
   (`release.mjs bump`, its `CHANGELOG.md` section, the owner's pull request) whose tag holds `vago-core`; until it is
   published, Mukade's `develop` may pin a full `rev` of Vago's `develop`, replaced by the tag before Mukade's release
   pull request. Gate: a golden test in Mukade's `tests/cli.rs` runs `harnesses --json` with a fixed environment and
   passes unchanged after the move; Mukade's tests pass with only `use` paths changed; Mukade's `dev-<commit>`
   pre-release answers `harnesses --json` on Windows as the released Mukade does on the same computer; Shinatama's
   Verify passes on its `develop` with `mukade` at the new revision, the pin moved by Shinatama's own procedure
   (`scripts/mukade-pin.json`, `Cargo.lock`, `MUKADE_REVISION`, `THIRD_PARTY_NOTICES.md`) in a cloud session; after
   Mukade's release, a Muro `dev-<commit>` whose `tools/PROVENANCE.json` names that release runs `request discover`
   once on Windows (Muro's build bundles Mukade's latest production release, never a pre-release).
3. **The finder.** `list`, `describe`, `scan`, `versions` for all seven harnesses, read-only, each copy with its home
   and the source of that home. Gate: fixtures for every method signature the facts reference verifies (a [U] one
   gives method `unknown` until a recorded run supplies its fixture), for every source of a home, and for a Mukade
   data folder's sandboxes; one run on the owner's Windows computer, its output checked by hand and recorded.
4. **System operations for Claude Code and Codex.** install, update, repair, clean, reset, uninstall, run, the journal.
   Gate: Verify proves on fixture homes each refusal of clean and reset (sources of the home that disagree, a home
   with no evidence of the harness, a profile or drive root, a home in use or shared with a running program) and that
   the next operation finishes or reverts a reset interrupted after each journaled step. On the separate account: each
   operation by each method Vago offers, with the plan compared to what changed on disk (a listing of the home, the
   npm prefix, the install folders, the user `PATH` and the shell profiles before and after); the `--version` Vago
   runs after each reset passes; reset and clean are refused while a Claude Code session, the Codex desktop app or an
   IDE extension uses the home.
5. **Portable copies of Claude Code, then Codex.** The launcher, the marker, Vago's Node (the release its catalog
   pins, fetched from nodejs.org on first need and checked against its SHA-256; Vago's release carries none), update,
   rollback, repair, clean, reset, remove; Mukade's hop into a portable, released first. Gate: make one on another
   drive, one release behind the latest so that every update channel has something to do; the ACL lists only the
   user; sign in, restart, `auth status`; hop a session in with Mukade, from its window and with `--dest-root`, and
   resume it; add it to the released Muro by hand (executable the launcher, root `vago list`'s `config.path`) and
   apply one plugin; then cut-and-paste the folder to a new path on another folder or drive and launch `<launcher>`
   directly without Vago: verify auto-relocation updates `last_location` and internal plugin/state paths without
   touching `%LOCALAPPDATA%\Vago\portables.json`, login still works, plugins still load, resume still works, and
   `vago scan` rediscovers the moved folder (also verify copying the folder produces an independent working copy); diff
   `%USERPROFILE%`, `%LOCALAPPDATA%`, `%TEMP%`, the npm global prefix and the user `PATH`
   (`HKCU\Environment\Path`) around a day of use: nothing outside the folder changes but what "What stays outside"
   lists (Codex's `~\.sbx-denybin`). For Claude Code also: one install recorded with the npm that Vago's Node
   carries, its postinstall run and no placeholder left; a `claude --bg` session and `claude remote-control` outlive
   the terminal, and the run records how Vago stops them. For Codex also: `codex update` refused; the TUI, `exec` and
   `app` run through the launcher (with `--no-daemon`) for the day and for at least the daemon's `update_interval`
   when `app-server-daemon\settings.json` names one, recorded with whether a daemon started anyway; no newer version
   under `versions\` or `packages\app-server-daemon\releases`; `%LOCALAPPDATA%\Programs\OpenAI\Codex` and `~\.codex`
   unchanged; the startup check offers no update; and whether `state_*.sqlite` `threads.rollout_path` holds absolute
   paths is settled and handled by relocation. This run settles the [U] keys of Codex's `config.toml`; if any of
   it fails, Codex portable is not offered.
6. **The window**, over what phases 3 to 5 made; `release.json` takes `vago-ui.exe` as its `exe`. A part Sigrid lacks
   (a plan with sizes, streamed progress, a history list) is first added to Sigrid, generic, and reaches Vago through
   `suite.yml`. Gate: `imago-check`, `sigrid-check` and the type check green in Verify; the window of a
   `dev-<commit>` pre-release driven by hand on Windows through each action's plan, confirmation and refusal,
   recorded under `docs/verification`.
7. **More harnesses.** OpenCode, Pi and DeepSeek Harness, system and portable (Pi and DeepSeek Harness with their own
   Node); then Hermes and Antigravity CLI on the system, and as portable copies once their open questions are answered
   by a recorded run. Gate: phase 4's for each harness and method added, phase 5's (including the real cut-and-paste
   move test without Vago — with forked sessions for Pi and plugin entries in `opencode.json` for OpenCode) for each
   portable. A reset that
   rests on a [U] fact stays refused until such a run verifies it: a Windows managed Pi (its `shellPath`), Hermes
   (whether it starts on the emptied home after `hermes pm repair`), DeepSeek Harness (whether a running `dsh` is
   detected).
8. **Muro and Mukade.** Muro bundles Vago in place of Mukade; its build takes Vago's latest production release, never
   a pre-release, and checks that it answers `vago.installations/1`. Muro's discovery reads that schema; Add harness
   offers every record, keyed by `executable.path`; `resolve_executable` and `config_default` take the first
   `kind: "system"` record that is not bundled, preferring `active`, never a portable or a bundled copy, else the
   single placeholder record; a portable copy is an ordinary target (executable its launcher, root its
   `config.path`), and one whose folder is gone is shown as missing and skipped by the overlap check; Muro runs the
   bundled `vago` only for read-only commands, which list the user's portable copies whatever the data folder; Muro
   updates its tagline and docs from "Harness manager" to "Harness plugin manager and harmonizer". Mukade
   drops its install dialog, its sandboxes (adopted by Vago, each folder first added to the kept scan folders of
   Mukade's window so that it stays a hop destination), `sandbox_install` and `system_install_command` with their
   serve requests, Tauri commands and Harnesses-page controls; `tests/live_table.rs` compares the live runner's table
   with Mukade's store half instead of `sandbox_install`; and Mukade corrects `docs/usage.md:72-73`.

## Risks

- **Changing the user's real installation.** Reset, clean and uninstall act on the home the user works in every day,
  and a reset deletes it for good: sessions Mukade could still move, plugins Muro placed, the configuration, the
  login, and what the programs sharing the home keep there (the Codex and DeepSeek Harness desktop apps, Claude Code's
  IDE extensions and desktop app, the Antigravity IDE and app, Hermes's profiles). A wrong home or a missed process
  cannot be undone. The rules above are the answer: a plan that names the home, where it came from and the sharing
  programs' data; refusal when the home's sources disagree, when it holds no evidence of the harness, when it is a
  profile or drive root, and while anything uses it; verified entries only; reset as a journaled swap of folders that
  the next command that changes something finishes or reverts, then a `--version` check. The facts behind each list
  are recorded with their source, and a step that rests on an unverified one is refused until a recorded run verifies
  it.
- **Vendor installers change without notice, and act beyond the copy they install.** The scripts are live URLs;
  their options and what they write change between releases (Claude Code's npm 12 postinstall, Codex's Windows asset
  names). Codex's offers to remove an npm or bun copy and puts its folder before it on the user PATH, Claude Code's
  native installer makes a pinned version the update channel, and Pi's may uninstall an npm Pi it finds [U]. The
  catalog records these effects per method and the plan names them; Vago records the version of each install check
  and says when an installer's output no longer matches.
- **Self-updates.** Claude Code is off only with both `DISABLE_AUTOUPDATER` and `DISABLE_UPDATES`. Codex has three
  channels (`codex update`, the startup check, the app-server daemon's loop) and none is proven off. OpenCode's switch
  differs between Shinatama's run and the vendor's V2 docs. Antigravity updates itself in the background unless
  `AGY_CLI_DISABLE_AUTO_UPDATE` is set. Pi and Hermes have no switch for their own update command: `pi update` can be
  redirected with `PI_SELF_UPDATE_COMMAND` (pointing it at Vago is untested; an inherited one is cleared), and
  Hermes's `/update` sent from a messaging platform updates it through the gateway. The launcher's guards cover the
  commands, not a background loop, a gateway or a service left running after the launcher exits.
- **Store migration.** A newer version may migrate the home's store on first open, and an older one may not open it
  again. Rollback is proved for one pair each, on Windows: Claude Code 2.1.312 to 2.1.311, Codex 0.164.0 to 0.163.0,
  Pi 1.4.0 to 1.2.0 (Shinatama D16); OpenCode's run was not finished.
- **Disk.** An OpenCode version takes about 1.1 GB through npm and a DeepSeek Harness version about 1.3 GB (Mukade's
  live runner, Linux), a Claude Code version about 340 MB; OpenCode's service also keeps a 247 MB copy of its binary
  in the cache. Two versions are kept per portable.
- **Supply chain.** Installers run with `irm | iex` or `curl | sh`; npm runs install scripts (Claude Code's is
  needed). Portable copies take exact versions and record the package's integrity from the lockfile; runtimes and the
  Node Vago runs npm with are checked against pinned or published checksums, Antigravity's binary against its
  manifest's SHA-512; Vago updates nothing without a user action.
- **Releases in a chain.** A change to where a harness lives reaches Muro only after a production Vago release (the
  owner's merge into `main`) and Muro's next build, which takes the latest production release and never a
  pre-release; it reaches Mukade after its pin moves to the new tag, and Shinatama after its pin of Mukade moves.
  Every `vago-core` change Mukade's release needs waits for a Vago release.
- **Names.** Muro's current tagline "Harness manager" names what Vago now is; in phase 8 Muro updates its tagline and
  docs to "Harness plugin manager and harmonizer".

## Decided

Decided by the owner on 2026-12-08:

1. **Reset deletes everything at once, with no backup** ("il reset cancella tutto subito, no backup", replacing the
   earlier "keep the login by default"): the whole home, login included, except the program parts that live in it.
   No copy is kept and there is no undo. The safety steps (a preflight, refusal when unsure, a swap of folders) keep
   nothing: the old home is deleted as soon as the new one is in place.
2. **Portable copies of Pi and DeepSeek Harness carry their own Node**, in `runtime\`, so the folder runs on a
   computer without Node. Vago installs the Node release line the harness's `engines` asks for (22.19 or later for Pi,
   24.9 or later for DeepSeek Harness), from nodejs.org, checked against its published checksums.
3. **A portable Codex is offered only if phase 5's gate passes.** The gate installs the release before the latest, so
   an update is available throughout, and uses the copy (the TUI, `exec` and `app`, with `--no-daemon`) for a day and at
   least the daemon's `update_interval`, read from `app-server-daemon\settings.json` and recorded. It passes only if
   `codex update` is refused by the launcher; the startup check offers no update; no newer release appears under the
   home's `packages\app-server-daemon\releases` or the folder's `versions\`; the global npm prefix, the user PATH
   (`HKCU\Environment\Path`), `%LOCALAPPDATA%\Programs\OpenAI\Codex` and `~\.codex` are unchanged; and nothing else
   outside the folder is written but the recorded known writes (`~\.sbx-denybin`). Until then Vago offers Codex on the
   system only.

Decided by the owner on 2026-12-09:

4. **Portable folders are truly movable, copyable and decoupled from Vago in v1.** Once created, a portable folder is
   autonomous: the user can cut-and-paste, rename, copy or delete it anywhere (including another drive, removable
   storage or another computer without Vago). `vago-launch` never invokes Vago and never reads or writes
   `%LOCALAPPDATA%\Vago\portables.json`; on first start at a new path (`current_dir != last_location`), it atomically
   rewrites the harness's internal absolute paths inside `home\` from the marker's `relocate` rules and updates
   `last_location`. A broader ACL inherited after moving to another drive or removable medium warns on stderr instead
   of blocking launch. Vago rediscovers moved or copied folders whenever the user runs `vago scan`. Every v1 portable
   harness must pass a real move test (without Vago) in its phase 5 or phase 7 gate.
5. **Muro's tagline is "Harness plugin manager and harmonizer"** (replacing "Harness manager" in Muro's `README.md`
   and desktop/CLI docs in phase 8, or earlier on Muro's `develop`).

## Open decisions for the owner

None.
