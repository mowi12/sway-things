// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Building a `String` piece by piece with the formatting of `write!`: [`push!`](crate::push!)
//! and [`pushln!`](crate::pushln!) take the same arguments as `write!` and `writeln!`, but
//! formatting into a `String` can't fail, so they return nothing and no result is dropped.

use std::fmt::{self, Write as _};

/// What [`push!`](crate::push!) and [`pushln!`](crate::pushln!) write into.
pub trait Push {
    /// Appends `arguments`, formatted.
    fn push_fmt(&mut self, arguments: fmt::Arguments<'_>);

    /// Appends `arguments`, formatted, and a line end.
    fn push_line(&mut self, arguments: fmt::Arguments<'_>);
}

impl Push for String {
    fn push_fmt(&mut self, arguments: fmt::Arguments<'_>) {
        #[allow(
            clippy::let_underscore_must_use,
            reason = "formatting into a String can't fail: its write_str always succeeds, and a \
                      Display that returns an error panics in format! as well"
        )]
        let _ = self.write_fmt(arguments);
    }

    fn push_line(&mut self, arguments: fmt::Arguments<'_>) {
        self.push_fmt(arguments);
        self.push('\n');
    }
}

/// Appends formatted text to a `String`, as `write!` does: `push!(text, "{key} = {value}")`.
#[macro_export]
macro_rules! push {
    ($text:expr, $($arguments:tt)*) => {{
        use $crate::push::Push as _;
        $text.push_fmt(::std::format_args!($($arguments)*))
    }};
}

/// Appends formatted text and a line end to a `String`, as `writeln!` does:
/// `pushln!(text, "{key} = {value}")`, or `pushln!(text)` for the line end alone.
#[macro_export]
macro_rules! pushln {
    ($text:expr $(,)?) => {
        $text.push('\n')
    };
    ($text:expr, $($arguments:tt)*) => {{
        use $crate::push::Push as _;
        $text.push_line(::std::format_args!($($arguments)*))
    }};
}

#[cfg(test)]
mod tests {
    #[test]
    fn push_and_pushln_format_like_write_and_writeln() {
        let mut text = String::new();
        let value = 8;
        crate::push!(text, "gaps {value}");
        crate::pushln!(text, " px, {} {:>3}", "inner", 1);
        crate::pushln!(text);
        crate::pushln!(text, r"raw {value}");
        // Through a reference, as a function that is handed the text writes.
        let into = &mut text;
        crate::push!(into, "{{literal}}");
        assert_eq!(text, "gaps 8 px, inner   1\n\nraw 8\n{literal}");
    }
}
