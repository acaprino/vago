# Changelog

One section per release, newest first: `## <version>` and what changed for whoever uses the app. The section of the
version the files hold is the release's notes on GitHub; the pull request into main is refused without it.

## 0.1.5

- A harness installed once is listed once: OpenCode (npm's launcher and its own program) and Hermes Agent (two launchers in its home) no longer appear twice.
- An update is offered only for a version newer than the one installed.
- Update checks no longer fail on large npm feeds, so Codex updates can be checked.
- The scan of a folder of portable copies ends with a summary.
- Probes of a harness run isolated from your own configuration, and DeepSeek Harness's configuration folder is shown.

## 0.1.4

- Enlarged the harness logos and arranged the README's supported harnesses in a multi-row grid.

## 0.1.3

- Added logos and source credits to the README table of supported harnesses.

## 0.1.2

- Added a README quick start, CLI reference, and light and dark screenshots of simulated harness installations.
- Updated the desktop toolkit dependency to Sigrid 0.0.30.

## 0.1.1

- Updated the desktop app to Imago 0.0.5 and Sigrid 0.0.25, adding animation and sound controls in Settings.

## 0.1.0

- First release of the `vago` command line and `vago-ui` desktop app (built on Imago and Sigrid), packaged in the
  Windows x64 portable archive and installer.
- `vago list [<harness>] [--check-updates] [--json]` discovers installed coding-agent harnesses (Claude Code, Codex,
  OpenCode, Pi, Hermes, DeepSeek Harness and Antigravity CLI) across `PATH`, shims and standard locations, probes their
  versions and optionally checks upstream feeds for updates.
- `vago describe <target> [--json]` inspects an installation's executable, home directory layout, bounded directory
  sizes and markers.
- `vago scan <folder>... [--json]` scans folders for portable and Mukade harness markers and registers discovered
  portable homes.
- `vago versions <harness> [--offline] [--json]` queries available versions from upstream feeds, alongside
  `--identity`, `--version` and `--help`.
- `vago-core` library crate exposing the embedded harness catalog, executable finder, home resolver/inspector, portable
  marker scanner and version feed parsers.
