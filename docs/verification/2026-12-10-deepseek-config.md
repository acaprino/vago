# DeepSeek Harness configuration root

On Linux, dsh 0.2.2-rc.5 with an empty temporary DSH_HOME created `profiles/tui/package.json` there when installing Sigrid. `dsh --profile tui --dump-config` included the Sigrid layer after installation. Removing the package and restarting removed the layer. The configuration root is DSH_HOME, defaulting to ~/.dsh. A portable copy uses the same home for configuration.

[Executable suite and current results](https://github.com/acaprino/mukade/blob/develop/docs/verification/harness-support.md)
