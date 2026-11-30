// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The distribution's description of itself, os-release(5): for the system details and the
//! package manager.

use crate::dbus::clean;

/// Where the distribution describes itself: the first that exists wins.
pub const OS_RELEASE: [&str; 2] = ["/etc/os-release", "/usr/lib/os-release"];

/// The value of `name` in the os-release text `text`: unquoted, with the escapes of double
/// quotes undone and control characters removed.
pub fn field(text: &str, name: &str) -> Option<String> {
    let value = text.lines().rev().find_map(|line| {
        let (key, value) = line.trim().split_once('=')?;
        (key == name).then_some(value)
    })?;
    let value = if let Some(inner) = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        let mut unescaped = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => unescaped.extend(chars.next()),
                c => unescaped.push(c),
            }
        }
        unescaped
    } else if let Some(inner) = value
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    {
        inner.to_owned()
    } else {
        value.to_owned()
    };
    Some(clean(&value))
}

#[cfg(test)]
mod tests {
    use super::field;

    #[test]
    fn os_release_values_are_unquoted() {
        let text = "NAME=\"openSUSE Tumbleweed\"\nID=opensuse-tumbleweed\n\
                    PRETTY_NAME=\"Say \\\"hi\\\" \\\\ \\$HOME\"\nVERSION_ID='20261115'\n";
        assert_eq!(
            field(text, "PRETTY_NAME").as_deref(),
            Some("Say \"hi\" \\ $HOME")
        );
        assert_eq!(field(text, "ID").as_deref(), Some("opensuse-tumbleweed"));
        assert_eq!(field(text, "VERSION_ID").as_deref(), Some("20261115"));
        assert_eq!(field(text, "VERSION"), None);
        assert_eq!(
            field("PRETTY_NAME=\"Evil\u{1b}[31m\u{7}\"\n", "PRETTY_NAME").as_deref(),
            Some("Evil [31m")
        );
    }
}
