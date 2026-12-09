//! Memory for agent runs (GA-202, docs/PLATFORMS.md): one limit for all of a Gizai's agent runs together, Settings →
//! Runs. On Linux with a systemd user session every run, chat answer, board check and worktree preparation starts in a
//! scope of its own inside one slice per data folder (`slice_name`), whose MemoryMax is the limit and MemoryHigh 90% of
//! it, without swap: the runs are slowed down first, and only at the limit does Linux end a process, one inside the
//! slice, never Gizai. On every system the start check reads what the runs use and what the computer has free
//! (`Reading`).
//!
//! What a run leaves behind in its scope (GA-211): a process it started in a group of its own (a browser started
//! detached, `setsid`, a daemon) outlives the run's process group, but not its scope. Each scope has a name Gizai picks
//! (`Slice::scoped`), so its folder is known before the program starts, and when the program has ended what is left in
//! it ends too (`Scope::end_leftovers`). Quitting ends whatever is still in the slice (`Slice::end_leftovers`), and so
//! does the next start after a crash (`end_leftovers_in`).
//!
//! Memory per run (GA-277): each scope also gets a MemoryMax of its own, without a MemoryHigh (`Slice::with_run_limit`,
//! which `RunsMemory::slice` applies), so one runaway process is ended inside its own run at once, before the slice
//! reaches its MemoryHigh and slows every run down. Which limit ended a process tells the scope's `oom` count
//! (`OomKill::own_limit`).
//!
//! CPU and disk (GA-369, `run_cpu`): the slice, `gizai.slice` above it and each scope get `CPUWeight=20` and `IOWeight=20`
//! (your desktop's apps have 100), and CPU for agents is the slice's `CPUQuota=` (`Slice::set_cpu_cap`). Each process
//! Hersir ends here is named in its log with why (`signal_log`).
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::os;
use crate::run_cpu::WEIGHT;

/// A gigabyte as Settings → Runs counts it: 2³⁰ bytes, as systemd's `G` and `free -g` count.
pub const GB: u64 = 1 << 30;

/// Where Linux shows the unified cgroup hierarchy (cgroup v2).
const CGROUP_ROOT: &str = "/sys/fs/cgroup";

/// How long systemctl or a slice's first scope may take.
const QUICK: Duration = Duration::from_secs(15);

/// The slice all of Hersir's agent runs' slices are in (`slice_name`), beside your desktop's `app.slice` in your user's
/// systemd: its CPUWeight and IOWeight hold the agents below your programs (GA-369).
pub const PARENT_SLICE: &str = "gizai.slice";

/// How long what a run left running in its scope gets after SIGTERM, before SIGKILL (GA-211).
pub const LEFTOVER_GRACE: Duration = Duration::from_secs(3);

/// This computer's memory in bytes: MemTotal in /proc/meminfo on Linux, hw.memsize on macOS, the physical memory
/// Windows reports (GlobalMemoryStatusEx). None when the system doesn't say.
pub fn total() -> Option<u64> {
    #[cfg(target_os = "linux")]
    return std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| meminfo_value(&t, "MemTotal"));
    #[cfg(target_os = "macos")]
    return sysctl_u64("hw.memsize");
    #[cfg(windows)]
    return memory_status().map(|m| m.ullTotalPhys);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    None
}

/// The memory this computer has free for new work now, in bytes: MemAvailable in /proc/meminfo on Linux; on macOS the
/// share of hw.memsize its memory pressure counts as available (kern.memorystatus_level); on Windows the available
/// physical memory (GlobalMemoryStatusEx). None when the system doesn't say.
pub fn available() -> Option<u64> {
    #[cfg(target_os = "linux")]
    return std::fs::read_to_string("/proc/meminfo").ok().and_then(|t| meminfo_value(&t, "MemAvailable"));
    #[cfg(target_os = "macos")]
    return mac_available();
    #[cfg(windows)]
    return memory_status().map(|m| m.ullAvailPhys);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    None
}

/// A value in /proc/meminfo's text, in bytes ("MemAvailable:   48729820 kB"). Plain text work, the same on every system.
pub fn meminfo_value(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|l| {
        let mut words = l.strip_prefix(key)?.strip_prefix(':')?.split_whitespace();
        let n: u64 = words.next()?.parse().ok()?;
        Some(if words.next() == Some("kB") { n.saturating_mul(1024) } else { n })
    })
}

/// A value in a cgroup's memory.stat or memory.events text ("anon 123456", "oom_kill 1"). Plain text work.
pub fn stat_value(text: &str, key: &str) -> Option<u64> {
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(' ')?;
        if k == key { v.trim().parse().ok() } else { None }
    })
}

/// macOS: a 64-bit sysctl (hw.memsize).
#[cfg(target_os = "macos")]
fn sysctl_u64(name: &str) -> Option<u64> {
    let name = std::ffi::CString::new(name).ok()?;
    let mut value: u64 = 0;
    let mut size = std::mem::size_of::<u64>();
    // SAFETY: sysctlbyname writes at most `size` bytes into `value` and sets `size` to how many it wrote.
    let ok = unsafe { libc::sysctlbyname(name.as_ptr(), (&raw mut value).cast(), &mut size, std::ptr::null_mut(), 0) } == 0;
    (ok && size == std::mem::size_of::<u64>()).then_some(value)
}

/// macOS: what is available, from the share of memory the kernel's memory pressure counts as available (0 to 100).
#[cfg(target_os = "macos")]
fn mac_available() -> Option<u64> {
    let name = std::ffi::CString::new("kern.memorystatus_level").ok()?;
    let mut level: libc::c_int = 0;
    let mut size = std::mem::size_of::<libc::c_int>();
    // SAFETY: sysctlbyname writes at most `size` bytes into `level` and sets `size` to how many it wrote.
    let ok = unsafe { libc::sysctlbyname(name.as_ptr(), (&raw mut level).cast(), &mut size, std::ptr::null_mut(), 0) } == 0;
    if !ok || size != std::mem::size_of::<libc::c_int>() {
        return None;
    }
    Some(total()? / 100 * level.clamp(0, 100) as u64)
}

/// Windows: the system's memory status.
#[cfg(windows)]
fn memory_status() -> Option<windows_sys::Win32::System::SystemInformation::MEMORYSTATUSEX> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: a plain call with a buffer of the size its dwLength gives.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status)
}

/// The slice for the agent runs of the Gizai whose data folder is `data_dir`: `gizai-runs-` and the first 8 hex digits
/// of the SHA-256 of the folder's path (the same folder however it is spelled, as the data folder's key in
/// `src-tauri/src/lib.rs`), so a test Gizai with its own data folder never touches the slice of the Gizai its agents run
/// in. The dashes put it in `gizai.slice` and `gizai-runs.slice`, which systemd makes when it is first used.
pub fn slice_name(data_dir: &Path) -> String {
    use sha2::{Digest, Sha256};
    let canon = data_dir.canonicalize().unwrap_or_else(|_| data_dir.to_path_buf());
    let hash = Sha256::digest(canon.to_string_lossy().as_bytes());
    let hex: String = hash.iter().take(4).map(|b| format!("{b:02x}")).collect();
    format!("gizai-runs-{hex}.slice")
}

/// The slice's MemoryMax and MemoryHigh (90% of it) for a limit of `max` bytes, both in whole 4 KiB pages, as the kernel
/// keeps them: memory.max and memory.high read back these numbers. A scope's own limit per run is the first of them.
pub fn limits_for(max: u64) -> (u64, u64) {
    const PAGE: u64 = 4096;
    let max = max / PAGE * PAGE;
    (max, max / 10 * 9 / PAGE * PAGE)
}

/// A Gizai's slice for its agent runs (Linux with a systemd user session), from `Slice::set_up`.
#[derive(Debug, Clone)]
pub struct Slice {
    name: String,
    /// Its cgroup folder: /sys/fs/cgroup/user.slice/user-<uid>.slice/user@<uid>.service/gizai.slice/gizai-runs.slice/<name>.
    dir: PathBuf,
    /// systemd-run and systemctl, found on Gizai's PATH when the slice was set up.
    systemd_run: PathBuf,
    systemctl: PathBuf,
    /// systemd-run gets --expand-environment=no (systemd 254 and newer): without it, it turns `$$` into `$` and
    /// `$VARIABLE` and `${VARIABLE}` into a value from Gizai's environment in every argument before the program starts,
    /// while outside the slice the program gets them as they are. Older systemd doesn't know the switch, and doesn't
    /// expand a scope's arguments either.
    keep_args: bool,
    /// The scopes get OOMPolicy=continue (systemd 253 and newer): when Linux ends a process at the limit, the rest of its
    /// run goes on. Older systemd has no OOM policy for scopes and lets them run on anyway.
    oom_continue: bool,
    /// Memory per run (GA-277): each scope's own MemoryMax in bytes, in whole 4 KiB pages; None for scopes without a
    /// limit of their own, as a slice straight from `set_up` makes them.
    run_max: Option<u64>,
}

impl Slice {
    /// Sets the slice `name` up for agent runs with a limit of `max` bytes: its MemoryMax, MemoryHigh (90%) and no swap
    /// through your user's systemd (`systemctl --user set-property --runtime`, which lasts until you log out; Gizai sets
    /// them at each start), then a first scope in it (`systemd-run --user --scope`) that says where the slice's cgroup
    /// is, and the kernel's memory.max there. Err says why it can't be: no systemd (another init system, a container), no
    /// user session, no cgroup v2, the memory controller off, or `HERSIR_RUNS_SLICE=off` (or `GIZAI_RUNS_SLICE=off`: a
    /// test of Hersir without it).
    /// Linux only; elsewhere always Err.
    pub fn set_up(name: &str, max: u64) -> Result<Slice, String> {
        if crate::env::var_os("HERSIR_RUNS_SLICE").is_some_and(|v| v == "off") {
            return Err("HERSIR_RUNS_SLICE is off".into());
        }
        #[cfg(target_os = "linux")]
        {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let find = |p: &str| os::find_in(p, &path).ok_or_else(|| format!("{p} isn't installed, so this Linux has no systemd"));
            let (systemd_run, systemctl) = (find("systemd-run")?, find("systemctl")?);
            if std::env::var_os("XDG_RUNTIME_DIR").is_none_or(|d| d.is_empty()) {
                return Err("there is no systemd user session (XDG_RUNTIME_DIR isn't set)".into());
            }
            let mut slice = Slice { name: name.to_string(), dir: PathBuf::new(), systemd_run, systemctl, keep_args: true,
                                    oom_continue: true, run_max: None };
            slice.set_properties(max)?;
            // GA-369: the weights that hold the agents below your desktop's programs; the memory limit holds without them
            if let Err(e) = slice.set_parent_weights() {
                eprintln!("hersir: agent runs keep the CPU weight of your desktop's programs: {e}");
            }
            // systemd older than 254 refuses --expand-environment as an unknown option (and expands nothing in a scope);
            // only then is it left out, so a systemd that expands always gets it
            let mut probed = slice.probe();
            if probed.as_ref().is_err_and(|why| why.contains("expand-environment")) {
                slice.keep_args = false;
                probed = slice.probe();
            }
            // systemd 253 and newer take an OOM policy for a scope; older ones refuse the property
            let cgroup = match probed {
                Ok(c) => c,
                Err(_) => {
                    slice.oom_continue = false;
                    slice.probe()?
                }
            };
            slice.dir = slice_dir(&cgroup, name).ok_or_else(|| format!("a scope in {name} started in {cgroup} instead"))?;
            slice.check(max)?;
            Ok(slice)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (name, max);
            Err("only Linux enforces a memory limit for agent runs".into())
        }
    }

    /// Its unit name, `gizai-runs-<8 hex digits>.slice`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Its cgroup folder under /sys/fs/cgroup.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A new limit of `max` bytes: MemoryMax and MemoryHigh (90%) change together, at once, for the runs at work too.
    /// Lowering it below what the runs use now makes Linux reclaim at once, and end a process when it can't.
    pub fn set_limit(&self, max: u64) -> Result<(), String> {
        self.set_properties(max)?;
        self.check(max)
    }

    /// What the slice's processes use now, without the file cache: `anon` in its memory.stat. The cache fills up to the
    /// limit and is handed back when needed, so it doesn't count.
    pub fn used(&self) -> Option<u64> {
        stat_value(&std::fs::read_to_string(self.dir.join("memory.stat")).ok()?, "anon")
    }

    /// Its MemoryMax and MemoryHigh as the kernel has them (memory.max, memory.high), in bytes; None for `max` (none)
    /// or when they can't be read.
    pub fn limits(&self) -> (Option<u64>, Option<u64>) {
        let read = |f: &str| std::fs::read_to_string(self.dir.join(f)).ok().and_then(|t| t.trim().parse().ok());
        (read("memory.max"), read("memory.high"))
    }

    /// This slice, whose scopes from now on each get a limit of `max` bytes of their own (Memory per run, GA-277):
    /// MemoryMax in whole 4 KiB pages (`limits_for`), and no MemoryHigh, so Linux ends a process that takes the scope
    /// past it at once instead of slowing it down. The slice keeps its own limits. Scopes made before keep theirs.
    pub fn with_run_limit(&self, max: u64) -> Slice {
        Slice { run_max: Some(limits_for(max).0), ..self.clone() }
    }

    /// The limit each scope it makes gets of its own, in bytes (`with_run_limit`); None when they get none.
    pub fn run_limit(&self) -> Option<u64> {
        self.run_max
    }

    /// A Command that starts `program` in a scope of its own in this slice: `systemd-run --user --scope`, which runs it
    /// in the same process once the scope is made, so its pid, process group, priority, environment, folder and open
    /// files stay as they are, and its arguments reach it unchanged, `$` included. Add the program's arguments to it.
    pub fn command(&self, program: &OsStr) -> Command {
        self.scoped(program).0
    }

    /// `command`, and the scope it starts in. Gizai names the scope (`gizai-<16 hex digits>.scope`), so its cgroup folder
    /// is known before the program starts and still after it ended, when its pid is gone: what the program leaves
    /// running there can be ended then (`Scope::end_leftovers`). With a limit per run (`with_run_limit`) the scope gets
    /// it as its MemoryMax.
    pub fn scoped(&self, program: &OsStr) -> (Command, Scope) {
        let unit = format!("gizai-{}.scope", scope_id());
        let mut cmd = os::command(&self.systemd_run);
        cmd.args(["--user", "--scope", "--collect", "--quiet"]).arg(format!("--unit={unit}")).arg(format!("--slice={}", self.name));
        if self.keep_args {
            cmd.arg("--expand-environment=no");
        }
        if self.oom_continue {
            cmd.args(["-p", "OOMPolicy=continue"]);
        }
        if let Some(max) = self.run_max {
            cmd.arg("-p").arg(format!("MemoryMax={max}"));
        }
        // GA-369: as the slice; what the scope's program starts gets nice 10 from `os::spawn_agents_tree`
        cmd.arg("-p").arg(format!("CPUWeight={WEIGHT}")).arg("-p").arg(format!("IOWeight={WEIGHT}"));
        cmd.arg("--").arg(program);
        (cmd, Scope { dir: self.dir.join(unit) })
    }

    /// `command` for `program` (a name, found on `path`, else on Gizai's own PATH; or a path), or None when it can't be
    /// found: then it starts as before, outside the slice, and fails the usual way.
    pub fn command_for(&self, program: &OsStr, path: Option<&OsStr>) -> Option<Command> {
        self.scoped_for(program, path).map(|(cmd, _)| cmd)
    }

    /// `command_for`, and the scope it starts in (`scoped`).
    pub fn scoped_for(&self, program: &OsStr, path: Option<&OsStr>) -> Option<(Command, Scope)> {
        let own = std::env::var_os("PATH").unwrap_or_default();
        let found = os::find_in(&program.to_string_lossy(), path.unwrap_or(own.as_os_str()))?;
        Some(self.scoped(found.as_os_str()))
    }

    /// Ends whatever still runs in the slice, in any of its scopes (Gizai quitting, once its agents have ended): SIGTERM
    /// to each process, then SIGKILL to what is left `LEFTOVER_GRACE` later. Returns each process it ended, once.
    /// Gizai itself is outside the slice. Blocks until they have ended: a few seconds at most.
    pub fn end_leftovers(&self) -> Vec<Leftover> {
        end_in(&self.dir, None, "Hersir is quitting, and it still ran in Hersir's agent runs' slice")
    }

    /// CPU for agents (GA-369): the slice's CPUQuota, `cores` of this computer's cores for all agent runs together (None:
    /// no cap), at once, for the runs at work too. Err says why it doesn't hold: systemctl failed, or the slice has no
    /// cpu.max because your user's systemd doesn't hand it the cpu controller (`missing_controllers`).
    pub fn set_cpu_cap(&self, cores: Option<u32>) -> Result<(), String> {
        let quota = cores.map(|c| format!("CPUQuota={}%", u64::from(c.max(1)) * 100)).unwrap_or_else(|| "CPUQuota=".into());
        let mut cmd = os::command(&self.systemctl);
        cmd.args(["--user", "set-property", "--runtime", &self.name, &quota]);
        quick(&mut cmd).map_err(|e| format!("systemctl --user set-property {} failed: {e}", self.name))?;
        let text = std::fs::read_to_string(self.dir.join("cpu.max"))
            .map_err(|_| format!("{} has no cpu.max: your user's systemd doesn't hand it the cpu controller", self.name))?;
        match (cores, cpu_max_cores(&text)) {
            (None, None) => Ok(()),
            (Some(c), Some(got)) if (got - f64::from(c.max(1))).abs() < 0.01 => Ok(()),
            _ => Err(format!("systemd didn't give {} its CPUQuota: its cpu.max is {}", self.name, text.trim())),
        }
    }

    /// The slice's CPU cap as the kernel has it (cpu.max), in cores; None for none, or when it can't be read.
    pub fn cpu_cap(&self) -> Option<f64> {
        cpu_max_cores(&std::fs::read_to_string(self.dir.join("cpu.max")).ok()?)
    }

    /// GA-369: what agents' CPU priority, CPU cap and disk priority need that your user's systemd doesn't hand this slice:
    /// "cpu" (CPUWeight and CPUQuota) and "io" (IOWeight), from the slice's cgroup.controllers. Empty when both are
    /// there. systemd hands a slice only the controllers user@.service delegates to your user's systemd, and many
    /// distributions delegate cpu but not io (`DELEGATE_FIX` turns them on).
    pub fn missing_controllers(&self) -> Vec<&'static str> {
        let text = std::fs::read_to_string(self.dir.join("cgroup.controllers")).unwrap_or_default();
        let have: Vec<&str> = text.split_whitespace().collect();
        ["cpu", "io"].into_iter().filter(|c| !have.contains(c)).collect()
    }

    /// Tests: stops the slice, with everything still running in it, and removes the limits Gizai set on it, so a test's
    /// own slice leaves nothing behind. Never for the slice of a Gizai in use.
    #[doc(hidden)]
    pub fn remove(&self) -> Result<(), String> {
        quick(os::command(&self.systemctl).args(["--user", "stop", &self.name]))?;
        quick(os::command(&self.systemctl).args(["--user", "revert", &self.name])).map(|_| ())
    }

    /// MemoryMax and MemoryHigh, in one call, and no swap (MemorySwapMax=0): with swap the runs would go on past the limit
    /// in it (zram's compressed pages still take memory, outside the slice), instead of being held to it. And GA-369's
    /// CPUWeight and IOWeight of 20.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn set_properties(&self, max: u64) -> Result<(), String> {
        let (max, high) = limits_for(max);
        let mut cmd = os::command(&self.systemctl);
        cmd.args(["--user", "set-property", "--runtime", &self.name, &format!("MemoryMax={max}"), &format!("MemoryHigh={high}"),
                  "MemorySwapMax=0", &format!("CPUWeight={WEIGHT}"), &format!("IOWeight={WEIGHT}")]);
        quick(&mut cmd).map(|_| ()).map_err(|e| format!("systemctl --user set-property {} failed: {e}", self.name))
    }

    /// GA-369: CPUWeight and IOWeight of 20 for `gizai.slice` (`PARENT_SLICE`), which shares the CPU and the disk with
    /// your desktop's `app.slice` beside it: a weight counts only against the slice's siblings, so the slice's own
    /// weight holds its runs against another Hersir's only. The same values for every Hersir, a test's too.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn set_parent_weights(&self) -> Result<(), String> {
        let mut cmd = os::command(&self.systemctl);
        cmd.args(["--user", "set-property", "--runtime", PARENT_SLICE, &format!("CPUWeight={WEIGHT}"), &format!("IOWeight={WEIGHT}")]);
        quick(&mut cmd).map(|_| ()).map_err(|e| format!("systemctl --user set-property {PARENT_SLICE} failed: {e}"))
    }

    /// Starts `cat /proc/self/cgroup` in a scope of this slice: the cgroup it ran in, cgroup v2's `0::` line.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn probe(&self) -> Result<String, String> {
        let cat = os::find_in("cat", &std::env::var_os("PATH").unwrap_or_default()).ok_or("cat isn't installed")?;
        let out = quick(self.command(cat.as_os_str()).arg("/proc/self/cgroup"))
            .map_err(|e| format!("systemd-run --user --scope couldn't start a scope in {}: {e}", self.name))?;
        String::from_utf8_lossy(&out).lines().find_map(|l| l.strip_prefix("0::")).map(|p| p.trim().to_string())
            .ok_or_else(|| "this Linux has no unified cgroup hierarchy (cgroup v2)".to_string())
    }

    /// The kernel keeps `max` as the slice's memory.max.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn check(&self, max: u64) -> Result<(), String> {
        let file = self.dir.join("memory.max");
        let text = std::fs::read_to_string(&file)
            .map_err(|_| format!("{} has no memory.max: the memory controller is off for it", self.name))?;
        // a kernel with bigger pages than 4 KiB rounds the limit down to its own pages
        match text.trim().parse::<u64>() {
            Ok(v) if v.abs_diff(limits_for(max).0) < 64 * 1024 => Ok(()),
            _ => Err(format!("systemd didn't give {} its MemoryMax: its memory.max is {}", self.name, text.trim())),
        }
    }

    /// The cgroup folder of the scope the process `pid` runs in, once it is inside this slice.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn scope_of(&self, pid: u32) -> Option<PathBuf> {
        let at = cgroup_of(pid)?;
        (at.starts_with(&self.dir) && at != self.dir).then_some(at)
    }
}

/// A cgroup's cpu.max text ("1200000 100000": a quota and a period, in µs) as cores: 12.0; None for "max" (no cap).
pub fn cpu_max_cores(text: &str) -> Option<f64> {
    let mut words = text.split_whitespace();
    let quota: f64 = words.next()?.parse().ok()?;
    let period: f64 = words.next().unwrap_or("100000").parse().ok()?;
    (period > 0.0).then(|| quota / period)
}

/// GA-369: the one command that has your user's systemd hand its slices the cpu and io controllers, for Settings → Runs
/// to show as Run this for me when a slice lacks one (`Slice::missing_controllers`): a drop-in with a `Delegate=` line
/// for user@.service (systemd merges it with the controllers it delegates already), which needs sudo. It takes hold
/// once you log out and back in.
pub const DELEGATE_FIX: &str = "sudo sh -c 'mkdir -p /etc/systemd/system/user@.service.d && printf \"[Service]\\nDelegate=pids memory cpu io\\n\" > /etc/systemd/system/user@.service.d/hersir-delegate.conf && systemctl daemon-reload'";

/// The cgroup folder the process `pid` runs in now: cgroup v2's `0::` line in /proc/<pid>/cgroup, under /sys/fs/cgroup.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn cgroup_of(pid: u32) -> Option<PathBuf> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?;
    Some(Path::new(CGROUP_ROOT).join(text.lines().find_map(|l| l.strip_prefix("0::"))?.trim().trim_start_matches('/')))
}

/// A scope's own part of its name: 16 random hex digits, never the same twice in one Gizai.
fn scope_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mut bytes = [0u8; 8];
    if getrandom::fill(&mut bytes).is_err() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        bytes = (now ^ NEXT.fetch_add(1, Ordering::SeqCst).rotate_left(40) ^ u64::from(std::process::id())).to_be_bytes();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A process Gizai ended because it was left running in a scope of the agent runs' slice (GA-211): its pid, and its
/// name as the kernel keeps it (/proc/<pid>/comm: "chromium", "node"; at most 15 characters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    pub pid: u32,
    pub name: String,
}

/// What was ended, for a note or a log line, each process once: "1 process {by} left running: chromium (pid 12345)",
/// "2 processes {by} left running: chromium (pid 12345), node (pid 12346)".
pub fn leftovers_text(left: &[Leftover], by: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    let named: Vec<String> = left.iter().filter(|l| seen.insert(l.pid)).map(|l| format!("{} (pid {})", l.name, l.pid)).collect();
    let count = if named.len() == 1 { "1 process".to_string() } else { format!("{} processes", named.len()) };
    format!("{count} {by} left running: {}", named.join(", "))
}

/// A scope a program starts in through `Slice::scoped`: its cgroup folder, known before the program starts and kept
/// after it ended, so what the program left running in it can be ended then (GA-211).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    dir: PathBuf,
}

impl Scope {
    /// Its cgroup folder: the slice's folder and the scope's name, `gizai-<16 hex digits>.scope`. systemd removes it once
    /// nothing runs in it any more.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Ends what still runs in the scope outside the process group `group` (the program's own, which its caller ends
    /// first): what the program left behind in a group of its own, such as a browser started detached, or `setsid`.
    /// SIGTERM to each process, then SIGKILL to what is left `LEFTOVER_GRACE` later. Returns each process it ended, once,
    /// in the order it found them; none when the scope is empty or gone. Blocks until they have ended: a few seconds at
    /// most.
    pub fn end_leftovers(&self, group: Option<u32>) -> Vec<Leftover> {
        self.end_leftovers_for(group, "its run had ended, and it still ran in the run's scope")
    }

    /// `end_leftovers`, with why in Hersir's log (GA-369, `signal_log`): a run's end, a preview's, a worktree's
    /// preparation's.
    pub fn end_leftovers_for(&self, group: Option<u32>, why: &str) -> Vec<Leftover> {
        end_in(&self.dir, group, why)
    }

    /// SIGKILL to everything in the scope at once, without waiting (Gizai exiting at once, a preview that never got
    /// going).
    pub fn kill(&self) {
        self.kill_for("Hersir is exiting at once, and it still ran in an agent run's scope");
    }

    /// `kill`, with why in Hersir's log (GA-369).
    pub fn kill_for(&self, why: &str) {
        kill_in(&self.dir, why);
    }
}

/// Gizai's start, before it recovers the runs a previous Gizai left (GA-211): ends whatever that Gizai left running in
/// the slice `name` (it crashed, or was killed), as `Slice::end_leftovers` does, without setting the slice up. It is
/// looked for where your user's systemd keeps it (`user@<uid>.service/gizai.slice/gizai-runs.slice/<name>`); a slice
/// that isn't there has nothing in it. Another data folder's slice has another name, and is never touched. Nothing
/// with `HERSIR_RUNS_SLICE=off` (or `GIZAI_RUNS_SLICE=off`), and nothing outside Linux.
pub fn end_leftovers_in(name: &str) -> Vec<Leftover> {
    if crate::env::var_os("HERSIR_RUNS_SLICE").is_some_and(|v| v == "off") {
        return vec![];
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: getuid only reads.
        let uid = unsafe { libc::getuid() };
        let dir = Path::new(CGROUP_ROOT).join(format!("user.slice/user-{uid}.slice/user@{uid}.service/gizai.slice/gizai-runs.slice")).join(name);
        if !dir.join("cgroup.procs").is_file() {
            return vec![];
        }
        end_in(&dir, None, "a previous Hersir left it running in its agent runs' slice (it crashed or was killed)")
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = name;
        vec![]
    }
}

/// Whether Gizai may end processes in the cgroup folder `dir`: a slice of agent runs (`gizai-runs-<8 hex digits>.slice`)
/// under /sys/fs/cgroup, or a cgroup inside one, that the process asking doesn't run in itself. Anything else (an empty
/// path, a parent of the slice) never is. Gizai always runs outside its own slice; a test runs in the slice of the Gizai
/// whose agent runs it, so a test that named that slice by mistake would end nothing there.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn may_end_in(dir: &Path) -> bool {
    let runs_slice = dir.starts_with(CGROUP_ROOT) && dir.components().any(|c| {
        c.as_os_str().to_str().and_then(|s| s.strip_prefix("gizai-runs-")?.strip_suffix(".slice"))
            .is_some_and(|hex| hex.len() == 8 && hex.chars().all(|ch| ch.is_ascii_hexdigit()))
    });
    runs_slice && !cgroup_of(std::process::id()).is_some_and(|own| own.starts_with(dir))
}

/// `Scope::end_leftovers` and `Slice::end_leftovers`: in the cgroup folder `dir` and the cgroups below it, every process
/// that still runs outside the process group `group` gets SIGTERM (one started meanwhile too), with its name read
/// first; after `LEFTOVER_GRACE` what is left gets SIGKILL (`kill_in`), and then it waits (at most a second) until they
/// have gone. A pid is signalled only while /proc says it still runs in `dir`, so a pid that went to another process
/// meanwhile is never hit. Never pid 0 or 1, nor Gizai itself.
#[cfg(target_os = "linux")]
fn end_in(dir: &Path, group: Option<u32>, why: &str) -> Vec<Leftover> {
    if !may_end_in(dir) {
        return vec![];
    }
    let left = || -> Vec<u32> { running_in(dir).into_iter().filter(|&(_, g)| Some(g) != group).map(|(pid, _)| pid).collect() };
    let mut ended: Vec<Leftover> = vec![];
    // named once, while it still runs in `dir`
    let note = |ended: &mut Vec<Leftover>, pid: u32| -> bool {
        if ended.iter().any(|l| l.pid == pid) || !still_in(pid, dir) {
            return false;
        }
        ended.push(Leftover { pid, name: os::process_name(pid).unwrap_or_else(|| "unnamed".into()) });
        true
    };
    let until = Instant::now() + LEFTOVER_GRACE;
    loop {
        let now = left();
        if now.is_empty() {
            return ended;
        }
        if Instant::now() >= until {
            break;
        }
        for pid in now {
            if note(&mut ended, pid) {
                os::send_signal(pid, false, libc::SIGTERM, why);
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // what is left ignored SIGTERM (or started just now): SIGKILL
    for pid in left() {
        note(&mut ended, pid);
    }
    kill_in(dir, &format!("{why}; it was still there {} s after SIGTERM", LEFTOVER_GRACE.as_secs()));
    let gone = Instant::now() + Duration::from_secs(1);
    while !left().is_empty() && Instant::now() < gone {
        std::thread::sleep(Duration::from_millis(20));
    }
    ended
}

#[cfg(not(target_os = "linux"))]
fn end_in(dir: &Path, group: Option<u32>, why: &str) -> Vec<Leftover> {
    let _ = (dir, group, why);
    vec![]
}

/// SIGKILL to everything in the cgroup folder `dir` and the cgroups below it, at once: its `cgroup.kill` (Linux 5.14 and
/// newer), which no process in it can escape by starting another; else to each process in it. Hersir's log names each
/// process that still ran there, with `why` (GA-369).
#[cfg(target_os = "linux")]
fn kill_in(dir: &Path, why: &str) {
    if !may_end_in(dir) {
        return;
    }
    let there: Vec<crate::signal_log::About> = running_in(dir).into_iter().map(|(pid, _)| crate::signal_log::about(pid)).collect();
    if std::fs::write(dir.join("cgroup.kill"), "1").is_ok() {
        for a in &there {
            crate::signal_log::record(a, false, "SIGKILL (cgroup.kill)", why);
        }
        return;
    }
    for (pid, _) in running_in(dir) {
        if still_in(pid, dir) {
            os::send_signal(pid, false, libc::SIGKILL, why);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn kill_in(dir: &Path, why: &str) {
    let _ = (dir, why);
}

/// The processes that still run (a zombie has ended) in the cgroup folder `dir` and the cgroups below it, each with its
/// process group: from their cgroup.procs and /proc/<pid>/stat. Never pid 0 or 1, nor Gizai itself.
#[cfg(target_os = "linux")]
fn running_in(dir: &Path) -> Vec<(u32, u32)> {
    let me = std::process::id();
    let (mut out, mut folders) = (vec![], vec![dir.to_path_buf()]);
    while let Some(folder) = folders.pop() {
        let procs = std::fs::read_to_string(folder.join("cgroup.procs")).unwrap_or_default();
        for pid in procs.lines().filter_map(|l| l.trim().parse::<u32>().ok()).filter(|&p| p > 1 && p != me) {
            if let Some(group) = live_group(pid) {
                out.push((pid, group));
            }
        }
        let below = std::fs::read_dir(&folder).into_iter().flatten().flatten();
        folders.extend(below.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()));
    }
    out
}

/// The process group of `pid` while it runs: from /proc/<pid>/stat, None for a zombie or a process that is gone.
#[cfg(target_os = "linux")]
fn live_group(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // after "pid (comm) " come: state, ppid, pgrp, …
    let fields: Vec<&str> = stat[stat.rfind(')')? + 1..].split_whitespace().collect();
    if matches!(*fields.first()?, "Z" | "X") {
        return None;
    }
    fields.get(2)?.parse().ok()
}

/// Whether `pid` still runs in the cgroup folder `dir` or one below it, read just before it is signalled.
#[cfg(target_os = "linux")]
fn still_in(pid: u32, dir: &Path) -> bool {
    cgroup_of(pid).is_some_and(|at| at.starts_with(dir))
}

/// The slice `name`'s cgroup folder, from the cgroup of a scope in it ("/user.slice/…/gizai-runs-1a2b3c4d.slice/gizai-…").
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn slice_dir(cgroup: &str, name: &str) -> Option<PathBuf> {
    let at = cgroup.find(&format!("/{name}/"))?;
    Some(Path::new(CGROUP_ROOT).join(cgroup[..at + 1 + name.len()].trim_start_matches('/')))
}

/// Runs `cmd` (systemctl, a slice's first scope) without input, within `QUICK`: what it printed, or why it failed (the
/// last line it wrote to stderr).
fn quick(cmd: &mut Command) -> Result<Vec<u8>, String> {
    use std::io::Read;
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let until = Instant::now() + QUICK;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                os::kill_child(&mut child, "systemctl or systemd-run didn't answer in time");
                let _ = child.wait();
                return Err(format!("it didn't answer within {} seconds", QUICK.as_secs()));
            }
        }
    };
    let (mut out, mut err) = (vec![], String::new());
    if let Some(mut o) = child.stdout.take() {
        let _ = o.read_to_end(&mut out);
    }
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    if status.success() {
        return Ok(out);
    }
    let said = err.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default().to_string();
    Err(if said.is_empty() { format!("it ended with {status}") } else { said })
}

/// A rise of the `oom_kill` count in a scope's memory.events (`OomWatch`): how many processes Linux ended in the scope
/// so far, and whether the scope's own limit ended the ones just ended (Memory per run, GA-277) rather than the slice's,
/// the limit of all runs together. The kernel counts an `oom` in the cgroup whose limit was reached (and in those above
/// it), never in the cgroups below it: so it was the scope's own limit when the scope's `oom` count went up since the
/// rise before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OomKill {
    pub count: u64,
    pub own_limit: bool,
}

/// Watches the scope a process started in through `Slice::command` for processes Linux ended at a memory limit, the
/// slice's or the scope's own: the `oom_kill` count in the scope's memory.events, which the kernel raises for each
/// process it ends there. `on_kill` hears each rise with the count so far, as it happens (inotify; a look every 100 ms
/// without it). Elsewhere it watches nothing.
pub struct OomWatch {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<u64>>,
}

impl OomWatch {
    /// Watches the scope of `pid`, a process just started with `slice`'s `command`.
    pub fn start(slice: &Slice, pid: u32, mut on_kill: impl FnMut(u64) + Send + 'static) -> OomWatch {
        OomWatch::start_by_limit(slice, pid, move |k| on_kill(k.count))
    }

    /// `start`, where `on_kill` also hears which limit ended the process (`OomKill::own_limit`, GA-277).
    pub fn start_by_limit(slice: &Slice, pid: u32, on_kill: impl FnMut(OomKill) + Send + 'static) -> OomWatch {
        let stop = Arc::new(AtomicBool::new(false));
        #[cfg(target_os = "linux")]
        let thread = {
            let (slice, stopped) = (slice.clone(), stop.clone());
            std::thread::Builder::new().name("hersir-oom-watch".into()).spawn(move || watch(&slice, pid, &stopped, on_kill)).ok()
        };
        #[cfg(not(target_os = "linux"))]
        let thread = {
            let _ = (slice, pid, on_kill);
            None
        };
        OomWatch { stop, thread }
    }

    /// Stops watching after a last look, and returns how many processes Linux ended in the scope (0 when it never
    /// found the scope). Blocks for at most 100 ms.
    pub fn finish(mut self) -> u64 {
        self.stop.store(true, Ordering::SeqCst);
        self.thread.take().and_then(|t| t.join().ok()).unwrap_or(0)
    }
}

impl Drop for OomWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// The watch's thread: finds the scope of `pid` (systemd-run moves it there before the program runs; at most 10 s),
/// then reads its memory.events whenever it changes, until `stop` or until the scope is gone.
#[cfg(target_os = "linux")]
fn watch(slice: &Slice, pid: u32, stop: &AtomicBool, mut on_kill: impl FnMut(OomKill)) -> u64 {
    let until = Instant::now() + Duration::from_secs(10);
    let scope = loop {
        if let Some(s) = slice.scope_of(pid) {
            break s;
        }
        if stop.load(Ordering::SeqCst) || Instant::now() > until || !Path::new(&format!("/proc/{pid}")).exists() {
            return 0;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let events = scope.join("memory.events");
    let changes = Inotify::watch(&events);
    // the kills so far, and the scope's `oom` count at the last of them: a new scope starts at 0
    let (mut seen, mut ooms) = (0, 0);
    loop {
        let last = stop.load(Ordering::SeqCst);
        let counts = std::fs::read_to_string(&events).ok().and_then(|t| Some((stat_value(&t, "oom_kill")?, stat_value(&t, "oom").unwrap_or(0))));
        match counts {
            Some((n, oom)) if n > seen => {
                seen = n;
                // the kernel counts the `oom` before it ends the process, so a read that shows the kill shows it too
                let own_limit = oom > ooms;
                ooms = oom;
                on_kill(OomKill { count: n, own_limit });
            }
            Some(_) => {}
            // the scope is gone: everything in it has ended
            None => break,
        }
        if last {
            break;
        }
        match &changes {
            Some(c) => c.wait(Duration::from_millis(100)),
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    seen
}

/// Linux: an inotify watch on one file. The kernel raises IN_MODIFY on a cgroup's memory.events when a count in it
/// changes.
#[cfg(target_os = "linux")]
struct Inotify(libc::c_int);

#[cfg(target_os = "linux")]
impl Inotify {
    fn watch(file: &Path) -> Option<Inotify> {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(file.as_os_str().as_bytes()).ok()?;
        // SAFETY: plain syscalls with a NUL-terminated path; the descriptor belongs to the Inotify, which closes it.
        unsafe {
            let fd = libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK);
            if fd < 0 {
                return None;
            }
            let me = Inotify(fd);
            (libc::inotify_add_watch(fd, path.as_ptr(), libc::IN_MODIFY) >= 0).then_some(me)
        }
    }

    /// Waits until the file changes or `timeout` passes, and takes the events.
    fn wait(&self, timeout: Duration) {
        let mut fds = libc::pollfd { fd: self.0, events: libc::POLLIN, revents: 0 };
        let mut buf = [0u8; 1024];
        // SAFETY: poll and read on the Inotify's own descriptor, with buffers of the sizes given.
        unsafe {
            if libc::poll(&mut fds, 1, timeout.as_millis() as libc::c_int) > 0 {
                while libc::read(self.0, buf.as_mut_ptr().cast(), buf.len()) > 0 {}
            }
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for Inotify {
    fn drop(&mut self) {
        // SAFETY: the descriptor is the Inotify's own and is closed once.
        unsafe {
            libc::close(self.0);
        }
    }
}

/// What the start check reads, in bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reading {
    /// What the agent runs use together: on Linux with the slice its memory.stat `anon`; None where Gizai can't tell.
    pub used: Option<u64>,
    /// What the computer has free (`available`).
    pub available: Option<u64>,
}

/// A Gizai's memory limit for its agent runs, the limit each run gets of its own (Memory per run, GA-277), and the slice
/// that enforces them (Linux). Nothing is enforced or read until `enable`, which Gizai's start does: a test's Gizai keeps
/// its processes outside systemd, and its runs don't wait for memory, unless the test enables it (or fakes a reading).
///
/// Only `slice` waits while the slice is being set up (so no process starts outside it meanwhile); the limit, whether it
/// is enforced and the readings never do, so Settings and the start check stay quick.
#[derive(Default)]
pub struct RunsMemory {
    /// The slice's name, from `enable`.
    name: Mutex<Option<String>>,
    /// The limit in bytes, from `enable` and `set_limit`; 0 until enabled.
    limit: AtomicU64,
    /// Memory per run in bytes (GA-277), from `set_run_limit`; 0 for none. A scope gets at most `limit`.
    run_limit: AtomicU64,
    /// What setting the slice up gave, once tried: the slice, or why there is none. Held while it is set up.
    made: Mutex<Option<Result<Slice, String>>>,
    /// Whether `made` holds a slice.
    enforced: AtomicBool,
    /// Tests: readings that stand in for the real ones.
    fake: Mutex<Option<Reading>>,
    /// CPU for agents (GA-369) in whole cores, from `set_cpu_cores`; 0 until then.
    cpu_cores: AtomicU32,
    /// Tests: a CPU reading that stands in for the real one (`fake_cpu_reading`).
    fake_cpu: Mutex<Option<crate::run_cpu::Reading>>,
    /// Whether the start check reads this computer's CPU (`watch_cpu`): Hersir's own start only, never a test's, also
    /// one that enables the slice.
    watch_cpu: AtomicBool,
}

impl RunsMemory {
    /// From now on, the processes `slice` hands out start in the slice `name`, with a limit of `limit` bytes, and the
    /// start check reads the memory. The slice is set up at the first `slice` call.
    pub fn enable(&self, name: &str, limit: u64) {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        *self.name.lock().unwrap_or_else(|e| e.into_inner()) = Some(name.to_string());
        self.limit.store(limit, Ordering::SeqCst);
        self.enforced.store(false, Ordering::SeqCst);
        *made = None;
    }

    /// The slice to start agent processes in, set up at the first call after `enable` (Linux: systemctl and a first
    /// scope, well under a second), with the limit per run each scope gets now (`run_limit`). None when it isn't
    /// enabled, or can't be made: then they start as before, and Gizai logged why, once.
    pub fn slice(&self) -> Option<Slice> {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        let name = self.name.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if made.is_none()
            && let Some(name) = name
        {
            let limit = self.limit.load(Ordering::SeqCst);
            let set_up = Slice::set_up(&name, limit);
            match &set_up {
                Ok(slice) => {
                    eprintln!("hersir: agent runs start in {} ({}), with a memory limit of {:.1} GB together",
                              slice.name(), slice.dir().display(), limit as f64 / GB as f64);
                    self.cap_cpu_of(slice);
                }
                Err(why) => eprintln!("hersir: agent runs start without a memory limit: {why}. Hersir only waits for free memory \
                                       before it starts a run (Settings → Runs → Memory for agent runs)."),
            }
            self.enforced.store(set_up.is_ok(), Ordering::SeqCst);
            *made = Some(set_up);
        }
        made.as_ref()?.as_ref().ok().map(|s| self.per_run(s))
    }

    /// GA-369: CPU for agents as the new slice's CPUQuota, and in Hersir's log what holds the agents now: their CPU
    /// weight, their cap, and what your user's systemd doesn't hand the slice.
    fn cap_cpu_of(&self, slice: &Slice) {
        let cap = self.cpu_cap();
        let held = match slice.set_cpu_cap(cap) {
            Ok(()) => match cap {
                Some(c) => format!("at most {c} of this computer's {} cores", crate::run_cpu::cores()),
                None => "no CPU cap".to_string(),
            },
            Err(e) => format!("no CPU cap ({e})"),
        };
        eprintln!("hersir: agent runs get CPU weight {WEIGHT} and nice {}, with {held}", os::LOW_NICE);
        let missing = slice.missing_controllers();
        if !missing.is_empty() {
            eprintln!("hersir: your user's systemd doesn't hand {} the {} controller, so agent runs get no {}. \
                       Settings → Runs → CPU for agents has the command that turns it on.",
                      slice.name(), missing.join(" and "),
                      missing.iter().map(|c| if *c == "io" { "disk priority" } else { "CPU weight and cap" }).collect::<Vec<_>>().join(" and "));
        }
    }

    /// `slice` with the limit per run that a scope starting now gets, when there is one.
    fn per_run(&self, slice: &Slice) -> Slice {
        match self.run_limit() {
            Some(max) => slice.with_run_limit(max),
            None => slice.clone(),
        }
    }

    /// The slice, once `slice` has set it up. Never sets it up, and waits at most a moment for a set-up under way (Gizai
    /// quitting: nothing has started in a slice that isn't set up yet).
    pub fn made(&self) -> Option<Slice> {
        use std::sync::TryLockError;
        let until = Instant::now() + Duration::from_millis(200);
        let made = loop {
            match self.made.try_lock() {
                Ok(m) => break m,
                Err(TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(TryLockError::WouldBlock) if Instant::now() < until => std::thread::sleep(Duration::from_millis(5)),
                Err(TryLockError::WouldBlock) => return None,
            }
        };
        made.as_ref()?.as_ref().ok().map(|s| self.per_run(s))
    }

    /// Whether the limit is enforced now: the slice is set up.
    pub fn enforced(&self) -> bool {
        self.enforced.load(Ordering::SeqCst)
    }

    /// The limit in bytes, once enabled.
    pub fn limit(&self) -> Option<u64> {
        Some(self.limit.load(Ordering::SeqCst)).filter(|l| *l > 0)
    }

    /// Memory per run (GA-277): from now on each process `slice` hands out starts in a scope with a limit of `limit`
    /// bytes of its own, or of the slice's limit when that is lower (`run_limit`), also after it is lowered later. Scopes
    /// that already run keep theirs.
    pub fn set_run_limit(&self, limit: u64) {
        self.run_limit.store(limit, Ordering::SeqCst);
    }

    /// The limit of its own a scope that starts now gets, in bytes: Memory per run, never more than the slice's limit.
    /// None until both are given (`set_run_limit`, `enable`).
    pub fn run_limit(&self) -> Option<u64> {
        let run = self.run_limit.load(Ordering::SeqCst);
        Some(run.min(self.limit()?)).filter(|r| *r > 0)
    }

    /// A new limit of `limit` bytes. A slice that is set up gets it at once, MemoryMax and MemoryHigh together (after a
    /// set-up that is under way, which used the old one).
    pub fn set_limit(&self, limit: u64) -> Result<(), String> {
        if self.limit().is_none() {
            return Ok(());
        }
        self.limit.store(limit, Ordering::SeqCst);
        match self.made.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            Some(Ok(slice)) => slice.set_limit(limit),
            _ => Ok(()),
        }
    }

    /// The start check's readings now: what the runs in the slice use (once it is set up) and what the computer has
    /// free. Nothing until `enable` (or `fake_reading`), so a test's runs never wait for the test machine's memory.
    pub fn reading(&self) -> Reading {
        if let Some(f) = *self.fake.lock().unwrap_or_else(|e| e.into_inner()) {
            return f;
        }
        if self.limit().is_none() {
            return Reading::default();
        }
        // while the slice is being set up, there is nothing in it yet
        let slice = self.made.try_lock().ok().and_then(|m| m.as_ref()?.as_ref().ok().cloned());
        Reading { used: slice.and_then(|s| s.used()), available: available() }
    }

    /// Tests: readings that stand in for the real ones; None goes back to the real ones.
    #[doc(hidden)]
    pub fn fake_reading(&self, reading: Option<Reading>) {
        *self.fake.lock().unwrap_or_else(|e| e.into_inner()) = reading;
    }

    /// CPU for agents (GA-369): from now on agents' work may use at most `cores` of this computer's cores together; all
    /// of them (or 0) for no cap. On Linux, once the slice is set up, its CPUQuota changes at once, for the runs at work
    /// too (after a set-up under way, which then uses it); a slice set up later gets it. On Windows it is the CPU rate
    /// cap of the job all agents' jobs are in (`os::set_agents_cpu`). macOS has no cap. Err says why it doesn't hold
    /// now; the setting stays.
    pub fn set_cpu_cores(&self, cores: u32) -> Result<(), String> {
        self.cpu_cores.store(cores, Ordering::SeqCst);
        let cap = self.cpu_cap();
        os::set_agents_cpu(cap)?;
        match self.made.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            Some(Ok(slice)) => slice.set_cpu_cap(cap),
            _ => Ok(()),
        }
    }

    /// CPU for agents in cores, as `set_cpu_cores` last gave it; None before.
    pub fn cpu_cores(&self) -> Option<u32> {
        Some(self.cpu_cores.load(Ordering::SeqCst)).filter(|c| *c > 0)
    }

    /// The cap `cpu_cores` makes: None when it is all of this computer's cores, or none was given.
    fn cpu_cap(&self) -> Option<u32> {
        self.cpu_cores().filter(|&c| c < crate::run_cpu::cores())
    }

    /// GA-369: the controllers the slice lacks for agents' CPU weight and cap (cpu) and disk priority (io), once it is set
    /// up (`Slice::missing_controllers`); none without a slice. Never waits for a set-up under way.
    pub fn missing_controllers(&self) -> Vec<&'static str> {
        self.made().map(|s| s.missing_controllers()).unwrap_or_default()
    }

    /// From now on the start check reads this computer's CPU (GA-369): Hersir's own start, outside a headless test run.
    pub fn watch_cpu(&self) {
        self.watch_cpu.store(true, Ordering::SeqCst);
    }

    /// The start check's CPU reading now (GA-369, `run_cpu::reading`): nothing until `watch_cpu` (or
    /// `fake_cpu_reading`), so a test's runs never wait for the test machine's CPU, also with the slice enabled.
    pub fn cpu_reading(&self) -> Option<crate::run_cpu::Reading> {
        if let Some(f) = *self.fake_cpu.lock().unwrap_or_else(|e| e.into_inner()) {
            return Some(f);
        }
        if !self.watch_cpu.load(Ordering::SeqCst) {
            return None;
        }
        crate::run_cpu::reading()
    }

    /// Tests: a CPU reading that stands in for the real one; None goes back to the real one.
    #[doc(hidden)]
    pub fn fake_cpu_reading(&self, reading: Option<crate::run_cpu::Reading>) {
        *self.fake_cpu.lock().unwrap_or_else(|e| e.into_inner()) = reading;
    }
}
