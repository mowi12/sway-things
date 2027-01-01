// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Our own sign-in for OpenConnect VPNs: instead of the plugin's auth dialog the agent runs
//! `openconnect --authenticate` as nmcli does, shows each of its prompts in the page's sign-in
//! dialog, and answers NetworkManager with the `cookie`, `gateway`, `gwcert` and `resolve` it
//! prints.
//!
//! openconnect is started with an argument array, never a shell, the profile's settings as
//! `--option=value` arguments and the server after `--`, so no value becomes an option. It asks
//! one field at a time on stderr: the prompt (`Username:`, or `GROUP: [a|b]:` for a choice)
//! without a line break, then it reads a line from stdin. Its progress lines go to stderr too
//! and are told apart by their (untranslated) beginnings; what is left is the server's message,
//! shown with the next prompt. Whether a field is secret isn't in the output: a field is secret
//! unless its label names a user, account or group. A web sign-in opens the user's browser
//! (`--external-browser=xdg-open`). A server certificate that fails verification is refused,
//! never accepted by a prompt.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use async_io::Timer;
use async_process::{Child, ChildStderr, Command};
use futures_lite::io::{AsyncReadExt, AsyncWriteExt};

use super::Hidden;
use super::vpn::VpnField;

/// The VPN service of NetworkManager-openconnect.
pub(super) const SERVICE: &str = "org.freedesktop.NetworkManager.openconnect";
/// The secrets a sign-in gives NetworkManager.
pub(super) const SECRETS: [&str; 4] = ["cookie", "gateway", "gwcert", "resolve"];
/// Where nmcli looks for openconnect, in its order.
const PROGRAM_DIRS: [&str; 6] = [
    "/usr/sbin",
    "/sbin",
    "/usr/local/sbin",
    "/usr/bin",
    "/bin",
    "/usr/local/bin",
];
/// The profile's settings that become arguments, as nmcli passes them.
const ARGUMENTS: [(&str, &str); 9] = [
    ("usercert", "--certificate"),
    ("cacert", "--cafile"),
    ("userkey", "--sslkey"),
    ("protocol", "--protocol"),
    ("proxy", "--proxy"),
    ("useragent", "--useragent"),
    ("reported_os", "--os"),
    ("mca_cert", "--mca-certificate"),
    ("mca_key", "--mca-key"),
];
/// Those that are secret, as the options of a file that only the user can read: every program of
/// the user, and with some systems every user, can read the arguments of another.
const SECRET_OPTIONS: [(&str, &str); 2] = [
    ("key_pass", "key-password"),
    ("mca_key_pass", "mca-key-password"),
];
/// How long a prompt without a colon must stay unanswered before it counts as one.
const PROMPT_WAIT: Duration = Duration::from_millis(500);
/// The most openconnect may write on stdout (its result).
const MAX_OUTPUT: u64 = 64 * 1024;
/// The beginnings of openconnect's own progress lines (in the C locale), which aren't the
/// server's message.
const PROGRESS: &[&str] = &[
    "POST ",
    "GET ",
    "Attempting to connect",
    "Connected to ",
    "SSL negotiation",
    "Got HTTP response",
    "HTTP body",
    "XML POST enabled",
    "TLS/DTLS",
    "Unexpected empty response",
    "Spawning external browser",
    "Accepted incoming external-browser",
    "Got CONNECT response",
    "Server certificate",
    "Certificate from VPN server",
    "To trust this server",
    "--servercert",
    "Enter 'yes' to accept",
    "Failed to complete authentication",
];
/// Words that make a field's label say it isn't secret.
const NOT_SECRET: &[&str] = &[
    "user", "name", "login", "mail", "account", "group", "realm", "domain", "benutzer", "konto",
];

/// Where openconnect is installed, if it is.
pub(super) fn find_program() -> Option<PathBuf> {
    PROGRAM_DIRS
        .iter()
        .map(|dir| Path::new(dir).join("openconnect"))
        .find(|path| super::vpn::is_executable(path))
}

/// The passwords and the token's secret in `data` as the lines of a file for openconnect's
/// `--config`; empty without any.
fn secret_options(data: &[(String, String)]) -> String {
    let get = |key: &str| data.iter().find(|(k, _)| k == key).map(|(_, value)| value);
    let mut options: Vec<(&str, &String)> = SECRET_OPTIONS
        .into_iter()
        .filter_map(|(key, option)| Some((option, get(key)?)))
        .collect();
    let takes_secret = ["manual", "totp", "hotp", "yubioath"];
    if get("stoken_source").is_some_and(|source| takes_secret.contains(&source.as_str())) {
        options.extend(get("stoken_string").map(|secret| ("token-secret", secret)));
    }
    let mut lines = String::new();
    for (option, value) in options {
        // A second line would be an option of its own.
        if !value.is_empty() && !value.contains(['\n', '\r']) {
            lines.extend([option, "=", value, "\n"]);
        }
    }
    lines
}

/// A file with openconnect's secret options, in a directory of its own that only the user can
/// open. Removed when dropped.
#[derive(Debug)]
struct SecretFile {
    dir: PathBuf,
}

impl SecretFile {
    /// The file with `options`, in the user's runtime directory, which is never on a disk.
    ///
    /// # Blocking
    ///
    /// Writes the file.
    fn new(options: &str) -> std::io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|dir| dir.is_absolute())
            .ok_or_else(|| std::io::Error::other("XDG_RUNTIME_DIR isn't set"))?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |time| time.as_nanos());
        let dir = runtime.join(format!("sway-things-vpn-{}-{stamp}", std::process::id()));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let file = Self { dir };
        crate::atomic::write(&file.path(), options)?;
        Ok(file)
    }

    fn path(&self) -> PathBuf {
        self.dir.join("options")
    }
}

impl Drop for SecretFile {
    fn drop(&mut self) {
        #[allow(
            clippy::let_underscore_must_use,
            reason = "the runtime directory goes with the session, and only the user can open it"
        )]
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// openconnect's arguments for the VPN with `data` (the `vpn` setting's data), without the
/// secrets; `None` without a server.
pub(super) fn arguments(data: &[(String, String)]) -> Option<Vec<String>> {
    let get = |key: &str| {
        data.iter()
            .find(|(k, _)| k == key)
            .map(|(_, value)| value.as_str())
            .filter(|value| !value.is_empty())
    };
    let gateway = get("gateway")?;
    let mut args = vec![
        "--authenticate".to_owned(),
        "--external-browser=xdg-open".to_owned(),
    ];
    for (key, flag) in ARGUMENTS {
        if let Some(value) = get(key) {
            args.push(format!("{flag}={value}"));
        }
    }
    if get("pem_passphrase_fsid") == Some("yes") {
        args.push("--key-password-from-fsid".to_owned());
    }
    if get("enable_csd_trojan") == Some("yes")
        && let Some(wrapper) = get("csd_wrapper")
    {
        args.push(format!("--csd-wrapper={wrapper}"));
    }
    if let Some(mode) = get("stoken_source") {
        let mode = match mode {
            "manual" if get("stoken_string").is_some() => Some("rsa"),
            "stokenrc" => Some("rsa"),
            "totp" | "hotp" | "yubioath" => Some(mode),
            _ => None,
        };
        if let Some(mode) = mode {
            args.push(format!("--token-mode={mode}"));
        }
    }
    args.push("--".to_owned());
    args.push(gateway.to_owned());
    Some(args)
}

/// What openconnect writes on stderr, in pieces.
#[derive(Debug, PartialEq, Eq)]
enum Output {
    /// A whole line.
    Line(String),
    /// A prompt: openconnect waits for an answer.
    Prompt(String),
}

/// Splits what openconnect writes on stderr into lines and prompts.
#[derive(Debug, Default)]
struct Reader {
    /// The start of a line that hasn't ended yet.
    partial: String,
}

impl Reader {
    /// The lines and prompts in `text`, the next piece of stderr. A line that hasn't ended and
    /// ends in a colon is a prompt.
    fn feed(&mut self, text: &str) -> Vec<Output> {
        self.partial.push_str(text);
        let mut out = Vec::new();
        while let Some(end) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=end).collect();
            out.push(Output::Line(line.trim_end_matches(['\n', '\r']).to_owned()));
        }
        if self.partial.trim_end().ends_with(':') {
            out.push(Output::Prompt(std::mem::take(&mut self.partial)));
        }
        out
    }

    /// The line that hasn't ended, as a prompt: nothing more came for a while.
    fn idle(&mut self) -> Option<Output> {
        (!self.partial.trim().is_empty()).then(|| Output::Prompt(std::mem::take(&mut self.partial)))
    }
}

/// Whether `line` is one of openconnect's progress lines.
fn is_progress(line: &str) -> bool {
    PROGRESS
        .iter()
        .any(|start| line.trim_start().starts_with(start))
}

/// The field a `prompt` asks for: a choice for `LABEL [a|b]:`, else a text, secret unless its
/// label names a user, account or group.
fn field(prompt: &str) -> VpnField {
    let prompt = prompt.trim();
    let prompt = prompt.strip_suffix(':').unwrap_or(prompt).trim_end();
    if let Some((label, choices)) = prompt
        .strip_suffix(']')
        .and_then(|rest| rest.rsplit_once(" ["))
    {
        let label = super::clean(label.trim_end_matches(':'));
        return VpnField {
            key: label.clone(),
            label,
            value: String::new(),
            secret: false,
            choices: choices.split('|').map(super::clean).collect(),
        };
    }
    let label = super::clean(prompt);
    let lower = label.to_lowercase();
    VpnField {
        key: label.clone(),
        secret: !NOT_SECRET.iter().any(|word| lower.contains(word)),
        label,
        value: String::new(),
        choices: Vec::new(),
    }
}

/// A step of a sign-in, for the page's dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInStep {
    /// openconnect asks for `field`, with the server's `message` (may be empty). Both are plain
    /// text, from the server.
    Ask {
        /// What the server says.
        message: String,
        /// The field, filled in with its remembered answer.
        field: VpnField,
        /// Whether its answer is remembered.
        remembered: bool,
        /// Whether its answer may be remembered: not a later secret such as a one-time code.
        may_keep: bool,
    },
    /// The sign-in continues in the user's browser.
    Browser,
}

/// What a sign-in gives NetworkManager.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct SignedIn {
    /// The secrets, by key: `cookie`, `gateway`, `gwcert` and maybe `resolve`.
    pub(super) secrets: Hidden<Vec<(String, String)>>,
}

/// Why a sign-in failed.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum SignInFailure {
    /// openconnect couldn't be started.
    Start,
    /// The user canceled.
    Canceled,
    /// The server's certificate failed verification.
    Certificate,
    /// openconnect gave up; its last message (untrusted text), if any.
    Failed(String),
}

/// Starts `openconnect` with `args` and the secret `options`, whose file is to be kept while it
/// runs.
async fn start(
    program: &Path,
    args: &[String],
    options: String,
) -> Result<(Child, Option<SecretFile>), SignInFailure> {
    let secrets = if options.is_empty() {
        None
    } else {
        let file = blocking::unblock(move || SecretFile::new(&options)).await;
        Some(file.map_err(|_| SignInFailure::Start)?)
    };
    let config = secrets.as_ref().map(|file| {
        let mut option = std::ffi::OsString::from("--config=");
        option.push(file.path());
        option
    });
    Command::new(program)
        .args(config)
        .args(args)
        // Its own messages untranslated, so its progress lines are recognized; text in UTF-8.
        .env("LC_ALL", "C.UTF-8")
        .env_remove("LANGUAGE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map(|child| (child, secrets))
        .map_err(|_| SignInFailure::Start)
}

/// Runs `openconnect` with `args` and the secrets in `data`, sending each step to `steps` and reading the answers from
/// `answers`. A prompt with a `known` answer (remembered, by prompt) is filled in with it the
/// first time; asked again, its answer was refused and it starts empty. Every answer goes to
/// `answered` with its field. Dropping the future, or closing `answers`, ends openconnect.
pub(super) async fn sign_in(
    program: &Path,
    (args, data): (&[String], &[(String, String)]),
    steps: &Sender<SignInStep>,
    answers: &Receiver<String>,
    known: &[(String, String)],
    answered: &Mutex<Vec<(VpnField, String)>>,
) -> Result<SignedIn, SignInFailure> {
    let mut memory = Memory::new(known);
    let (child, _secrets) = start(program, args, secret_options(data)).await?;
    let mut child = Running(Some(child));
    let (mut stdin, stdout, stderr) = child.pipes().ok_or(SignInFailure::Start)?;
    let talk = async {
        let mut stderr = stderr;
        let mut reader = Reader::default();
        let mut pieces = crate::child::Pieces::default();
        let mut message: Vec<String> = Vec::new();
        let mut last = String::new();
        let mut buffer = [0_u8; 4096];
        loop {
            let read = async { Some(stderr.read(&mut buffer).await) };
            let waited = async {
                if reader.partial.is_empty() {
                    futures_lite::future::pending::<()>().await;
                }
                Timer::after(PROMPT_WAIT).await;
                None
            };
            let pieces = match futures_lite::future::or(read, waited).await {
                Some(Ok(0) | Err(_)) => return Talk::Ended(last),
                Some(Ok(n)) => reader.feed(&pieces.text(&buffer[..n])),
                None => reader.idle().into_iter().collect(),
            };
            for piece in pieces {
                match piece {
                    Output::Line(line) => {
                        if line.starts_with("Spawning external browser") {
                            crate::channel::tell(steps, SignInStep::Browser).await;
                        }
                        if line.trim().is_empty() || is_progress(&line) {
                            continue;
                        }
                        last = super::clean(&line);
                        message.push(last.clone());
                    }
                    Output::Prompt(prompt) => {
                        if prompt.contains("Enter 'yes' to accept") {
                            return Talk::Certificate;
                        }
                        let field = field(&prompt);
                        let Some(answer) =
                            answer(&field, &message, &mut memory, steps, answers).await
                        else {
                            return Talk::Canceled;
                        };
                        message.clear();
                        // One line: a line break would answer the next prompt too.
                        let answer = answer.replace(['\n', '\r'], "");
                        answered
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push((field, answer.clone()));
                        if stdin
                            .write_all(format!("{answer}\n").as_bytes())
                            .await
                            .is_err()
                            || stdin.flush().await.is_err()
                        {
                            return Talk::Ended(last);
                        }
                    }
                }
            }
        }
    };
    let talked = talk.await;
    let failure = match talked {
        Talk::Ended(last) => SignInFailure::Failed(last),
        Talk::Canceled => SignInFailure::Canceled,
        Talk::Certificate => SignInFailure::Certificate,
    };
    let SignInFailure::Failed(last) = failure else {
        // Ended before its stdin closes, so it never takes the end of input for an answer.
        drop(child);
        return Err(failure);
    };
    // The result is a few lines, which wait in the pipe until openconnect's stderr ended.
    let mut output = String::new();
    #[allow(
        clippy::let_underscore_must_use,
        reason = "what was read counts: a read that fails leaves no secrets, which fails below"
    )]
    let _ = stdout.take(MAX_OUTPUT).read_to_string(&mut output).await;
    let status = child.status().await?;
    if !status.success() {
        return Err(SignInFailure::Failed(last));
    }
    let signed_in = result(&output);
    if signed_in.secrets.is_empty() {
        return Err(SignInFailure::Failed(last));
    }
    Ok(signed_in)
}

/// The answer to `field`, asked with the server's `message`: the `known` one the first time it
/// is asked, else the user's. `None` once the sign-in is canceled.
async fn answer(
    field: &VpnField,
    message: &[String],
    memory: &mut Memory,
    steps: &Sender<SignInStep>,
    answers: &Receiver<String>,
) -> Option<String> {
    let mut field = field.clone();
    let remembered = memory
        .known
        .iter()
        .position(|(label, _)| *label == field.label);
    if let Some(at) = remembered {
        field.value = memory.known.remove(at).1;
    }
    let may_keep = memory.may_keep.allows(&field);
    let step = SignInStep::Ask {
        message: message.join("\n"),
        field,
        remembered: remembered.is_some(),
        may_keep,
    };
    steps.send(step).await.ok()?;
    answers.recv().await.ok()
}

/// What a sign-in remembers: the remembered answers not filled in yet, by prompt, and which
/// fields may be remembered.
struct Memory {
    known: Vec<(String, String)>,
    may_keep: super::remember::MayKeep,
}

impl Memory {
    fn new(known: &[(String, String)]) -> Self {
        Self {
            known: known.to_vec(),
            may_keep: super::remember::MayKeep::default(),
        }
    }
}

/// How the conversation with openconnect ended.
enum Talk {
    /// Its stderr ended; its last message.
    Ended(String),
    /// The user canceled.
    Canceled,
    /// It asked to accept a certificate that failed verification.
    Certificate,
}

/// The secrets in what `openconnect --authenticate` prints, read as nmcli reads them; none if
/// any of the cookie, the certificate's fingerprint and the server is missing.
fn result(output: &str) -> SignedIn {
    let value = |tag: &str| {
        output.lines().find_map(|line| {
            let value = line.strip_prefix(tag)?;
            let value = value
                .strip_prefix('\'')
                .and_then(|v| v.strip_suffix('\''))
                .or_else(|| value.strip_prefix('"').and_then(|v| v.strip_suffix('"')))
                .unwrap_or(value);
            Some(value.to_owned())
        })
    };
    let (Some(cookie), Some(gwcert)) = (value("COOKIE="), value("FINGERPRINT=")) else {
        return SignedIn::default();
    };
    let Some(gateway) = value("CONNECT_URL=").or_else(|| value("HOST=")) else {
        return SignedIn::default();
    };
    let mut secrets = vec![
        ("cookie".to_owned(), cookie),
        ("gateway".to_owned(), gateway),
        ("gwcert".to_owned(), gwcert),
    ];
    if let Some(resolve) = value("RESOLVE=") {
        secrets.push(("resolve".to_owned(), resolve));
    }
    SignedIn {
        secrets: secrets.into(),
    }
}

/// A running openconnect, ended when it is dropped before it ended by itself.
struct Running(Option<Child>);

impl Running {
    fn pipes(
        &mut self,
    ) -> Option<(
        async_process::ChildStdin,
        async_process::ChildStdout,
        ChildStderr,
    )> {
        let child = self.0.as_mut()?;
        Some((
            child.stdin.take()?,
            child.stdout.take()?,
            child.stderr.take()?,
        ))
    }

    async fn status(&mut self) -> Result<std::process::ExitStatus, SignInFailure> {
        let child = self.0.as_mut().ok_or(SignInFailure::Canceled)?;
        let status = child
            .status()
            .await
            .map_err(|_| SignInFailure::Failed(String::new()))?;
        self.0 = None;
        Ok(status)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            crate::child::kill(child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn the_arguments_come_from_the_profile_with_the_server_last() {
        let args = arguments(&data(&[
            ("gateway", "-vpn.example.org"),
            ("protocol", "anyconnect"),
            ("useragent", "AnyConnect"),
            ("stoken_source", "totp"),
            ("stoken_string", "base32:ABC"),
            ("enable_csd_trojan", "no"),
            ("csd_wrapper", "/usr/libexec/csd"),
        ]))
        .unwrap();
        assert_eq!(
            args,
            [
                "--authenticate",
                "--external-browser=xdg-open",
                "--protocol=anyconnect",
                "--useragent=AnyConnect",
                "--token-mode=totp",
                "--",
                "-vpn.example.org",
            ]
        );
        assert_eq!(arguments(&data(&[("protocol", "gp")])), None);
        let secrets = secret_options(&data(&[
            ("key_pass", "a = b"),
            ("mca_key_pass", "two\nscript=evil"),
            ("stoken_source", "totp"),
            ("stoken_string", "base32:ABC"),
        ]));
        assert_eq!(secrets, "key-password=a = b\ntoken-secret=base32:ABC\n");
        assert_eq!(
            secret_options(&data(&[
                ("stoken_source", "stokenrc"),
                ("stoken_string", "x")
            ])),
            ""
        );
        let stokenrc = arguments(&data(&[
            ("gateway", "vpn"),
            ("stoken_source", "stokenrc"),
            ("stoken_string", "x"),
        ]))
        .unwrap();
        assert_eq!(stokenrc[2..4], ["--token-mode=rsa", "--"]);
    }

    #[test]
    fn stderr_is_split_into_lines_and_prompts() {
        let mut reader = Reader::default();
        assert_eq!(
            reader.feed("POST https://vpn/\nXML POST "),
            [Output::Line("POST https://vpn/".to_owned())]
        );
        assert_eq!(
            reader.feed("enabled\nUsername:"),
            [
                Output::Line("XML POST enabled".to_owned()),
                Output::Prompt("Username:".to_owned())
            ]
        );
        // A choice comes in pieces; a prompt without a colon only after a while.
        assert_eq!(reader.feed("GROUP: [Students"), []);
        assert_eq!(
            reader.feed("|Staff]:"),
            [Output::Prompt("GROUP: [Students|Staff]:".to_owned())]
        );
        assert_eq!(reader.feed("Passcode"), []);
        assert_eq!(reader.idle(), Some(Output::Prompt("Passcode".to_owned())));
        assert_eq!(reader.idle(), None);
    }

    #[test]
    fn a_field_is_secret_unless_it_names_a_user_and_choices_are_split() {
        let secret = |prompt: &str| field(prompt).secret;
        assert!(!secret("Username:"));
        assert!(!secret("E-Mail:"));
        assert!(!secret("Benutzername:"));
        assert!(secret("Password:"));
        assert!(secret("Response:"));
        assert!(secret("Passcode"));
        assert_eq!(field("Response:").label, "Response");
        let group = field("GROUP: [Students|Staff]:");
        assert_eq!(
            (group.label.as_str(), group.choices, group.secret),
            (
                "GROUP",
                vec!["Students".to_owned(), "Staff".to_owned()],
                false
            )
        );
    }

    #[test]
    fn progress_lines_are_not_the_message() {
        assert!(is_progress("POST https://vpn.uni-ulm.de/"));
        assert!(is_progress("Connected to [2001:db8::1]:443"));
        assert!(is_progress("SSL negotiation with vpn.example.org"));
        assert!(!is_progress("MFA: Enter your TOTP as the second factor"));
        assert!(!is_progress("Login failed."));
    }

    #[test]
    fn the_result_is_read_as_nmcli_reads_it() {
        let output = "COOKIE='webvpn=abc'\nHOST='[2001:db8::1]'\n\
                      CONNECT_URL='https://vpn.example.org/'\n\
                      FINGERPRINT='pin-sha256:xyz='\nRESOLVE='vpn.example.org:2001:db8::1'\n";
        assert_eq!(
            result(output).secrets.0,
            [
                ("cookie".to_owned(), "webvpn=abc".to_owned()),
                ("gateway".to_owned(), "https://vpn.example.org/".to_owned()),
                ("gwcert".to_owned(), "pin-sha256:xyz=".to_owned()),
                (
                    "resolve".to_owned(),
                    "vpn.example.org:2001:db8::1".to_owned()
                ),
            ]
        );
        let old = "COOKIE='c'\nHOST='1.2.3.4'\nFINGERPRINT='sha1:00'\n";
        assert_eq!(result(old).secrets[1].1, "1.2.3.4");
        assert_eq!(result("COOKIE='c'\nHOST='h'\n"), SignedIn::default());
    }
}
