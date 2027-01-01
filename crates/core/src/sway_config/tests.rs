// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

use std::io;
use std::path::{Path, PathBuf};

use proptest::prelude::*;

use super::line::{self, Variables};
use super::{
    Diagnostic, DiagnosticKind, Directive, Disk, ExpandError, Files, MemoryFiles, SwayConfig,
    default_path, parse,
};
use crate::command::model;

const MAIN: &str = "/home/me/.config/sway/config";

fn files(main: &str) -> MemoryFiles {
    MemoryFiles::new().var("HOME", "/home/me").file(MAIN, main)
}

fn parsed(main: &str) -> SwayConfig {
    parse(Path::new(MAIN), &files(main))
}

/// The directives as `line: block | name args`.
fn listing(config: &SwayConfig) -> Vec<String> {
    config
        .directives
        .iter()
        .map(|directive| {
            let block = if directive.block.is_empty() {
                String::new()
            } else {
                format!("{} | ", directive.block.join(" "))
            };
            let args: Vec<String> = directive
                .args
                .iter()
                .map(|arg| format!("<{arg}>"))
                .collect();
            let file = directive.file.file_name().unwrap().to_str().unwrap();
            format!(
                "{file}:{}: {block}{} {}",
                directive.line,
                directive.name,
                args.join(" ")
            )
            .trim_end()
            .to_owned()
        })
        .collect()
}

fn kinds(config: &SwayConfig) -> Vec<(usize, DiagnosticKind)> {
    config
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.line, diagnostic.kind.clone()))
        .collect()
}

#[test]
fn directives_have_their_place_and_resolved_arguments() {
    let config = parsed(
        r##"# A comment
   # and an indented one

set $mod Mod4
gaps inner 8
client.focused #4c7899 "#285577" '#ffffff' #2e9ef4   #285577
font "pango:Noto Sans \"Display\" 11"
	focus_follows_mouse no
bindsym $mod+Return exec "foot --title 'my term'"
exec_always swaybg -c "#000000"
"##,
    );
    assert_eq!(
        listing(&config),
        [
            "config:4: set <$mod> <Mod4>",
            "config:5: gaps <inner> <8>",
            "config:6: client.focused <#4c7899> <#285577> <#ffffff> <#2e9ef4> <#285577>",
            "config:7: font <pango:Noto Sans \"Display\" 11>",
            "config:8: focus_follows_mouse <no>",
            // Bindings and exec lines get their arguments as written.
            "config:9: bindsym <Mod4+Return> <exec> <\"foot --title 'my term'\">",
            "config:10: exec_always <swaybg> <-c> <\"#000000\">",
        ]
    );
    assert_eq!(config.diagnostics, []);
    assert_eq!(config.files.len(), 1);
    assert_eq!(&*config.files[0], Path::new(MAIN));
    let font = &config.directives[3];
    assert_eq!(font.text, r#"font "pango:Noto Sans \"Display\" 11""#);
    assert!(font.is(&[], "FONT"));
    assert!(!font.is(&["bar"], "font"));
}

#[test]
fn variables_are_replaced_when_a_line_is_read() {
    let config = parsed(
        r"gaps inner $gap
set $gap 4
gaps inner $gap
set $gap 8
set $gap_outer 2
gaps outer $gap_outer
gaps inner $gap
set $both $gap $gap_outer
gaps $both $$gap \$gap $unset
SET $loud 1
$cmd inner 3
set $cmd gaps
$cmd inner $loud
set novar x
set $empty
",
    );
    assert_eq!(
        listing(&config),
        [
            // Not set yet: stays as written.
            "config:1: gaps <inner> <$gap>",
            "config:2: set <$gap> <4>",
            "config:3: gaps <inner> <4>",
            // A later `set` doesn't change the lines before it.
            "config:4: set <$gap> <8>",
            "config:5: set <$gap_outer> <2>",
            // The longer name wins over its prefix `$gap`.
            "config:6: gaps <outer> <2>",
            "config:7: gaps <inner> <8>",
            "config:8: set <$both> <8> <2>",
            "config:9: gaps <8> <2> <$gap> <\\$gap> <$unset>",
            "config:10: SET <$loud> <1>",
            "config:11: $cmd <inner> <3>",
            "config:12: set <$cmd> <gaps>",
            // The command itself can come from a variable.
            "config:13: gaps <inner> <1>",
            "config:14: set <novar> <x>",
            "config:15: set <$empty>",
        ]
    );
}

#[test]
fn blocks_give_their_directives_a_context() {
    let config = parsed(
        r#"input type:touchpad {
    tap enabled
    # a comment
    natural_scroll enabled
}
input "1267:12377:ELAN1300:00 04F3:3059 Touchpad" tap disabled
input type:keyboard xkb_layout "us,de"
input *
output HDMI-A-1
{
    mode 1920x1080@60Hz
}

seat seat0 hide_cursor 5000
bar {
    position top
    colors {
        statusline #ffffff
    }
    status_command while date; do sleep 1; done
}
mode "resize" {
    bindsym Left resize shrink width 10px
}
set $id type:pointer
input $id {
    accel_profile flat
}
gaps inner 4
"#,
    );
    assert_eq!(
        listing(&config),
        [
            "config:2: input type:touchpad | tap <enabled>",
            "config:4: input type:touchpad | natural_scroll <enabled>",
            // The one-line form reads the same as the block.
            "config:6: input 1267:12377:ELAN1300:00 04F3:3059 Touchpad | tap <disabled>",
            "config:7: input type:keyboard | xkb_layout <us,de>",
            "config:8: input <*>",
            // A brace on the next line belongs to the line before it.
            "config:11: output HDMI-A-1 | mode <1920x1080@60Hz>",
            "config:14: seat seat0 | hide_cursor <5000>",
            "config:16: bar | position <top>",
            "config:18: bar colors | statusline <#ffffff>",
            "config:20: bar | status_command <while> <date;> <do> <sleep> <1;> <done>",
            // Inside `mode`, sway keeps the quotes of the whole line.
            "config:23: mode \"resize\" | bindsym <Left> <resize> <shrink> <width> <10px>",
            "config:25: set <$id> <type:pointer>",
            // The name of a block is resolved for every line in it.
            "config:27: input type:pointer | accel_profile <flat>",
            "config:29: gaps <inner> <4>",
        ]
    );
    assert_eq!(config.diagnostics, []);
    assert!(config.directives[0].is(&["INPUT", "type:touchpad"], "Tap"));
}

#[test]
fn continued_lines_are_one_directive() {
    let config = parsed(
        "bindsym Mod4+Shift+e exec swaynag -t warning \\\n    -m 'Exit?' \\\n    -B 'Yes' 'swaymsg exit'\n\
         # a comment doesn't continue \\\n\
         gaps inner 8\n\
         font monospace\\",
    );
    assert_eq!(
        listing(&config),
        [
            "config:1: bindsym <Mod4+Shift+e> <exec> <swaynag> <-t> <warning> <-m> <'Exit?'> \
             <-B> <'Yes'> <'swaymsg exit'>",
            "config:5: gaps <inner> <8>",
            // A backslash at the very end of the file is just that.
            "config:6: font <monospace\\>",
        ]
    );
    assert_eq!(
        config.directives[0].text,
        "bindsym Mod4+Shift+e exec swaynag -t warning     -m 'Exit?'     -B 'Yes' 'swaymsg exit'"
    );
}

#[test]
fn includes_are_read_in_place_and_in_order() {
    let files = files(
        "gaps inner 1\n\
         set $dir config.d\n\
         include $dir/*.conf\n\
         gaps inner 2\n\
         include ~/.config/sway/sway-things/*.conf\n\
         include /etc/sway/config.d/*\n\
         gaps inner 3\n",
    )
    .file(
        "/home/me/.config/sway/config.d/20-b.conf",
        "gaps outer $outer\n",
    )
    .file(
        "/home/me/.config/sway/config.d/10-a.conf",
        "set $outer 5\ninclude nested/deep.conf\n",
    )
    .file(
        "/home/me/.config/sway/config.d/nested/deep.conf",
        "smart_gaps on\n",
    )
    .file(
        "/home/me/.config/sway/sway-things/10-input.conf",
        "input type:touchpad tap enabled\n",
    );
    let config = parse(Path::new(MAIN), &files);
    assert_eq!(
        listing(&config),
        [
            "config:1: gaps <inner> <1>",
            "config:2: set <$dir> <config.d>",
            "10-a.conf:1: set <$outer> <5>",
            // Relative to the file the include is in.
            "deep.conf:1: smart_gaps <on>",
            // Variables carry over to the files read later.
            "20-b.conf:1: gaps <outer> <5>",
            "config:4: gaps <inner> <2>",
            "10-input.conf:1: input type:touchpad | tap <enabled>",
            "config:7: gaps <inner> <3>",
        ]
    );
    let names: Vec<_> = config
        .files
        .iter()
        .map(|file| file.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "config",
            "10-a.conf",
            "deep.conf",
            "20-b.conf",
            "10-input.conf"
        ]
    );

    // Every include with what it stood for, in the order sway met them.
    let includes: Vec<_> = config
        .includes
        .iter()
        .map(|include| (include.line, include.pattern.as_str(), include.loaded.len()))
        .collect();
    assert_eq!(
        includes,
        [
            (3, "config.d/*.conf", 2),
            (2, "nested/deep.conf", 1),
            (5, "~/.config/sway/sway-things/*.conf", 1),
            (6, "/etc/sway/config.d/*", 0),
        ]
    );
    assert_eq!(
        config.includes[2].paths,
        [PathBuf::from(
            "/home/me/.config/sway/sway-things/10-input.conf"
        )]
    );
    // The glob in /etc matches nothing, which sway skips silently.
    assert_eq!(
        kinds(&config),
        [(
            6,
            DiagnosticKind::IncludeNotFound {
                path: PathBuf::from("/etc/sway/config.d/*")
            }
        )]
    );
}

#[test]
fn includes_that_cannot_be_followed_are_reported() {
    let files = files(
        "include $(hostname).conf\n\
         include \"`hostname`.conf\"\n\
         include ~root/sway.conf\n\
         include a | b\n\
         include a.conf b.conf\n\
         include\n\
         include missing.conf\n\
         include loop.conf\n\
         include loop.conf\n\
         include config\n\
         gaps inner 8\n",
    )
    .file(
        "/home/me/.config/sway/loop.conf",
        "include ../sway/loop.conf\ninclude config\ngaps outer 1\n",
    );
    let config = parse(Path::new(MAIN), &files);
    let unresolved = |pattern: &str, reason| DiagnosticKind::UnresolvedInclude {
        pattern: pattern.to_owned(),
        reason,
    };
    let already = |path: &str| DiagnosticKind::AlreadyIncluded {
        path: PathBuf::from(path),
    };
    assert_eq!(
        kinds(&config),
        [
            (
                1,
                unresolved("$(hostname).conf", ExpandError::CommandSubstitution)
            ),
            (
                2,
                unresolved("`hostname`.conf", ExpandError::CommandSubstitution)
            ),
            (3, unresolved("~root/sway.conf", ExpandError::Unsupported)),
            // `include` takes exactly one argument.
            (4, DiagnosticKind::InvalidInclude),
            (5, DiagnosticKind::InvalidInclude),
            (6, DiagnosticKind::InvalidInclude),
            (
                7,
                DiagnosticKind::IncludeNotFound {
                    path: PathBuf::from("/home/me/.config/sway/missing.conf")
                }
            ),
            // A file is read once: the cycle ends, and so does the second include.
            (1, already("/home/me/.config/sway/loop.conf")),
            (2, already(MAIN)),
            (9, already("/home/me/.config/sway/loop.conf")),
            (10, already(MAIN)),
        ]
    );
    // The rest of the config is still read.
    assert_eq!(
        listing(&config),
        [
            "loop.conf:3: gaps <outer> <1>",
            "config:11: gaps <inner> <8>"
        ]
    );
    assert_eq!(config.includes.len(), 12);
}

#[test]
fn a_missing_or_unreadable_config_is_a_diagnostic() {
    let config = parse(Path::new("/nowhere/config"), &MemoryFiles::new());
    assert_eq!(config.directives, []);
    assert!(matches!(
        &config.diagnostics[..],
        [Diagnostic {
            line: 0,
            kind: DiagnosticKind::Unreadable { .. },
            ..
        }]
    ));
}

#[test]
fn only_regular_files_are_read() {
    let files =
        files("include /dev/zero\ninclude fifo\ninclude conf.d\ninclude parts/*\ngaps inner 1\n")
            .special("/dev/zero")
            .special("/home/me/.config/sway/fifo")
            .file("/home/me/.config/sway/conf.d/a.conf", "gaps outer 1\n")
            .file("/home/me/.config/sway/parts/a.conf", "gaps outer 2\n")
            .special("/home/me/.config/sway/parts/b.sock");
    let config = parse(Path::new(MAIN), &files);
    let about: Vec<(&Path, DiagnosticKind)> = config
        .diagnostics
        .iter()
        .map(|diagnostic| (&*diagnostic.file, diagnostic.kind.clone()))
        .collect();
    assert_eq!(
        about,
        [
            (Path::new("/dev/zero"), DiagnosticKind::NotAFile),
            (
                Path::new("/home/me/.config/sway/fifo"),
                DiagnosticKind::NotAFile
            ),
            (
                Path::new("/home/me/.config/sway/conf.d"),
                DiagnosticKind::NotAFile
            ),
            (
                Path::new("/home/me/.config/sway/parts/b.sock"),
                DiagnosticKind::NotAFile
            ),
        ]
    );
    assert_eq!(
        listing(&config),
        ["a.conf:1: gaps <outer> <2>", "config:5: gaps <inner> <1>"]
    );
    assert!(
        config
            .includes
            .iter()
            .take(3)
            .all(|include| include.loaded.is_empty())
    );

    // The main config itself.
    let config = parse(Path::new(MAIN), &MemoryFiles::new().special(MAIN));
    assert_eq!(kinds(&config), [(0, DiagnosticKind::NotAFile)]);
    assert_eq!(config.files, []);
}

/// Runs `run` on a thread of its own and fails if it takes longer than 10 seconds, so a test of
/// something that might block can't hang the tests.
fn within_seconds<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> T {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(run()));
    receiver
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("blocked for 10 seconds")
}

#[test]
fn only_regular_files_are_read_from_the_real_file_system() {
    use rustix::fs::{CWD, FileType, Mode, mknodat};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let fifo = root.join("fifo");
    mknodat(CWD, &fifo, FileType::Fifo, Mode::RUSR | Mode::WUSR, 0).unwrap();
    let _socket = std::os::unix::net::UnixListener::bind(root.join("socket")).unwrap();
    std::fs::create_dir(root.join("dir")).unwrap();
    std::fs::write(root.join("real.conf"), "gaps inner 1\n").unwrap();
    std::os::unix::fs::symlink(&fifo, root.join("link-to-fifo")).unwrap();
    std::os::unix::fs::symlink(root.join("real.conf"), root.join("link.conf")).unwrap();
    let main = root.join("config");
    std::fs::write(
        &main,
        "include fifo\ninclude socket\ninclude dir\ninclude link-to-fifo\ninclude link.conf\n\
         include /dev/zero\n",
    )
    .unwrap();

    let config = within_seconds(move || parse(&main, &Disk));
    let not_files: Vec<String> = config
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.kind == DiagnosticKind::NotAFile)
        .map(|diagnostic| diagnostic.file.display().to_string())
        .collect();
    let real = root.canonicalize().unwrap();
    // The link is followed, so it is the FIFO that isn't read.
    let mut expected: Vec<String> = ["fifo", "socket", "dir", "fifo"]
        .iter()
        .map(|name| real.join(name).display().to_string())
        .collect();
    if Path::new("/dev/zero").exists() {
        expected.push("/dev/zero".to_owned());
    }
    assert_eq!(not_files, expected);
    assert_eq!(listing(&config), ["real.conf:1: gaps <inner> <1>"]);

    // If a FIFO takes the place of a file after it was looked at, opening it doesn't block and
    // it isn't read.
    let error = within_seconds(move || Disk.read_bounded(&fifo, 10)).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
}

#[test]
fn unbalanced_braces_are_reported() {
    let config = parsed("}\ngaps inner 1\ninput * {\n  tap enabled\nbar {\n position top\n");
    assert_eq!(
        kinds(&config),
        [
            (1, DiagnosticKind::UnmatchedBrace),
            (3, DiagnosticKind::UnclosedBlock)
        ]
    );
    assert_eq!(
        listing(&config),
        [
            "config:2: gaps <inner> <1>",
            "config:4: input * | tap <enabled>",
            "config:6: input * | bar <position> <top>",
        ]
    );
}

#[test]
fn deep_and_huge_configs_end_with_a_diagnostic() {
    // A chain of includes longer than the parser follows.
    let mut files = files("include 0.conf\n");
    for index in 0..40 {
        files = files.file(
            &format!("/home/me/.config/sway/{index}.conf"),
            format!("gaps inner {index}\ninclude {}.conf\n", index + 1),
        );
    }
    let config = parse(Path::new(MAIN), &files);
    assert_eq!(config.directives.len(), 32);
    assert!(kinds(&config).contains(&(2, DiagnosticKind::TooDeep)));

    let huge = "gaps inner 1\n".repeat(100_050);
    let config = parsed(&huge);
    assert_eq!(config.directives.len(), 100_000);
    assert_eq!(kinds(&config), [(100_001, DiagnosticKind::TooBig)]);

    let files = files_with_big_include();
    let config = parse(Path::new(MAIN), &files);
    assert_eq!(kinds(&config), [(0, DiagnosticKind::TooBig)]);
    assert_eq!(listing(&config), ["config:2: gaps <inner> <1>"]);
}

/// Files that can only be read with a bound: `read` fails, and `read_bounded` reads no further
/// than the limit allows, like the real file system.
struct OnlyBounded(MemoryFiles);

impl Files for OnlyBounded {
    fn read(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::Error::other("read without a bound"))
    }

    fn read_bounded(&self, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
        let mut content = self.0.read(path)?;
        content.truncate(limit + 1);
        Ok(content)
    }

    fn list(&self, directory: &Path) -> io::Result<Vec<String>> {
        self.0.list(directory)
    }

    fn exists(&self, path: &Path) -> bool {
        self.0.exists(path)
    }

    fn is_file(&self, path: &Path) -> io::Result<bool> {
        self.0.is_file(path)
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        self.0.canonicalize(path)
    }

    fn env(&self, name: &str) -> Option<String> {
        self.0.env(name)
    }
}

#[test]
fn every_file_is_read_with_a_bound() {
    let config = parse(Path::new(MAIN), &OnlyBounded(files_with_big_include()));
    assert_eq!(kinds(&config), [(0, DiagnosticKind::TooBig)]);
    assert_eq!(listing(&config), ["config:2: gaps <inner> <1>"]);

    let big = vec![b'#'; 9 * 1024 * 1024];
    let config = parse(Path::new(MAIN), &OnlyBounded(files("").file(MAIN, big)));
    assert_eq!(kinds(&config), [(0, DiagnosticKind::TooBig)]);
    assert_eq!(config.files, []);
}

fn files_with_big_include() -> MemoryFiles {
    files("include big.conf\ngaps inner 1\n").file(
        "/home/me/.config/sway/big.conf",
        vec![b'#'; 9 * 1024 * 1024],
    )
}

#[test]
fn long_lines_take_linear_time() {
    // Each of these would take minutes if a step were quadratic.
    let dollars = format!("gaps inner {}\n", "$".repeat(2_000_000));
    assert_eq!(parsed(&dollars).directives[0].args[1].len(), 1_000_000);
    let variables = format!("set $v {}\ngaps {}\n", "x".repeat(1000), "$v".repeat(2000));
    assert_eq!(parsed(&variables).directives[1].args[0].len(), 2_000_000);
    let quotes = format!("gaps {}\n", "\"a\" ".repeat(300_000));
    assert_eq!(parsed(&quotes).directives[0].args.len(), 300_000);
    let blanks = format!("gaps inner 1\n{}", "\n".repeat(2_000_000));
    assert_eq!(parsed(&blanks).directives.len(), 1);
    let continued = format!("gaps {}inner 1\n", "\\\n".repeat(1_000_000));
    assert_eq!(parsed(&continued).directives[0].args, ["inner", "1"]);
    let set: Vec<String> = (0..50_000).map(|n| format!("set $v{n} {n}")).collect();
    let config = parsed(&format!("{}\ngaps inner $v49999\n", set.join("\n")));
    assert_eq!(config.directives[50_000].args, ["inner", "49999"]);
}

#[test]
fn blocks_nested_too_deeply_are_skipped() {
    // 32 levels are read.
    let deepest = format!("{}x 1\n{}", "b {\n".repeat(32), "}\n".repeat(32));
    let config = parsed(&deepest);
    assert_eq!(kinds(&config), []);
    assert_eq!(config.directives[0].name, "b");
    assert_eq!(config.directives[0].args.len(), 33);

    // A block deeper than that is skipped up to its brace, with the blocks in it, and what
    // follows is read with the words of the right block.
    let deeper = format!(
        "{}gaps inner 1\n{}x 1\n{}y 2\n{}gaps outer 2\n",
        "b {\n".repeat(32),
        "c {\n".repeat(8),
        "}\n".repeat(8),
        "}\n".repeat(32),
    );
    let config = parsed(&deeper);
    assert_eq!(kinds(&config), [(34, DiagnosticKind::BlockTooDeep)]);
    let read: Vec<(usize, usize, &str)> = config
        .directives
        .iter()
        .map(|directive| {
            (
                directive.line,
                directive.args.len(),
                directive.name.as_str(),
            )
        })
        .collect();
    assert_eq!(read, [(33, 34, "b"), (51, 33, "b"), (84, 2, "gaps")]);

    // A line in it is skipped too, even one with more words than the blocks around it.
    let long = format!(
        "{}c {{\nx{}\n}}\n{}",
        "b {\n".repeat(32),
        " 1".repeat(40),
        "}\n".repeat(32),
    );
    let config = parsed(&long);
    assert_eq!(kinds(&config), [(33, DiagnosticKind::BlockTooDeep)]);
    assert_eq!(config.directives, []);

    // Each of these lines would take a copy of all the lines before it.
    let config = parsed(&"a {\n".repeat(2_000_000));
    assert_eq!(
        kinds(&config),
        [
            (33, DiagnosticKind::BlockTooDeep),
            (1, DiagnosticKind::UnclosedBlock)
        ]
    );
}

#[test]
fn short_lines_that_stand_for_long_text_stop_at_the_text_limit() {
    let text = |config: &SwayConfig| -> usize {
        config
            .directives
            .iter()
            .flat_map(|directive| directive.block.iter().chain(&directive.args))
            .map(String::len)
            .sum()
    };
    // Each line takes a copy of the variable, or of the block's first line: 100 MiB in all.
    let mib = "x".repeat(1024 * 1024);
    let variable = format!("set $v {mib}\n{}", "gaps $v\n".repeat(100));
    let block = format!("input {mib} {{\n{}}}\n", "tap enabled\n".repeat(100));
    for main in [variable, block] {
        let config = parsed(&main);
        assert!(matches!(
            kinds(&config).as_slice(),
            [(_, DiagnosticKind::TooBig)]
        ));
        assert!(config.directives.len() < 100);
        assert!(text(&config) <= 64 * 1024 * 1024);
    }

    // The paths of includes count too.
    let mut files = files(&"include *.conf\n".repeat(10_000));
    for index in 0..30 {
        files = files.file(&format!("/home/me/.config/sway/{index:0>4000}.conf"), "");
    }
    let config = parse(Path::new(MAIN), &files);
    assert!(matches!(
        kinds(&config).last(),
        Some((_, DiagnosticKind::TooBig))
    ));
}

#[test]
fn millions_of_short_arguments_stop_at_the_text_limit() {
    // $a holds more words with each line, so the text of all lines stays far below 64 MiB.
    let main = format!("set $a a b\n{}", "set $a $a $a\n".repeat(20));
    let config = parsed(&main);
    assert!(matches!(
        kinds(&config).as_slice(),
        [(_, DiagnosticKind::TooBig)]
    ));
    let arguments: usize = config.directives.iter().map(|line| line.args.len()).sum();
    assert!(arguments < 2 * 1024 * 1024, "{arguments} arguments");
}

#[test]
fn variables_that_double_stop_at_the_line_limit() {
    // Each line doubles $a: 40 of them would need a terabyte. The line that gets longer than
    // 8 MiB ends the config.
    let main = format!("set $a xx\n{}gaps inner 1\n", "set $a $a$a\n".repeat(40));
    let config = parsed(&main);
    assert_eq!(kinds(&config), [(23, DiagnosticKind::TooBig)]);
    assert_eq!(config.directives.len(), 22);
    assert_eq!(config.directives[21].args[1].len(), 4 * 1024 * 1024);

    // In an included file, the including file isn't read on either.
    let files =
        files("include a.conf\ngaps inner 1\n").file("/home/me/.config/sway/a.conf", main.clone());
    let config = parse(Path::new(MAIN), &files);
    assert_eq!(config.directives.len(), 22);
    assert_eq!(kinds(&config), [(23, DiagnosticKind::TooBig)]);
}

#[test]
fn text_that_is_not_utf8_is_read_anyway() {
    let files = MemoryFiles::new().file(MAIN, b"font \xff\xfe 10\r\ngaps inner 8\r\n".to_vec());
    let config = parse(Path::new(MAIN), &files);
    assert_eq!(
        listing(&config),
        [
            "config:1: font <\u{fffd}\u{fffd}> <10>",
            "config:2: gaps <inner> <8>"
        ]
    );
}

#[test]
fn the_default_config_is_found_in_sways_order() {
    let found = |files: &MemoryFiles| default_path(files).map(|path| path.display().to_string());
    let everywhere = MemoryFiles::new()
        .var("HOME", "/home/me")
        .file("/etc/sway/config", "")
        .file("/etc/i3/config", "")
        .file("/home/me/.config/i3/config", "")
        .file("/home/me/.i3/config", "");
    assert_eq!(found(&everywhere).as_deref(), Some("/home/me/.i3/config"));
    let with_xdg = everywhere.clone().file("/home/me/.config/sway/config", "");
    assert_eq!(
        found(&with_xdg).as_deref(),
        Some("/home/me/.config/sway/config")
    );
    let with_dot_sway = with_xdg.clone().file("/home/me/.sway/config", "");
    assert_eq!(
        found(&with_dot_sway).as_deref(),
        Some("/home/me/.sway/config")
    );
    // XDG_CONFIG_HOME moves the second and fourth place.
    let moved = with_xdg
        .var("XDG_CONFIG_HOME", "/xdg")
        .file("/xdg/sway/config", "");
    assert_eq!(found(&moved).as_deref(), Some("/xdg/sway/config"));
    let system_only = MemoryFiles::new().file("/etc/sway/config", "");
    assert_eq!(found(&system_only).as_deref(), Some("/etc/sway/config"));
    assert_eq!(found(&MemoryFiles::new()), None);
}

/// The hooks the generated files of the sample settings run.
const SAMPLE_HOOKS: [&str; 7] = [
    "sway-things hook displays",
    "sway-things hook gsettings",
    "sway-things hook clipboard",
    "sway-things hook night-light",
    "sway-things hook style",
    "sway-things hook idle",
    "sway-things hook workspaces --started",
];

/// The `for_window` rules of the generated files: the one for all windows comes first,
/// from 30-appearance.conf, then those of an app.
fn check_rules(generated: &[&Directive]) {
    let rules: Vec<String> = generated
        .iter()
        .filter(|directive| directive.is(&[], "for_window"))
        .map(|directive| directive.args.join(" "))
        .collect();
    assert_eq!(
        rules[..2],
        ["[all] opacity 0.98", r#"[app_id="^foot\z"] opacity 0.85"#]
    );
    assert_eq!(
        rules.last().map(String::as_str),
        Some("[all] inhibit_idle fullscreen")
    );
}

#[test]
fn the_sample_and_generated_configs_parse() {
    let integration = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ci/integration");
    for (main, expected_files) in [("sway.conf", 20), ("swayfx.conf", 23)] {
        let config = parse(&integration.join(main), &Disk);
        // parser.conf includes one file twice and one that doesn't exist, on purpose. The last
        // two includes of sway.conf (lines 43 and 46) only match while the integration tests run.
        assert_eq!(
            kinds(&config)
                .iter()
                .map(|(line, _)| *line)
                .collect::<Vec<_>>(),
            [43, 45, 43, 46],
            "{main}"
        );
        assert_eq!(config.files.len(), expected_files, "{main}");
        assert!(config.directives.len() > 100, "{main}");
    }

    // What the generators write comes back as the settings it was made from.
    let config = parse(&integration.join("sway.conf"), &Disk);
    let generated: Vec<&Directive> = config
        .directives
        .iter()
        .filter(|directive| {
            directive
                .file
                .to_string_lossy()
                .contains("/generated/sway/")
        })
        .collect();
    let find = |block: &[&str], name: &str| {
        generated
            .iter()
            .find(|directive| directive.is(block, name))
            .map(|directive| directive.args.join(" "))
    };
    assert_eq!(generated.len(), 170);
    let workspace = find(&[], "workspace");
    assert_eq!(workspace.as_deref(), Some("3: mail gaps inner 0"));
    // The quotes for `wordexp` stay; sway removes them when it expands the path.
    let bg = find(&["output", "HEADLESS-1"], "bg");
    assert_eq!(bg.as_deref(), Some("'/etc/passwd' fit #285577"));
    assert_eq!(
        find(&["seat", "*"], "xcursor_theme").as_deref(),
        Some("Adwaita 32")
    );
    let hooks: Vec<String> = generated
        .iter()
        .filter(|directive| directive.is(&[], "exec_always"))
        .map(|directive| directive.args.join(" "))
        .collect();
    assert_eq!(hooks, SAMPLE_HOOKS);
    assert_eq!(
        find(&["input", "type:pointer"], "scroll_button").as_deref(),
        Some("button8")
    );
    assert_eq!(
        find(&["input", "type:touchpad"], "tap").as_deref(),
        Some("enabled")
    );
    assert_eq!(
        find(
            &["input", "1267:12377:ELAN1300:00_04F3:3059_Touchpad"],
            "tap"
        )
        .as_deref(),
        Some("disabled")
    );
    assert_eq!(
        find(&["input", "type:keyboard"], "xkb_layout").as_deref(),
        Some("us,de")
    );
    assert_eq!(
        find(&["input", "type:keyboard"], "xkb_variant").as_deref(),
        Some(",nodeadkeys")
    );
    // An empty value comes back as one empty argument.
    let empty_options = generated
        .iter()
        .find(|directive| {
            directive.is(
                &["input", "1:1:AT_Translated_Set_2_keyboard"],
                "xkb_options",
            )
        })
        .map(|directive| directive.args.clone());
    assert_eq!(empty_options, Some(vec![String::new()]));
    assert_eq!(find(&[], "gaps").as_deref(), Some("inner 6"));
    assert_eq!(find(&[], "font").as_deref(), Some("Noto Sans 11"));
    assert_eq!(
        find(&[], "client.focused").as_deref(),
        Some("#4c7899 #285577 #eeeeee #2e9ef4 #3b6e4f")
    );
    check_rules(&generated);
    assert_eq!(
        find(&[], "floating_maximum_size").as_deref(),
        Some("1600 x 900")
    );
    // An output by its identifier, which has a comma that the quotes keep in one argument.
    assert_eq!(
        find(&["output", "Fake Make Co.,Ltd Model 0x1"], "mode").as_deref(),
        Some("2560x1440@59.951Hz")
    );
    assert_eq!(find(&["output", "DP-99"], "disable").as_deref(), Some(""));
}

#[test]
fn every_escape_reads_like_sway() {
    assert_eq!(
        line::unescape_string(br#"\a\b\f\n\r\t\v\\\'\"\?"#).as_deref(),
        Some(&b"\x07\x08\x0c\n\r\t\x0b\\'\"?"[..])
    );
}

#[test]
fn a_hex_escape_reads_its_digits_like_sway() {
    // sway takes one or two decimal digits and reads the first one as times 0x10, not as hex.
    for (input, expected) in [
        (&b"a\\x41b"[..], &b"aAb"[..]),
        (b"\\x7", b"\x07"),
        (b"\\x4z", b"\x04z"),
        (b"\\x19", b"\x19"),
        (b"\\x123", b"\x123"),
    ] {
        assert_eq!(
            line::unescape_string(input).as_deref(),
            Some(expected),
            "{}",
            String::from_utf8_lossy(input)
        );
    }
}

proptest! {
    /// The arguments of a line are what the independent port of sway's parser gives, which the
    /// command builders are tested against.
    #[test]
    fn lines_split_like_the_port_of_sway(text in "[ -~]{0,40}") {
        if let Ok(expected) = model::config_command(text.as_bytes()) {
            let stripped = line::strip_whitespace(text.as_bytes());
            prop_assert_eq!(line::arguments(stripped, &Variables::default(), usize::MAX), Some(expected));
        }
    }

    #[test]
    fn hostile_lines_split_like_the_port_of_sway(text in "[a-c \"'\\\\\\[\\]$#{}x0-2]{0,24}") {
        if let Ok(expected) = model::config_command(text.as_bytes()) {
            let stripped = line::strip_whitespace(text.as_bytes());
            prop_assert_eq!(line::arguments(stripped, &Variables::default(), usize::MAX), Some(expected));
        }
    }

    #[test]
    fn variables_never_break_a_line(
        text in "[a-c $\\\\\"']{0,24}",
        name in "\\$[a-c]{0,3}",
        value in "[a-c $\\\\\"']{0,6}",
    ) {
        let mut variables = Variables::default();
        variables.set(name.into_bytes(), value.into_bytes());
        let _ = line::arguments(text.as_bytes(), &variables, usize::MAX);
    }

    /// Any bytes at all: the parser ends, without a panic.
    #[test]
    fn any_bytes_parse(main in proptest::collection::vec(any::<u8>(), 0..400)) {
        let files = MemoryFiles::new().var("HOME", "/home/me").file(MAIN, main);
        let _ = parse(Path::new(MAIN), &files);
    }

    #[test]
    fn config_like_text_parses(
        main in "([a-z$ {}\\\\\"'#*~/.\\[\\]]{0,20}\n){0,12}",
        included in "([a-z$ {}\\\\\"'#*~/.]{0,20}\n){0,6}",
    ) {
        let files = MemoryFiles::new()
            .var("HOME", "/home/me")
            .file(MAIN, format!("include a.conf\ninclude *.conf\n{main}"))
            .file("/home/me/.config/sway/a.conf", included.clone())
            .file("/home/me/.config/sway/b.conf", format!("include config\n{included}"));
        let config = parse(Path::new(MAIN), &files);
        // Every directive is on a line of a file that was read.
        for directive in &config.directives {
            prop_assert!(config.files.contains(&directive.file));
            prop_assert!(directive.line >= 1);
        }
    }
}

#[test]
fn the_generated_autostart_lines_parse_back() {
    let integration = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ci/integration");
    let config = parse(&integration.join("sway.conf"), &Disk);
    let generated: Vec<&Directive> = config
        .directives
        .iter()
        .filter(|directive| {
            directive
                .file
                .to_string_lossy()
                .ends_with("/generated/sway/70-autostart.conf")
        })
        .collect();
    // The autostart entries come back as `exec` with their command line as one argument (the
    // parser replaces `$$` as `config_command` does; sway runs the line it deferred, which still
    // has `$$`, through `execute_command`, which replaces it once).
    let execs: Vec<String> = generated
        .iter()
        .filter(|directive| directive.is(&[], "exec"))
        .map(|directive| directive.args.join(" "))
        .collect();
    assert_eq!(
        execs,
        [
            "systemctl --user import-environment WAYLAND_DISPLAY DISPLAY SWAYSOCK I3SOCK \
             XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XCURSOR_THEME XCURSOR_SIZE",
            "dbus-update-activation-environment --systemd WAYLAND_DISPLAY DISPLAY SWAYSOCK \
             I3SOCK XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XCURSOR_THEME XCURSOR_SIZE",
            "\"sway-things hook autostart\"",
            "\"nm-applet --indicator\"",
            r#""swaybg -c '#333333' & echo "'"$HOME; a, b"'"#,
            r#"'notify-send "a # b" '"'#c' # d""#,
            "\"sway-things hook launch org.gnome.Nautilus.desktop\"",
        ]
    );
}

#[test]
fn the_generated_bindings_parse_back() {
    let integration = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ci/integration");
    let config = parse(&integration.join("sway.conf"), &Disk);
    let bindings: Vec<Directive> = config
        .directives
        .iter()
        .filter(|directive| {
            directive
                .file
                .to_string_lossy()
                .ends_with("/generated/sway/50-bindings.conf")
        })
        .cloned()
        .collect();
    // The bindings come back as stored, and every unbind finds its placeholder.
    let table = crate::bindings::Table::read(crate::bindings::user_lines(&bindings, None), None);
    assert_eq!(table.failed, []);
    let commands: Vec<(&str, Option<&str>)> = table
        .in_effect()
        .map(|(_, entry)| {
            (
                entry.bound.line.keys.as_str(),
                entry.bound.line.command.as_deref(),
            )
        })
        .filter(|(keys, _)| !keys.starts_with("XF86"))
        .collect();
    // The workspace keys of the Workspaces page, 20 for 11 to 20 and 8 for the displays.
    let (workspace_keys, commands): (Vec<_>, Vec<_>) = commands
        .into_iter()
        .partition(|(keys, _)| keys.starts_with("Mod1+Ctrl+"));
    assert_eq!(workspace_keys.len(), 28);
    assert_eq!(
        commands,
        [
            ("Print", Some("exec \"sway-things screenshot region\"")),
            ("Mod1+Print", Some("exec \"sway-things screenshot window\"")),
            (
                "Shift+Print",
                Some("exec \"sway-things screenshot display\"")
            ),
            ("Mod1+Shift+v", Some("exec \"sway-things clipboard pick\"")),
            ("Ctrl+Alt+Shift+r", Some("exec \"sway-things record\"")),
            ("Mod1+2", Some("workspace number \"2:code\"")),
            (
                "Mod1+Shift+2",
                Some("move container to workspace number \"2:code\"")
            ),
            ("Mod1+9", Some("workspace number \"9:\u{1f3b5} music\"")),
            (
                "Mod1+Shift+9",
                Some("move container to workspace number \"9:\u{1f3b5} music\"")
            ),
            (
                "Mod1+Shift+Return",
                Some(r#"exec "alacritty -e 'tmux new -A -s "'"main"'"'""#)
            ),
            ("Mod1+d", Some("exec \"wofi --show drun\"")),
            ("Mod1+Return", Some("exec \"foot\"")),
            ("Mod1+Shift+p", Some("exec 'notify-send \"a b\" $HOME'")),
            ("Mod4+38", Some("focus left")),
        ]
    );
}

#[test]
fn a_file_in_memory_that_is_missing_is_an_error() {
    let files = MemoryFiles::new().file("/etc/sway/config", "");
    assert!(files.is_file(Path::new("/etc/sway/config")).unwrap());
    assert!(!files.is_file(Path::new("/etc/sway")).unwrap());
    assert_eq!(
        files
            .is_file(Path::new("/etc/sway/missing"))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::NotFound
    );
}

#[test]
fn a_block_reads_like_its_lines() {
    let without_places = |config: &SwayConfig| -> Vec<_> {
        let directives = config.directives.iter();
        directives
            .map(|directive| {
                let Directive {
                    block, name, args, ..
                } = directive.clone();
                (block, name.to_lowercase(), args)
            })
            .collect()
    };
    let lines = parsed(
        r#"set $mod Mod4
set $term foot
bindsym --to-code $mod+Return exec $term
bindsym --to-code $mod+x kill
gaps inner 4
gaps outer 2
client.focused #111111 #222222 #333333
mode "resize" {
    bindsym --locked Left resize shrink width
    bindsym --locked Escape mode default
}
bar {
    position top
    bindsym button4 nop
    bindsym button5 nop
    colors {
        background #000000
    }
}
input type:touchpad {
    tap enabled
}
"#,
    );
    let blocks = parsed(
        r#"set {
    $mod Mod4
    $term foot
}
BINDSYM --to-code {
    $mod+Return exec $term
    $mod+x kill
}
gaps {
    inner 4
    outer 2
}
client.focused {
    #111111 #222222 #333333
}
mode "resize" {
    bindsym --locked {
        Left resize shrink width
        Escape mode default
    }
}
bar {
    position top
    bindsym {
        button4 nop
        button5 nop
    }
    colors
    {
        background #000000
    }
}
input {
    type:touchpad tap enabled
}
"#,
    );
    assert_eq!(blocks.diagnostics, []);
    // A line that starts with `#` is a comment in a block too.
    let mut lines = without_places(&lines);
    lines.retain(|(_, name, _)| name != "client.focused");
    assert_eq!(without_places(&blocks), lines);
}

#[test]
fn an_include_block_reads_its_files() {
    let files = files("include {\n  a.conf\n  b.conf\n}\n")
        .file("/home/me/.config/sway/a.conf", "gaps inner 1\n")
        .file("/home/me/.config/sway/b.conf", "gaps inner 2\n");
    let config = parse(Path::new(MAIN), &files);
    assert_eq!(
        listing(&config),
        ["a.conf:1: gaps <inner> <1>", "b.conf:1: gaps <inner> <2>"]
    );
    assert_eq!(config.includes.len(), 2);
}

#[test]
fn a_linked_config_includes_from_beside_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (sway, dotfiles) = (root.join("sway"), root.join("dotfiles"));
    for (path, text) in [
        (
            dotfiles.join("config"),
            "include colors.conf\ninclude linked.conf\n",
        ),
        (dotfiles.join("deep.conf"), "include beside.conf\n"),
        (dotfiles.join("beside.conf"), "gaps inner 2\n"),
        (dotfiles.join("colors.conf"), "gaps inner 9\n"),
        (sway.join("colors.conf"), "gaps inner 1\n"),
        (sway.join("beside.conf"), "gaps inner 9\n"),
    ] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::os::unix::fs::symlink(dotfiles.join("config"), sway.join("config")).unwrap();
    // Only for the main config: an included file is where it really is.
    std::os::unix::fs::symlink(dotfiles.join("deep.conf"), sway.join("linked.conf")).unwrap();
    let config = parse(&sway.join("config"), &Disk);
    assert_eq!(
        listing(&config),
        [
            "colors.conf:1: gaps <inner> <1>",
            "beside.conf:1: gaps <inner> <2>"
        ]
    );
    assert_eq!(config.diagnostics, []);
    assert_eq!(*config.files[0], *dotfiles.join("config"));
}
