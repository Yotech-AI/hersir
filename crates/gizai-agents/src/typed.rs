//! HT-15: an account is the command you type (`claude2`): an alias, a function or a script, started through your own
//! shell the way a terminal starts it, so whatever your shell's startup file sets up for it holds.
//!
//! Linux and macOS: `/bin/sh` first moves the CLI's input and output to descriptors 7 and 8 and gives the shell empty
//! ones, so a startup file can neither read the CLI's input (an `exec fish` there would run a prompt as commands) nor
//! print into its output. bash as a login shell (macOS) closes descriptors 3 to 19 as it starts, so for it that bash
//! itself moves them to 20 and 21 instead (`HIGH_FDS`). Then your shell (`$SHELL`, else your user's) runs as an
//! interactive shell, on macOS as a login shell too, as Terminal starts it: it goes back to the run's folder (a startup
//! file may `cd`), and runs the command with the CLI's arguments as they are (`"$@"`, never in the command's text) on
//! the descriptors moved. Job control is off, so the CLI stays in the shell's process group and a stop ends both, and
//! the shell writes no history.
//! A login shell that can't take that line (fish, nushell, …) is replaced by bash: an alias that lives only there isn't
//! seen, a script on your PATH is. What the startup file writes to the error output stays there, before the CLI's own.
//!
//! Windows: PowerShell (`pwsh.exe`, else Windows PowerShell), which loads your profile first. The CLI's arguments come in
//! variables of their own, which the script takes out of the environment before the command runs.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::os::{self, End};

/// Where the CLI's input and output wait while the shell starts (Linux and macOS), and the shell that puts them there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fds {
    input: u8,
    output: u8,
}

/// 7 and 8, which every POSIX shell can name, put there by `/bin/sh`.
const LOW_FDS: Fds = Fds { input: 7, output: 8 };
/// 20 and 21, above what bash as a login shell closes as it starts: an interactive login bash closes descriptors 3 to
/// 19 (`CLOSE_FDS_AT_LOGIN`; macOS's own bash 3.2 closes them, later ones mark them close-on-exec). Only bash names
/// them for sure (dash, which can be `/bin/sh`, names 0 to 9 only), so that bash puts them there itself.
const HIGH_FDS: Fds = Fds { input: 20, output: 21 };
/// The run's folder, from `/bin/sh` to your shell's line, taken out before the command (Linux and macOS).
const DIR_VAR: &str = "HERSIR_TYPED_DIR";
/// Windows: how many arguments there are, and each one (`HERSIR_TYPED_ARG_0`, …).
const ARGC_VAR: &str = "HERSIR_TYPED_ARGC";
const ARG_VAR: &str = "HERSIR_TYPED_ARG_";
/// How long the try (`try_once`) may take before it is ended.
pub const TRY_LIMIT: Duration = Duration::from_secs(20);

/// An account's command and the shell it runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    /// The shell that runs it (`shell_for`).
    pub shell: PathBuf,
    /// The shell's own arguments before its command line: `-l` on macOS, `-NoLogo` on Windows.
    pub shell_args: Vec<String>,
    /// What you type: `claude2`, `~/bin/claude-work`, `CLAUDE_CONFIG_DIR=~/.claude-3 claude`.
    pub command: String,
}

/// Shells that take `-i -c '<line>' <name> <args>` and the line's POSIX syntax (Linux and macOS).
const POSIX_SHELLS: [&str; 10] = ["sh", "bash", "zsh", "ksh", "ksh93", "mksh", "pdksh", "dash", "ash", "yash"];

/// Whether `shell` is one of `POSIX_SHELLS`, by its file name.
pub fn posix_shell(shell: &Path) -> bool {
    shell.file_stem().and_then(|n| n.to_str()).is_some_and(|n| POSIX_SHELLS.contains(&n.to_ascii_lowercase().as_str()))
}

/// The shell an account's command runs in, with its own arguments: `os::user_shell` (your `$SHELL`, else your user's;
/// on macOS as a login shell; on Windows PowerShell 7, else Windows PowerShell), with two changes: a shell outside
/// `POSIX_SHELLS` becomes bash (found on `path`, else /bin/bash, else /bin/sh), and on Windows cmd.exe becomes Windows
/// PowerShell, which every Windows has.
pub fn shell_for(path: &std::ffi::OsStr) -> (PathBuf, Vec<String>) {
    let (shell, args) = os::user_shell(path);
    let args: Vec<String> = args.into_iter().map(|a| a.to_string_lossy().into_owned()).collect();
    if cfg!(windows) {
        if powershell(&shell) {
            return (shell, args);
        }
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
        let ps = root.join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
        return (if ps.is_file() { ps } else { PathBuf::from("powershell.exe") }, vec!["-NoLogo".into()]);
    }
    if posix_shell(&shell) {
        return (shell, args);
    }
    let bash = os::find_in("bash", path).or_else(|| Some(PathBuf::from("/bin/bash")).filter(|p| p.is_file()))
        .unwrap_or_else(|| PathBuf::from("/bin/sh"));
    (bash, args)
}

fn powershell(shell: &Path) -> bool {
    shell.file_stem().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("pwsh") || n.eq_ignore_ascii_case("powershell"))
}

/// A line that can't be in what a startup file prints, for one try.
fn mark() -> String {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    format!("hersir-typed-{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>())
}

impl Typed {
    /// The program, its arguments and the variables to add that start the command with `args` (Linux and macOS:
    /// `/bin/sh`, see the module's notes; Windows: the shell itself). `mark`: a line the shell prints on the CLI's
    /// output and on its error output just before the command (`try_once`).
    pub fn argv(&self, args: &[String], mark: Option<&str>) -> (PathBuf, Vec<String>, Vec<(String, String)>) {
        if cfg!(windows) {
            return self.powershell_argv(args, mark);
        }
        let name = self.shell.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "sh".into());
        // bash in POSIX mode reads no startup file of its own (BASH_ENV) before it moves them, as `/bin/sh` reads none
        let (mover, mut a, fds) = if self.bash_login() {
            (self.shell.clone(), vec!["--posix".to_string()], HIGH_FDS)
        } else {
            (PathBuf::from("/bin/sh"), vec![], LOW_FDS)
        };
        let Fds { input, output } = fds;
        a.extend(["-c".to_string(),
                  format!("{DIR_VAR}=$PWD; export {DIR_VAR}; exec {input}<&0 {output}>&1 </dev/null >/dev/null; exec \"$@\""),
                  "hersir".into(), self.shell.display().to_string()]);
        a.extend(self.shell_args.iter().cloned());
        a.extend(["-i".into(), "-c".into(), self.line(mark, fds), name]);
        a.extend(args.iter().cloned());
        (mover, a, vec![])
    }

    /// Whether the shell is bash started as a login shell (`-l`, as on macOS), which closes descriptors 3 to 19 as it
    /// starts (`HIGH_FDS`).
    fn bash_login(&self) -> bool {
        self.shell.file_stem().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("bash"))
            && self.shell_args.iter().any(|a| a == "-l" || a == "--login")
    }

    /// What your shell runs (Linux and macOS): job control off, no history file, back to the run's folder, then the
    /// command on the CLI's own input and output, from where they waited (`fds`).
    fn line(&self, mark: Option<&str>, fds: Fds) -> String {
        let Fds { input, output } = fds;
        let mark = mark.map(|m| format!("printf '\\n%s\\n' '{m}' >&{output}; printf '\\n%s\\n' '{m}' >&2; ")).unwrap_or_default();
        format!("set +m 2>/dev/null; unset HISTFILE; cd -- \"${DIR_VAR}\" || exit 126; unset {DIR_VAR}; {mark}{} \"$@\" \
                 0<&{input} 1>&{output} {input}<&- {output}>&-", self.command.trim())
    }

    /// Windows: PowerShell with your profile, the script as `-EncodedCommand`, the arguments in variables.
    fn powershell_argv(&self, args: &[String], mark: Option<&str>) -> (PathBuf, Vec<String>, Vec<(String, String)>) {
        let mut env = vec![(ARGC_VAR.to_string(), args.len().to_string())];
        env.extend(args.iter().enumerate().map(|(i, a)| (format!("{ARG_VAR}{i}"), a.clone())));
        let mark = mark.map(|m| format!("[Console]::Out.WriteLine(\"`n{m}\"); [Console]::Out.Flush(); [Console]::Error.WriteLine(\"`n{m}\")\n"))
            .unwrap_or_default();
        // Windows PowerShell 5.1 passes a native command's arguments without escaping their quotes, so they are escaped
        // here as Windows reads a command line; PowerShell 7.3 and later do it themselves with 'Standard'.
        let script = format!(r#"$ErrorActionPreference = 'Continue'
$hersirArgs = @(for ($i = 0; $i -lt [int]$env:{ARGC_VAR}; $i++) {{ [Environment]::GetEnvironmentVariable("{ARG_VAR}$i") }})
Get-ChildItem Env: | Where-Object {{ $_.Name -like 'HERSIR_TYPED_*' }} | ForEach-Object {{ Remove-Item -LiteralPath "Env:$($_.Name)" }}
Set-Location -LiteralPath ([Environment]::CurrentDirectory)
if (Get-Variable PSNativeCommandArgumentPassing -ErrorAction SilentlyContinue) {{ $PSNativeCommandArgumentPassing = 'Standard' }}
else {{ $hersirArgs = @($hersirArgs | ForEach-Object {{ if ($_ -eq '') {{ '""' }} else {{ $a = $_ -replace '(\\*)"', '$1$1\"'; if ($a -match '\s') {{ $a -replace '(\\+)$', '$1$1' }} else {{ $a }} }} }}) }}
{mark}$global:LASTEXITCODE = $null
{} @hersirArgs
$ok = $?; $code = $global:LASTEXITCODE
if ($code -is [int] -and ($code -ne 0 -or $ok)) {{ exit $code }}
if ($ok) {{ exit 0 }} else {{ exit 1 }}
"#, self.command.trim());
        let mut a = self.shell_args.clone();
        a.extend(["-NonInteractive".into(), "-EncodedCommand".into(), utf16_base64(&script)]);
        (self.shell.clone(), a, env)
    }

    /// `exec` started through the shell: its program and arguments become the shell's, its variables get the shell's
    /// own; its input, kind, slice and MCP config stay.
    pub fn wrap(&self, exec: crate::process::Exec) -> crate::process::Exec {
        let (bin, args, more) = self.argv(&exec.args, None);
        let mut env = exec.env;
        env.extend(more);
        crate::process::Exec { bin, args, env, typed: None, ..exec }
    }

    /// Tries the command once with `--version` (HT-103: OpenCode's with `--standalone`, `kinds::version_args`), through the
    /// shell as a run would start it, in `cwd` with `env` on top of
    /// Hersir's environment (without the variables `run_env` keeps from a run of `kind`): Ok with the first line it
    /// printed, else Err with what the shell said. It ends when the shell does, or after `TRY_LIMIT`, whatever a startup
    /// file left running in the background. It blocks: call it off the async threads.
    pub fn try_once(&self, env: &[(String, String)], kind: Option<crate::cli::Kind>, cwd: &Path) -> Result<String, String> {
        let command = self.command.trim();
        let mark = mark();
        // HT-103: OpenCode's with `--standalone` (`kinds::version_args`)
        let (bin, args, more) = self.argv(&crate::kinds::version_args(kind), Some(&mark));
        let mut cmd = os::command(&bin);
        for name in crate::run_env::left_out_now(kind, env) {
            cmd.env_remove(name);
        }
        cmd.args(&args).envs(env.iter().chain(&more).map(|(k, v)| (k.as_str(), v.as_str()))).current_dir(cwd)
            .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let (mut child, tree) = os::spawn_tree(&mut cmd, false)
            .map_err(|e| format!("the shell {} couldn't be started: {e}", self.shell.display()))?;
        let read = |from: Option<Box<dyn Read + Send>>| {
            let got: Arc<Mutex<Vec<u8>>> = Arc::default();
            let into = got.clone();
            let done = std::thread::spawn(move || {
                let Some(mut from) = from else { return };
                let mut buf = [0u8; 4096];
                while let Ok(n) = from.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    into.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&buf[..n]);
                }
            });
            (got, done)
        };
        let out = read(child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
        let err = read(child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
        let deadline = Instant::now() + TRY_LIMIT;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
                Ok(None) => {
                    tree.end_for(End::Kill, "Hersir tried an account's command, and it didn't finish within 20 seconds");
                    let _ = child.wait();
                    return Err(format!("`{command} --version` didn't finish within {} seconds", TRY_LIMIT.as_secs()));
                }
                Err(e) => return Err(e.to_string()),
            }
        };
        // What it wrote just before it ended is with the readers in a moment; a job a startup file left running may keep
        // the outputs open much longer, and isn't waited for.
        let settled = Instant::now() + Duration::from_millis(500);
        while !(out.1.is_finished() && err.1.is_finished()) && Instant::now() < settled {
            std::thread::sleep(Duration::from_millis(5));
        }
        let text = |got: &Arc<Mutex<Vec<u8>>>| String::from_utf8_lossy(&got.lock().unwrap_or_else(|e| e.into_inner())).into_owned();
        verdict(command, &mark, status.success(), &text(&out.0), &text(&err.0), &status.to_string())
    }
}

/// What a try found, from its two outputs: Ok with the first line after the mark on the output when the shell succeeded,
/// else Err with the lines after the mark on the error output (the last three, at most 300 characters). Without the mark
/// on the output, the shell ended before it got to the command: then the error says so, with the last line the shell
/// wrote.
fn verdict(command: &str, mark: &str, ok: bool, out: &str, err: &str, status: &str) -> Result<String, String> {
    let lines = |text: &str| text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let after = |text: &str| text.find(mark).map(|at| text[at + mark.len()..].to_string());
    let Some(printed) = after(out) else {
        let said = lines(err).pop().map(|l| format!(": {}", cut(&l))).unwrap_or_default();
        return Err(format!("the shell ended before it got to `{command}` (its startup file exits, or starts another shell){said}"));
    };
    if ok {
        return Ok(lines(&printed).into_iter().next().map(|l| cut(&l)).unwrap_or_default());
    }
    let said = lines(&after(err).unwrap_or_default());
    match said.len() {
        0 => Err(format!("`{command} --version` ended with {status} and said nothing")),
        n => Err(cut(&said[n.saturating_sub(3)..].join(" "))),
    }
}

fn cut(s: &str) -> String {
    if s.chars().count() <= 300 {
        return s.to_string();
    }
    format!("{}…", s.chars().take(299).collect::<String>())
}

/// `s` as PowerShell's `-EncodedCommand` takes it: UTF-16LE, in base64.
fn utf16_base64(s: &str) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

