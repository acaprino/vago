<p align="center">
  <img src="apps/desktop/app-icon.svg" width="88" height="88" alt="">
</p>

<h1 align="center">Vago</h1>

<p align="center"><strong>Find and inspect local coding-agent installations.</strong></p>

<p align="center">
  <a href="https://github.com/acaprino/vago/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/acaprino/vago?sort=date&amp;style=flat-square"></a>
  <a href="https://github.com/acaprino/vago/actions/workflows/verify.yml"><img alt="Verify" src="https://img.shields.io/github/actions/workflow/status/acaprino/vago/verify.yml?branch=develop&amp;style=flat-square&amp;label=verify"></a>
  <a href="https://github.com/acaprino/vago/actions/workflows/release.yml"><img alt="Release build" src="https://img.shields.io/github/actions/workflow/status/acaprino/vago/release.yml?branch=main&amp;style=flat-square&amp;label=release%20build"></a>
  <a href="LICENSE"><img alt="Apache-2.0 license" src="https://img.shields.io/github/license/acaprino/vago?style=flat-square"></a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#cli-reference">CLI</a> ·
  <a href="#supported-harnesses">Harnesses</a> ·
  <a href="#development">Development</a> ·
  <a href="https://github.com/acaprino/vago/issues/new">Report a bug</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/harnesses-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/images/harnesses-light.png">
  <img src="docs/images/harnesses-light.png" alt="Vago's Harnesses view showing system and portable installations, with the Aurora Lab portable copy open in Details.">
</picture>

<sub>Vago's inspector with simulated installations, versions, and filesystem paths.</sub>

Vago inventories the coding-agent harnesses on your computer. It shows which executable is active, where it keeps its data, and what other copies it found. Use the desktop inspector or the same discovery commands in a script.

- **Find system installations.** Vago checks `PATH`, shims, and known locations, then probes versions.
- **Inspect the installation you actually use.** See the executable, resolved home, directory usage, and warnings such as a moved or unreadable portable folder.
- **Find existing portable copies.** Scan a folder for `vago-portable.json` markers or legacy Mukade sandboxes and register what Vago recognizes.
- **Check upstream versions.** Look up the configured feed or show update candidates alongside installed versions.

## Quick start

The Windows x64 release provides `Vago-<version>-setup.exe` and `Vago-<version>-windows-x64.zip`. In the portable folder, open `vago-ui.exe` and keep `vago.exe` beside it. The desktop app uses WebView2. [Latest release](https://github.com/acaprino/vago/releases/latest)

Select an installation on **Harnesses** to inspect its executable and home in **Details**. Use **Scan folder for portable copies** to look in a folder you choose.

Or open PowerShell in the portable folder and run:

```powershell
.\vago.exe --version
.\vago.exe list --json
.\vago.exe versions codex --offline
```

The first command prints Vago's version. The next returns the detected installations as JSON. The last reports the configured Codex version source without contacting it.

## CLI reference

| Command | Result |
| --- | --- |
| `vago list [<harness>] [--check-updates]` | Inventory system installations and registered copies. Add `--check-updates` to query upstream feeds. |
| `vago describe <target>` | Inspect an installation shown by `list`. Use a harness ID, an executable path, or a portable copy's name or folder. |
| `vago scan <folder>...` | Find portable copies under the named folders and register recognized installations for later discovery. |
| `vago versions <harness> [--offline]` | Read the versions feed or report its configuration offline. |

All four commands accept `--json`. On Windows, the scan registry defaults to `%LOCALAPPDATA%\Vago\portables.json`. Set `VAGO_PORTABLES_FILE` to use a different file.

## Supported harnesses

<table>
  <tr>
    <td align="center" valign="top" width="164">
      <br>
      <img src="docs/assets/branding/harnesses/claude-code.svg" height="52" alt=""><br>
      <strong>Claude Code</strong><br>
      <code>claude_code</code>
      <br><br>
    </td>
    <td align="center" valign="top" width="164">
      <br>
      <img src="docs/assets/branding/harnesses/codex.svg" height="52" alt=""><br>
      <strong>Codex</strong><br>
      <code>codex</code>
      <br><br>
    </td>
    <td align="center" valign="top" width="164">
      <br>
      <img src="docs/assets/branding/harnesses/opencode.svg" height="52" alt=""><br>
      <strong>OpenCode</strong><br>
      <code>opencode</code>
      <br><br>
    </td>
    <td align="center" valign="top" width="164">
      <br>
      <img src="docs/assets/branding/harnesses/pi.svg" height="52" alt=""><br>
      <strong>Pi</strong><br>
      <code>pi</code>
      <br><br>
    </td>
  </tr>
  <tr>
    <td align="center" valign="top" width="164">
      <br>
      <img src="docs/assets/branding/harnesses/hermes.png" height="52" alt=""><br>
      <strong>Hermes Agent</strong><br>
      <code>hermes</code>
      <br><br>
    </td>
    <td align="center" valign="top" width="164">
      <br>
      <img src="docs/assets/branding/harnesses/deepseek.svg" height="52" alt=""><br>
      <strong>DeepSeek Harness</strong><br>
      <code>deepseek_harness</code>
      <br><br>
    </td>
    <td align="center" valign="top" width="164">
      <br>
      <img src="docs/assets/branding/harnesses/antigravity.svg" height="52" alt=""><br>
      <strong>Antigravity CLI</strong><br>
      <code>antigravity</code>
      <br><br>
    </td>
  </tr>
</table>

> [!NOTE]
> The current release covers discovery, inspection, registration of existing copies, and version checks. Installing, updating, repairing, cleaning, resetting, and launching copies are planned operations. [Project phases](docs/superpowers/specs/2026-12-08-harness-app-design.md#phases)

## Development

`crates/vago-core` holds the harness catalog, executable finder, home resolver, marker reader, and feed parsers. `crates/vago` provides the Rust CLI. `apps/desktop` is the Tauri desktop client built with [Imago](https://github.com/acaprino/imago) and [Sigrid](https://github.com/acaprino/sigrid).

For a discovery issue, include the harness ID, OS, Vago version, and a result with local paths redacted. Work goes to `develop`. [Contributor instructions](AGENTS.md) · [Design](docs/superpowers/specs/2026-12-08-harness-app-design.md) · [Harness facts](docs/superpowers/specs/2026-12-08-vago-harness-facts.md) · [Changelog](CHANGELOG.md)

The [cross-application harness tests](https://github.com/acaprino/mukade/blob/develop/docs/verification/harness-support.md) record the most recent verified version of each CLI, including plugin installation, removal and process shutdown.

## License

[Apache-2.0](LICENSE). See the [harness logo credits](docs/assets/branding/harnesses/README.md) for third-party marks.
