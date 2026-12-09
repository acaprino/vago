use std::error::Error;
use std::fmt;
use std::io::{self, Write};

const USAGE: &str = "\
vago: find, install and keep coding-agent harnesses

Usage:
  vago --identity
  vago --version
  vago --help
";

/// Errors produced while parsing or running a CLI command.
#[derive(Debug)]
pub enum CliError {
    MissingCommand,
    UnexpectedArguments(&'static str),
    UnknownCommand(String),
    Io(io::Error),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCommand => f.write_str(USAGE.trim_end()),
            Self::UnexpectedArguments(flag) => write!(f, "{flag} takes no arguments"),
            Self::UnknownCommand(command) => write!(f, "unknown command: {command}"),
            Self::Io(err) => err.fmt(f),
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::MissingCommand | Self::UnexpectedArguments(_) | Self::UnknownCommand(_) => None,
        }
    }
}

impl From<io::Error> for CliError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

/// Run the Vago command line against `args` (excluding argv[0]), writing output to `out`.
pub fn run<W: Write>(args: &[String], out: &mut W) -> Result<(), CliError> {
    let Some((command, rest)) = args.split_first() else {
        return Err(CliError::MissingCommand);
    };

    match command.as_str() {
        "--identity" => {
            if !rest.is_empty() {
                return Err(CliError::UnexpectedArguments("--identity"));
            }
            write_line(out, &vago_core::identity().to_json())
        }
        "-V" | "--version" => {
            if !rest.is_empty() {
                return Err(CliError::UnexpectedArguments("--version"));
            }
            write_line(out, &format!("{} {}", vago_core::NAME, vago_core::VERSION))
        }
        "-h" | "--help" | "help" => write_text(out, USAGE),
        other => Err(CliError::UnknownCommand(other.to_owned())),
    }
}

fn write_line<W: Write>(out: &mut W, line: &str) -> Result<(), CliError> {
    match writeln!(out, "{line}") {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(CliError::Io(err)),
    }
}

fn write_text<W: Write>(out: &mut W, text: &str) -> Result<(), CliError> {
    match out.write_all(text.as_bytes()) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(CliError::Io(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct BrokenPipeWriter;

    impl Write for BrokenPipeWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn broken_pipe_is_ignored_on_stdout() {
        let args = vec!["--identity".to_owned()];
        let mut out = BrokenPipeWriter;
        assert!(run(&args, &mut out).is_ok());
    }
}
