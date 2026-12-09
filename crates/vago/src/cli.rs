use std::error::Error;
use std::ffi::OsString;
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
pub(crate) enum CliError {
    MissingCommand,
    InvalidUtf8,
    UnexpectedArguments(&'static str),
    UnknownCommand(String),
    Io(io::Error),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCommand => f.write_str(USAGE.trim_end()),
            Self::InvalidUtf8 => f.write_str("command is not valid UTF-8"),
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
            Self::MissingCommand
            | Self::InvalidUtf8
            | Self::UnexpectedArguments(_)
            | Self::UnknownCommand(_) => None,
        }
    }
}

/// Run the Vago command line against `args` (excluding argv[0]), writing output to `out`.
pub(crate) fn run<W: Write>(args: &[OsString], out: &mut W) -> Result<(), CliError> {
    let Some((raw_command, rest)) = args.split_first() else {
        return Err(CliError::MissingCommand);
    };
    let Some(command) = raw_command.to_str() else {
        return Err(CliError::InvalidUtf8);
    };

    match command {
        "--identity" => {
            if !rest.is_empty() {
                return Err(CliError::UnexpectedArguments("--identity"));
            }
            write_stdout(out, format_args!("{}\n", vago_core::identity().to_json()))
        }
        "-V" | "--version" => {
            if !rest.is_empty() {
                return Err(CliError::UnexpectedArguments("--version"));
            }
            write_stdout(
                out,
                format_args!("{} {}\n", vago_core::NAME, vago_core::VERSION),
            )
        }
        "-h" | "--help" | "help" => {
            if !rest.is_empty() {
                return Err(CliError::UnexpectedArguments("--help"));
            }
            write_stdout(out, format_args!("{USAGE}"))
        }
        other => Err(CliError::UnknownCommand(other.to_owned())),
    }
}

fn write_stdout<W: Write>(out: &mut W, args: fmt::Arguments<'_>) -> Result<(), CliError> {
    let result = out.write_fmt(args).and_then(|()| out.flush());
    match result {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(CliError::Io(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FailingWriter {
        write_error: Option<io::ErrorKind>,
        flush_error: Option<io::ErrorKind>,
    }

    impl Write for FailingWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            match self.write_error {
                Some(kind) => Err(io::Error::new(kind, "write failed")),
                None => Ok(buf.len()),
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            match self.flush_error {
                Some(kind) => Err(io::Error::new(kind, "flush failed")),
                None => Ok(()),
            }
        }
    }

    #[test]
    fn broken_pipe_is_ignored_on_write_and_flush() {
        let args = vec![OsString::from("--identity")];

        let mut on_write = FailingWriter {
            write_error: Some(io::ErrorKind::BrokenPipe),
            flush_error: None,
        };
        assert!(run(&args, &mut on_write).is_ok());

        let mut on_flush = FailingWriter {
            write_error: None,
            flush_error: Some(io::ErrorKind::BrokenPipe),
        };
        assert!(run(&args, &mut on_flush).is_ok());
    }

    #[test]
    fn non_broken_pipe_io_error_is_propagated() {
        let args = vec![OsString::from("--identity")];

        let mut on_write = FailingWriter {
            write_error: Some(io::ErrorKind::PermissionDenied),
            flush_error: None,
        };
        assert!(matches!(
            run(&args, &mut on_write),
            Err(CliError::Io(err)) if err.kind() == io::ErrorKind::PermissionDenied
        ));

        let mut on_flush = FailingWriter {
            write_error: None,
            flush_error: Some(io::ErrorKind::PermissionDenied),
        };
        assert!(matches!(
            run(&args, &mut on_flush),
            Err(CliError::Io(err)) if err.kind() == io::ErrorKind::PermissionDenied
        ));
    }
}
