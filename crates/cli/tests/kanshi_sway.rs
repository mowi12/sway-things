// SPDX-FileCopyrightText: 2026 Sway Things contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The workspaces placed by Sway Things while the user's own kanshi profile sets up the
//! displays, against a real sway and a real kanshi: the user's display setup applies, their own
//! `exec swaymsg workspace` lines don't, and the placement survives a reload of sway and an
//! edit of their profile. And the lid's switch of the Displays page: sway binds the lid at once,
//! and opening the lid turns on only the display noted as turned off for it.
//!
//! These tests need sway (and kanshi), so a plain `cargo test` skips them.
//! `scripts/check-integration.sh` runs them with `--ignored`. Each starts a headless sway of its
//! own (two displays, its own runtime directory), so the session the other tests share keeps its
//! one display and no kanshi. Not on SwayFX, which can't apply a display setup in a container.

use std::error::Error;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

use sway_things_core::pushln;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// How long kanshi and the hooks get to do something.
const PATIENCE: Duration = Duration::from_secs(20);

/// The user's kanshi config: our include at the top, then their profile for the two displays,
/// with the right one scaled and their own lines that put workspaces 1 to 4 on it.
fn user_config(ours: &Path, scale: &str) -> String {
    let mut text = format!(
        "include \"{}\"\n\nprofile 'My Desk' {{\n    output HEADLESS-1 enable scale 1 position \
         0,0\n    output HEADLESS-2 enable scale {scale} position 1920,0\n",
        ours.display()
    );
    for number in 1..=4 {
        pushln!(
            text,
            "    exec swaymsg workspace {number} output HEADLESS-2, workspace {number}, move \
             workspace to output HEADLESS-2"
        );
    }
    text.push_str("}\n");
    text
}

/// A headless sway of the test's own, ended when dropped.
struct Sway {
    child: Child,
    socket: PathBuf,
    env: Vec<(&'static str, PathBuf)>,
}

impl Sway {
    /// Starts sway with `config` in the runtime directory `runtime`, the files of Sway Things
    /// and kanshi under `config_home`, and the binary of Sway Things on its `PATH`, so kanshi
    /// started by it runs the hooks.
    fn start(runtime: &Path, config_home: &Path, state_home: &Path, config: &Path) -> Result<Self> {
        Self::start_with(runtime, config_home, state_home, config, 1, None)
    }

    /// [`Sway::start`] with `outputs` headless displays from the start, as at a login with
    /// them connected, and the programs in `programs` before all others on its `PATH`.
    fn start_with(
        runtime: &Path,
        config_home: &Path,
        state_home: &Path,
        config: &Path,
        outputs: u32,
        programs: Option<&Path>,
    ) -> Result<Self> {
        let bin = PathBuf::from(env!("CARGO_BIN_EXE_sway-things"));
        let bin_dir = bin.parent().ok_or("no directory of the binary")?;
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut paths: Vec<PathBuf> = programs.map(Path::to_owned).into_iter().collect();
        paths.push(bin_dir.to_owned());
        paths.extend(std::env::split_paths(&path));
        let env = vec![
            ("XDG_RUNTIME_DIR", runtime.to_owned()),
            ("XDG_CONFIG_HOME", config_home.to_owned()),
            ("XDG_STATE_HOME", state_home.to_owned()),
            ("PATH", PathBuf::from(std::env::join_paths(paths)?)),
        ];
        let log = fs::File::create(runtime.join("sway.log"))?;
        let child = Command::new("sway")
            .arg("--config")
            .arg(config)
            .env_remove("SWAYSOCK")
            .env_remove("WAYLAND_DISPLAY")
            .env("WLR_BACKENDS", "headless")
            .env("WLR_HEADLESS_OUTPUTS", outputs.to_string())
            .env("WLR_LIBINPUT_NO_DEVICES", "1")
            .envs(env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()?;
        let mut sway = Self {
            child,
            socket: PathBuf::new(),
            env,
        };
        sway.socket = wait_for(|| {
            fs::read_dir(runtime)
                .ok()?
                .flatten()
                .map(|entry| entry.path())
                .find(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("sway-ipc."))
                })
        })
        .ok_or("sway didn't start")?;
        // Its Wayland display, as sway gives it to what it starts: kanshictl finds kanshi by it, and
        // Sway Things the kanshi of this session to send SIGHUP to.
        let display = fs::read_dir(runtime)?
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .find(|name| name.starts_with("wayland-") && Path::new(name).extension().is_none())
            .ok_or("sway has no Wayland display")?;
        sway.env.push(("WAYLAND_DISPLAY", PathBuf::from(display)));
        Ok(sway)
    }

    /// `swaymsg` against this sway.
    fn msg(&self, args: &[&str]) -> Result<Output> {
        Ok(Command::new("swaymsg")
            .arg("--socket")
            .arg(&self.socket)
            .args(args)
            .stdin(Stdio::null())
            .output()?)
    }

    fn json(&self, kind: &str) -> Result<Value> {
        let output = self.msg(&["--raw", "--type", kind])?;
        Ok(serde_json::from_slice(&output.stdout)?)
    }

    /// The scale of the output `name`.
    fn scale(&self, name: &str) -> Option<f64> {
        self.json("get_outputs")
            .ok()?
            .as_array()?
            .iter()
            .find(|output| output["name"] == name)?["scale"]
            .as_f64()
    }

    /// The left edge of the output `name`.
    fn x(&self, name: &str) -> Option<i64> {
        self.json("get_outputs")
            .ok()?
            .as_array()?
            .iter()
            .find(|output| output["name"] == name)?["rect"]["x"]
            .as_i64()
    }

    /// Whether the output `name` is on.
    fn active(&self, name: &str) -> Option<bool> {
        self.json("get_outputs")
            .ok()?
            .as_array()?
            .iter()
            .find(|output| output["name"] == name)?["active"]
            .as_bool()
    }

    /// The output the workspace `number` is on, if it is open.
    fn workspace_output(&self, number: i64) -> Option<String> {
        self.json("get_workspaces")
            .ok()?
            .as_array()?
            .iter()
            .find(|workspace| workspace["num"] == number)?["output"]
            .as_str()
            .map(str::to_owned)
    }

    /// The `sway-things` binary in this session, as a hook or the user runs it: with sway's
    /// socket and Wayland display.
    fn sway_things(&self, args: &[&str]) -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_sway-things"))
            .args(args)
            .envs(self.env.iter().map(|(key, value)| (key, value)))
            .env("SWAYSOCK", &self.socket)
            .stdin(Stdio::null())
            .output()?)
    }

    fn log(&self) -> String {
        self.env
            .iter()
            .find(|(key, _)| *key == "XDG_RUNTIME_DIR")
            .and_then(|(_, runtime)| fs::read_to_string(runtime.join("sway.log")).ok())
            .unwrap_or_default()
    }
}

impl Drop for Sway {
    fn drop(&mut self) {
        #[allow(
            clippy::let_underscore_must_use,
            reason = "a sway that doesn't take `exit` is ended below"
        )]
        let _ = self.msg(&["exit"]);
        if wait_for(|| self.child.try_wait().ok().flatten()).is_none() {
            sway_things_core::child::end(&mut self.child);
        }
    }
}

/// `check` once it gives something, trying for [`PATIENCE`].
fn wait_for<T>(mut check: impl FnMut() -> Option<T>) -> Option<T> {
    let until = Instant::now() + PATIENCE;
    loop {
        if let Some(found) = check() {
            return Some(found);
        }
        if Instant::now() > until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Whether a process named `name` runs.
fn runs(name: &str) -> bool {
    fs::read_dir("/proc").is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            fs::read_to_string(entry.path().join("comm")).is_ok_and(|comm| comm.trim() == name)
        })
    })
}

/// Whether the `sway` on `PATH` is SwayFX, which can't apply a display setup in a container:
/// its renderer needs a render node to allocate buffers.
fn swayfx() -> Result<bool> {
    let version = Command::new("sway").arg("--version").output()?;
    Ok(String::from_utf8_lossy(&version.stdout)
        .to_lowercase()
        .contains("swayfx"))
}

/// Whether `program` is on `PATH`.
fn installed(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// Waits until the workspaces stand round robin from left to right on the two displays: the odd
/// ones on HEADLESS-1, the even ones on HEADLESS-2. Workspaces 3 and 4 are opened to see where
/// sway puts them, then left again.
fn assert_round_robin(sway: &Sway, when: &str) -> Result<()> {
    let placed =
        wait_for(|| (sway.workspace_output(1).as_deref() == Some("HEADLESS-1")).then_some(()));
    assert!(
        placed.is_some(),
        "{when}: workspace 1 is on {:?}\n{}",
        sway.workspace_output(1),
        sway.log()
    );
    // The user's own lines would move them a moment after kanshi applied the profile.
    std::thread::sleep(Duration::from_secs(2));
    for (number, display) in [(1, "HEADLESS-1"), (3, "HEADLESS-1"), (4, "HEADLESS-2")] {
        sway.msg(&["workspace", &number.to_string()])?;
        assert_eq!(
            sway.workspace_output(number).as_deref(),
            Some(display),
            "{when}: workspace {number}"
        );
    }
    sway.msg(&["workspace", "1"])?;
    Ok(())
}

#[test]
#[ignore = "needs sway and kanshi; run scripts/check-integration.sh"]
fn the_workspaces_are_placed_while_the_users_own_kanshi_profile_sets_up_the_displays() -> Result<()>
{
    assert!(installed("kanshi"), "kanshi isn't installed");
    // SwayFX can't allocate buffers in a container (its renderer needs a render node), so it
    // can't apply a display setup, the scale of the user's profile here. What is tested is the
    // same on sway.
    let version = Command::new("sway").arg("--version").output()?;
    if String::from_utf8_lossy(&version.stdout)
        .to_lowercase()
        .contains("swayfx")
    {
        eprintln!("Skipped: SwayFX can't apply a display setup in a container");
        return Ok(());
    }
    let home = tempfile::tempdir()?;
    let runtime = home.path().join("runtime");
    let config_home = home.path().join("config");
    let state_home = home.path().join("state");
    for dir in [&runtime, &config_home.join("kanshi"), &state_home] {
        fs::create_dir_all(dir)?;
    }
    // Wayland wants a runtime directory only its user can enter.
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    let ours = config_home.join("kanshi/sway-things.conf");
    let kanshi_config = config_home.join("kanshi/config");
    fs::write(&kanshi_config, user_config(&ours, "2"))?;
    let sway_config = home.path().join("sway.conf");
    fs::write(
        &sway_config,
        format!(
            "include {}/sway/sway-things/*.conf\n",
            config_home.display()
        ),
    )?;

    let sway = Sway::start(&runtime, &config_home, &state_home, &sway_config)?;
    let created = sway.msg(&["create_output"])?;
    assert!(created.status.success(), "{created:?}");

    // Workspaces placed round robin: the file of ours gets a copy of the user's profile, and
    // sway starts kanshi, which applies the copy.
    let set = sway.sway_things(&["set", "workspaces.placement", "round_robin"])?;
    assert_eq!(set.status.code(), Some(0), "{set:?}");
    let written = fs::read_to_string(&ours)?;
    assert!(
        written.contains("# Your profile \u{201c}My Desk\u{201d}"),
        "{written}"
    );
    assert!(
        written.contains("    output HEADLESS-2 enable scale 2 position 1920,0\n"),
        "{written}"
    );
    assert!(
        written.contains("    exec sway-things hook workspaces\n"),
        "{written}"
    );
    assert!(!written.contains("swaymsg"), "{written}");
    if wait_for(|| runs("kanshi").then_some(())).is_none() {
        sway.msg(&["exec", "kanshi"])?;
    }
    // The user's display setup applies.
    let scaled = wait_for(|| (sway.scale("HEADLESS-2") == Some(2.0)).then_some(()));
    assert!(
        scaled.is_some(),
        "HEADLESS-2 has scale {:?}\n{}",
        sway.scale("HEADLESS-2"),
        sway.log()
    );
    assert_round_robin(&sway, "after kanshi applied the copy")?;

    // A reload of sway: kanshi applies the profile again, and the placement stays.
    let reloaded = sway.msg(&["reload"])?;
    assert!(reloaded.status.success(), "{reloaded:?}");
    std::thread::sleep(Duration::from_secs(2));
    assert_round_robin(&sway, "after a reload of sway")?;

    // The user changes their profile: the next hook makes the copy again, and kanshi applies it.
    fs::write(&kanshi_config, user_config(&ours, "1.5"))?;
    let hook = sway.sway_things(&["hook", "workspaces"])?;
    assert_eq!(hook.status.code(), Some(0), "{hook:?}");
    let copied = fs::read_to_string(&ours)?;
    assert!(
        copied.contains("    output HEADLESS-2 enable scale 1.5 position 1920,0\n"),
        "{copied}"
    );
    // kanshi reads it again: through kanshictl, or where that is missing (Debian), on SIGHUP.
    let rescaled = wait_for(|| (sway.scale("HEADLESS-2") == Some(1.5)).then_some(()));
    assert!(
        rescaled.is_some(),
        "HEADLESS-2 has scale {:?}\n{}",
        sway.scale("HEADLESS-2"),
        sway.log()
    );
    assert_round_robin(&sway, "after the user's profile changed")?;
    Ok(())
}

#[test]
#[ignore = "needs sway; run scripts/check-integration.sh"]
fn a_workspace_opens_where_it_belongs_after_the_displays_changed() -> Result<()> {
    if swayfx()? {
        eprintln!("Skipped: SwayFX can't turn a display on in a container");
        return Ok(());
    }
    let home = tempfile::tempdir()?;
    let runtime = home.path().join("runtime");
    let config_home = home.path().join("config");
    let state_home = home.path().join("state");
    for dir in [&runtime, &config_home, &state_home] {
        fs::create_dir_all(dir)?;
    }
    // Wayland wants a runtime directory only its user can enter.
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    let sway_config = home.path().join("sway.conf");
    fs::write(
        &sway_config,
        format!(
            "include {}/sway/sway-things/*.conf\n",
            config_home.display()
        ),
    )?;
    let sway = Sway::start(&runtime, &config_home, &state_home, &sway_config)?;
    let set = sway.sway_things(&["set", "workspaces.placement", "round_robin"])?;
    assert_eq!(set.status.code(), Some(0), "{set:?}");
    sway.msg(&["reload"])?;
    std::thread::sleep(Duration::from_secs(2));

    // A display more each time, as at a dock, where they come one after the other. The hook runs
    // as kanshi runs it. Each workspace is opened only now, so sway decides where.
    for displays in 2..=3_i64 {
        let created = sway.msg(&["create_output"])?;
        assert!(created.status.success(), "{created:?}");
        std::thread::sleep(Duration::from_secs(1));
        let hook = sway.sway_things(&["hook", "workspaces"])?;
        assert_eq!(hook.status.code(), Some(0), "{hook:?}");
        // sway may have reloaded, which runs the hook once more.
        std::thread::sleep(Duration::from_secs(2));
        for number in 1..=9 {
            sway.msg(&["workspace", &number.to_string()])?;
            let display = format!("HEADLESS-{}", (number - 1) % displays + 1);
            assert_eq!(
                sway.workspace_output(number).as_deref(),
                Some(display.as_str()),
                "{displays} displays: workspace {number}\n{}",
                sway.log()
            );
        }
    }
    Ok(())
}

/// As many sway configs do: kanshi started again at every start and reload of sway, a moment
/// after every kanshi was ended (`pkill -x kanshi`), here those of this session only, so the
/// kanshi of another test lives on. It starts half a second after [`HOOK`] let the hook run.
const RESTART: &str = r#"#!/bin/sh
for process in /proc/[0-9]*; do
  if [ "$(cat "$process/comm" 2>/dev/null)" = kanshi ] &&
    tr '\0' '\n' <"$process/environ" | grep -qx "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR"; then
    kill "${process#/proc/}"
  fi
done
tries=0
while [ ! -e "$XDG_RUNTIME_DIR/hook-ran" ] && [ $tries -lt 100 ]; do
  sleep 0.1
  tries=$((tries + 1))
done
sleep 0.5
echo $$ >"$XDG_RUNTIME_DIR/kanshi.pid"
exec kanshi
"#;

/// `sway-things` for sway and kanshi, which runs the one named `REAL`. The hook that sway runs
/// at its start waits until sway turned on both displays, as it has on a real machine: asked
/// earlier, sway names none, and the hook would place nothing, right or wrong. What sway said is
/// kept in `at-hook.json`.
const HOOK: &str = r#"#!/bin/sh
if [ "$*" = "hook workspaces --started" ] && [ ! -e "$XDG_RUNTIME_DIR/hook-ran" ]; then
  tries=0
  while [ $tries -lt 100 ]; do
    swaymsg --raw --type get_outputs >"$XDG_RUNTIME_DIR/at-hook.json"
    if [ "$(grep -o '"active": *true' "$XDG_RUNTIME_DIR/at-hook.json" | wc -l)" -eq 2 ]; then
      break
    fi
    sleep 0.1
    tries=$((tries + 1))
  done
  : >"$XDG_RUNTIME_DIR/hook-ran"
fi
exec "REAL" "$@"
"#;

/// Writes the script `text` to `path`, for sway to run.
fn write_script(path: &Path, text: &str) -> Result<()> {
    fs::write(path, text)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[test]
#[ignore = "needs sway and kanshi; run scripts/check-integration.sh"]
fn the_workspaces_stand_left_to_right_after_a_login_whose_config_starts_kanshi_again() -> Result<()>
{
    assert!(installed("kanshi"), "kanshi isn't installed");
    if swayfx()? {
        eprintln!("Skipped: SwayFX can't apply a display setup in a container");
        return Ok(());
    }
    let home = tempfile::tempdir()?;
    let runtime = home.path().join("runtime");
    let config_home = home.path().join("config");
    let state_home = home.path().join("state");
    let programs = home.path().join("bin");
    for dir in [
        &runtime,
        &config_home.join("kanshi"),
        &config_home.join("sway-things"),
        &state_home,
        &programs,
    ] {
        fs::create_dir_all(dir)?;
    }
    // Wayland wants a runtime directory only its user can enter.
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    let login = |config: &Path| {
        Sway::start_with(
            &runtime,
            &config_home,
            &state_home,
            config,
            2,
            Some(&programs),
        )
    };

    // Which display sway puts left by itself: the profile remembers the other one there.
    let empty = home.path().join("empty.conf");
    fs::write(&empty, "")?;
    let (right, left) = {
        let sway = login(&empty)?;
        let on = wait_for(|| {
            ["HEADLESS-1", "HEADLESS-2"]
                .iter()
                .all(|name| sway.active(name) == Some(true))
                .then_some(())
        });
        assert!(on.is_some(), "the displays aren't on\n{}", sway.log());
        if sway.x("HEADLESS-1") == Some(0) {
            ("HEADLESS-1", "HEADLESS-2")
        } else {
            ("HEADLESS-2", "HEADLESS-1")
        }
    };

    let ours = config_home.join("kanshi/sway-things.conf");
    fs::write(
        config_home.join("kanshi/config"),
        format!("include \"{}\"\n", ours.display()),
    )?;
    fs::write(
        config_home.join("sway-things/displays.toml"),
        format!(
            "version = 1\n\n[[profile]]\n\n[profile.output.{left}]\nenabled = true\nposition = \
             \"0,0\"\n\n[profile.output.{right}]\nenabled = true\nposition = \"1920,0\"\n"
        ),
    )?;
    let restart = home.path().join("restart-kanshi");
    write_script(&restart, RESTART)?;
    write_script(
        &programs.join("sway-things"),
        &HOOK.replace("REAL", env!("CARGO_BIN_EXE_sway-things")),
    )?;
    let sway_config = home.path().join("sway.conf");
    fs::write(
        &sway_config,
        format!(
            "include {}/sway/sway-things/*.conf\nexec_always {}\n",
            config_home.display(),
            restart.display()
        ),
    )?;
    let hook_ran = runtime.join("hook-ran");
    let at_hook = runtime.join("at-hook.json");
    let kanshi_pid = runtime.join("kanshi.pid");
    {
        // No hook of the workspaces runs before the rule is set: kanshi doesn't wait for it.
        fs::write(&hook_ran, "")?;
        let sway = login(&sway_config)?;
        // With kanshi running, the displays are left to it: 20-output.conf places none.
        let started = wait_for(|| kanshi_pid.is_file().then_some(()));
        assert!(started.is_some(), "kanshi didn't start\n{}", sway.log());
        std::thread::sleep(Duration::from_secs(1));
        let set = sway.sway_things(&["set", "workspaces.placement", "round_robin"])?;
        assert_eq!(set.status.code(), Some(0), "{set:?}");
    }
    assert!(fs::read_to_string(&ours)?.contains("exec sway-things hook workspaces"));
    let outputs = fs::read_to_string(config_home.join("sway/sway-things/20-output.conf"))?;
    assert!(!outputs.contains("\noutput "), "{outputs}");

    // The login: kanshi moves the displays only after the hook asked for them. A new login
    // starts without the note of what sway was told for the workspaces.
    let note = runtime.join("sway-things-workspace-displays");
    for file in [&note, &hook_ran, &at_hook, &kanshi_pid] {
        if file.exists() {
            fs::remove_file(file)?;
        }
    }
    let sway = login(&sway_config)?;
    let arranged = wait_for(|| {
        (kanshi_pid.is_file() && sway.x(left) == Some(0) && sway.x(right) == Some(1920))
            .then_some(())
    });
    assert!(
        arranged.is_some(),
        "{left} stands at {:?}\n{}",
        sway.x(left),
        sway.log()
    );
    // The hook had the wrong order before it, so placing the workspaces at once would show.
    let seen: Value = serde_json::from_str(&fs::read_to_string(&at_hook)?)?;
    let first = seen
        .as_array()
        .and_then(|outputs| outputs.iter().find(|output| output["rect"]["x"] == 0))
        .map(|output| &output["name"]);
    assert_eq!(first, Some(&Value::from(right)), "{seen}");
    // The hooks, and the reloads they may cause, are done: the hook waits four seconds at most.
    std::thread::sleep(Duration::from_secs(6));
    // The first placement was right: sway wasn't reloaded to correct it. Its second line holds
    // the times of the reloads.
    let noted = fs::read_to_string(&note)?;
    assert_eq!(noted.lines().nth(1), Some(""), "{noted}\n{}", sway.log());
    for number in 1..=4_i64 {
        sway.msg(&["workspace", &number.to_string()])?;
        let display = if number % 2 == 1 { left } else { right };
        assert_eq!(
            sway.workspace_output(number).as_deref(),
            Some(display),
            "workspace {number}\n{}",
            sway.log()
        );
    }
    Ok(())
}

#[test]
#[ignore = "needs sway; run scripts/check-integration.sh"]
fn the_lid_is_bound_at_once_and_opening_it_turns_on_only_what_was_turned_off() -> Result<()> {
    if swayfx()? {
        eprintln!("Skipped: SwayFX can't turn a display on in a container");
        return Ok(());
    }
    let home = tempfile::tempdir()?;
    let runtime = home.path().join("runtime");
    let config_home = home.path().join("config");
    let state_home = home.path().join("state");
    for dir in [&runtime, &config_home, &state_home] {
        fs::create_dir_all(dir)?;
    }
    // Wayland wants a runtime directory only its user can enter.
    fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
    let sway_config = home.path().join("sway.conf");
    fs::write(
        &sway_config,
        format!(
            "include {}/sway/sway-things/*.conf\n",
            config_home.display()
        ),
    )?;
    let sway = Sway::start(&runtime, &config_home, &state_home, &sway_config)?;
    let created = sway.msg(&["create_output"])?;
    assert!(created.status.success(), "{created:?}");

    // Switched on: the generated file binds the lid, and sway has the bindings at once.
    let set = sway.sway_things(&["set", "lid.panel_off", "true"])?;
    assert_eq!(set.status.code(), Some(0), "{set:?}");
    let hooks = fs::read_to_string(config_home.join("sway/sway-things/80-hooks.conf"))?;
    assert!(
        hooks.contains(
            "bindswitch --locked --no-warn --reload lid:on exec sway-things hook lid closed\n"
        ),
        "{hooks}"
    );
    // sway refuses to take away a binding it doesn't have. `--`: `--locked` isn't swaymsg's.
    let unbound = sway.msg(&["--", "unbindswitch", "--locked", "lid:on"])?;
    assert!(unbound.status.success(), "lid:on wasn't bound: {unbound:?}");

    // Neither headless display is a built-in panel: closing the lid turns nothing off.
    let closed = sway.sway_things(&["hook", "lid", "closed"])?;
    assert_eq!(closed.status.code(), Some(0), "{closed:?}");
    assert_eq!(sway.active("HEADLESS-1"), Some(true));
    assert_eq!(sway.active("HEADLESS-2"), Some(true));

    // A display noted as turned off for the lid comes back when it opens, and the note goes.
    let off = sway.msg(&["output", "HEADLESS-2", "disable"])?;
    assert!(off.status.success(), "{off:?}");
    let note = runtime.join("sway-things-lid");
    fs::write(&note, format!("{}\nHEADLESS-2\n", sway.socket.display()))?;
    let open = sway.sway_things(&["hook", "lid", "open"])?;
    assert_eq!(open.status.code(), Some(0), "{open:?}");
    assert!(
        wait_for(|| (sway.active("HEADLESS-2") == Some(true)).then_some(())).is_some(),
        "HEADLESS-2 stayed off\n{}",
        sway.log()
    );
    assert!(!note.exists());
    // Opening again turns nothing on: a display switched off on purpose stays off.
    let off = sway.msg(&["output", "HEADLESS-2", "disable"])?;
    assert!(off.status.success(), "{off:?}");
    let open = sway.sway_things(&["hook", "lid", "open"])?;
    assert_eq!(open.status.code(), Some(0), "{open:?}");
    assert_eq!(sway.active("HEADLESS-2"), Some(false));
    Ok(())
}
