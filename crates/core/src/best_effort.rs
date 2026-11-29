// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Steps that don't stop the whole when they fail, such as saving a note on the side: the failure
//! is noted for the caller to report, and the rest goes on. A step whose failure nobody needs to
//! hear about is no best effort; it says why where it drops its result.

use crate::i18n::Text;

/// The value of `result`; its error, as a text, noted in `problems`.
pub fn best_effort<T, E>(
    result: Result<T, E>,
    problems: &mut Vec<Text>,
    text: impl FnOnce(E) -> Text,
) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            problems.push(text(error));
            None
        }
    }
}

/// Drops the result of a live step whose failure is no failure of the change it belongs to: what
/// it does follows from what is saved already, and something repeats it soon (kanshi's hook as
/// the displays change, sway's next reload). It fails only when sway refuses it, such as a move
/// to a display that went meanwhile, or when the connection broke.
pub fn repeated_later<T, E>(result: Result<T, E>) {
    // Repeated from what is saved, so its failure changes nothing for now.
    drop(result);
}

#[cfg(test)]
mod tests {
    use super::best_effort;
    use crate::i18n::Text;

    #[test]
    fn a_failure_is_noted_and_a_success_passes_its_value() {
        let mut problems = Vec::new();
        let text = |error: &str| Text::data(error);
        assert_eq!(best_effort(Ok::<_, &str>(3), &mut problems, text), Some(3));
        assert_eq!(best_effort(Err::<u8, _>("full"), &mut problems, text), None);
        assert_eq!(problems, [Text::data("full")]);
    }
}
