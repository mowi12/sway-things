// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where the command line writes: stdout or stderr, keeping the first write error instead of
//! returning it, so a command whose output goes nowhere (`sway-things get | head`) still runs to
//! its end, and [`ended`] decides once what the error means for the exit.

use std::fmt;
use std::io::{self, Write};

use sway_things_core::i18n::trf;
use sway_things_core::msg;

use crate::{Exit, error_line};

/// A stream of the command line's output that keeps its first write error. After it, nothing more
/// is written. `writeln!(stream, …)` works on it as on any writer, but returns nothing: the
/// macros call the `write_fmt` of what they write to.
pub struct Stream<'a> {
    inner: &'a mut dyn Write,
    error: Option<io::Error>,
}

impl<'a> Stream<'a> {
    /// A stream that writes to `inner`.
    pub fn new(inner: &'a mut dyn Write) -> Self {
        Self { inner, error: None }
    }

    /// Writes `arguments`, for `write!` and `writeln!`.
    pub fn write_fmt(&mut self, arguments: fmt::Arguments<'_>) {
        if self.error.is_none() {
            self.error = self.inner.write_fmt(arguments).err();
        }
    }

    /// Writes `bytes` as they are.
    pub fn write_all(&mut self, bytes: &[u8]) {
        if self.error.is_none() {
            self.error = self.inner.write_all(bytes).err();
        }
    }

    /// Hands on what is buffered, such as a question without its line end.
    pub fn flush(&mut self) {
        if self.error.is_none() {
            self.error = self.inner.flush().err();
        }
    }

    /// The first write error, if one happened.
    pub fn error(&self) -> Option<&io::Error> {
        self.error.as_ref()
    }
}

impl fmt::Debug for Stream<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stream")
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

/// How the command line ends after a command that ended with `exit`, given what happened to its
/// output `out`. A closed pipe is no failure of the command: whoever reads stopped reading. Any
/// other write error is said on `err` and fails. An error on `err` itself has nowhere to go.
pub fn ended(exit: Exit, out: &Stream<'_>, err: &mut Stream<'_>) -> Exit {
    match out.error() {
        None => exit,
        Some(error) if error.kind() == io::ErrorKind::BrokenPipe => exit,
        Some(error) => {
            // TRANSLATORS: What the command printed couldn't be written, e.g. to a full disk.
            let text = trf(msg!("can't write the output: {error}"), &[("error", error)]);
            writeln!(err, "{}", error_line(&text));
            Exit::Failure
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};

    use super::{Stream, ended};
    use crate::Exit;

    /// A writer that fails every write with `kind`, counting the tries.
    struct Failing {
        kind: io::ErrorKind,
        tries: usize,
    }

    impl Write for Failing {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            self.tries += 1;
            Err(self.kind.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_stream_keeps_its_first_error_and_writes_nothing_after_it() {
        let mut failing = Failing {
            kind: io::ErrorKind::BrokenPipe,
            tries: 0,
        };
        let mut out = Stream::new(&mut failing);
        writeln!(out, "one");
        writeln!(out, "two");
        out.write_all(b"three");
        assert_eq!(
            out.error().map(io::Error::kind),
            Some(io::ErrorKind::BrokenPipe)
        );
        drop(out);
        assert_eq!(failing.tries, 1);
    }

    #[test]
    fn a_closed_pipe_keeps_the_exit_and_another_error_fails_with_a_line() {
        let mut said = Vec::new();
        for (kind, exit, line) in [
            (io::ErrorKind::BrokenPipe, Exit::Refused, false),
            (io::ErrorKind::StorageFull, Exit::Failure, true),
        ] {
            let mut failing = Failing { kind, tries: 0 };
            let mut out = Stream::new(&mut failing);
            writeln!(out, "value");
            said.clear();
            let mut err = Stream::new(&mut said);
            let end = ended(Exit::Refused, &out, &mut err);
            assert_eq!(end, exit);
            let text = String::from_utf8_lossy(&said).into_owned();
            assert_eq!(
                text.starts_with("error: can't write the output: "),
                line,
                "{text}"
            );
        }
        // Nothing failed: the command's own exit.
        let mut written = Vec::new();
        let out = Stream::new(&mut written);
        let mut err = Stream::new(&mut said);
        assert_eq!(ended(Exit::Usage, &out, &mut err), Exit::Usage);
    }
}
