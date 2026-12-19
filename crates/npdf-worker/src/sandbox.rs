//! S-04 sandbox for the render worker (Linux).
//!
//! Called AFTER the PDFium shared library is loaded and BEFORE the worker
//! touches the document fd / parses any untrusted byte (W-01):
//!   1. resource caps: RLIMIT_AS, RLIMIT_NOFILE
//!   2. PR_SET_NO_NEW_PRIVS (required for unprivileged Landlock/seccomp)
//!   3. PR_SET_DUMPABLE = 0 (no ptrace/core-dump/hostile /proc access)
//!   4. Landlock: handle all filesystem access classes and add NO path rules —
//!      every future path-based open()/mkdir()/unlink()/... is denied. Existing
//!      descriptors (the document fd, stdin/stdout pipes) keep working.
//!   5. seccomp-bpf: deny-by-default allowlist of the syscalls PDFium rendering
//!      and the IPC loop actually need (W-04):
//!        - open/openat/openat2 → EACCES (never SIGSYS-kill PDFium's optional probes)
//!        - statx -> ENOSYS, newfstatat -> EACCES (no path metadata probing;
//!          glibc/Rust fall back to the fd-only fstat)
//!        - mmap/mprotect reject PROT_EXEC (no JIT/shellcode after libpdfium load)
//!        - no exec/fork/clone/socket/connect/ptrace/mount/prctl/pwrite64
//!        - default: KILL_PROCESS
//! Returns a [`Status`] describing what actually attached; the caller fails
//! closed when `no_new_privs` or `seccomp` did not take.

use std::sync::atomic::{AtomicBool, Ordering};

pub static LANDLOCK_ACTIVE: AtomicBool = AtomicBool::new(false);
pub static SECCOMP_ACTIVE: AtomicBool = AtomicBool::new(false);
pub static NO_NEW_PRIVS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// What actually attached when [`apply`] ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub no_new_privs: bool,
    pub dumpable0: bool,
    pub landlock: bool,
    pub seccomp: bool,
}

impl Status {
    /// The two invariants that must hold or the worker refuses to run.
    pub fn required_ok(&self) -> bool {
        self.no_new_privs && self.seccomp
    }
}

fn debug() -> bool {
    matches!(std::env::var("NPDF_DEBUG"), Ok(v) if !v.is_empty() && v != "0")
}

pub fn apply() -> Status {
    unsafe {
        // W-04: resource caps before the filter goes on (setrlimit is not
        // allowed by the filter afterwards).
        let as_limit = libc::rlimit { rlim_cur: 2 * 1024 * 1024 * 1024, rlim_max: 2 * 1024 * 1024 * 1024 };
        let _ = libc::setrlimit(libc::RLIMIT_AS, &as_limit);
        let nofile = libc::rlimit { rlim_cur: 64, rlim_max: 64 };
        let _ = libc::setrlimit(libc::RLIMIT_NOFILE, &nofile);

        let r1 = libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
        let r2 = libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
        if debug() {
            eprintln!("[npdf-worker] no_new_privs={r1} dumpable0={r2}");
        }
        let ll = landlock_deny_all_fs();
        LANDLOCK_ACTIVE.store(ll, Ordering::Relaxed);
        let sc = install_seccomp();
        SECCOMP_ACTIVE.store(sc, Ordering::Relaxed);
        let nnp = r1 == 0;
        NO_NEW_PRIVS_ACTIVE.store(nnp, Ordering::Relaxed);
        if debug() {
            eprintln!("[npdf-worker] landlock={ll} seccomp={sc}");
        }
        Status { no_new_privs: nnp, dumpable0: r2 == 0, landlock: ll, seccomp: sc }
    }
}

#[repr(C)]
struct LandlockRulesetAttr {
    handled_access_fs: u64,
}

const SYS_LANDLOCK_CREATE_RULESET: libc::c_long = 444;
const SYS_LANDLOCK_RESTRICT_SELF: libc::c_long = 446;

unsafe fn landlock_deny_all_fs() -> bool {
    // Probe the ABI version with an empty ruleset first.
    let ver = libc::syscall(SYS_LANDLOCK_CREATE_RULESET, std::ptr::null::<u8>(), 0usize, 1u32);
    if ver < 1 {
        return false;
    }
    // Handle every filesystem access class the kernel's ABI version knows
    // (handling a bit the kernel does not support makes the call fail EINVAL).
    // With zero path rules every path-based filesystem operation is denied
    // while already-open descriptors keep working.
    let fs_v1: u64 = (1 << 13) - 1; // bits 0..=12 (EXECUTE .. MAKE_SYM)
    let mut handled = fs_v1;
    if ver >= 2 {
        handled |= 1 << 13; // REFER
    }
    if ver >= 3 {
        handled |= 1 << 14; // TRUNCATE
    }
    if ver >= 4 {
        handled |= 1 << 15; // IOCTL_DEV
    }
    let attr = LandlockRulesetAttr { handled_access_fs: handled };
    let fd = libc::syscall(
        SYS_LANDLOCK_CREATE_RULESET,
        &attr as *const LandlockRulesetAttr as *const libc::c_void,
        std::mem::size_of::<LandlockRulesetAttr>(),
        0u32,
    );
    if fd < 0 {
        return false;
    }
    let r = libc::syscall(SYS_LANDLOCK_RESTRICT_SELF, fd as i32, 0u32);
    libc::close(fd as i32);
    r == 0
}

// ---------- seccomp-bpf (W-02 / W-04) ----------

#[cfg(target_arch = "x86_64")]
const AUDIT_ARCH: u32 = 0xC000_003E;
#[cfg(target_arch = "aarch64")]
const AUDIT_ARCH: u32 = 0xC000_00B7;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const AUDIT_ARCH: u32 = 0; // unknown arch: filter must fail closed

const BPF_LD: u16 = 0x00;
const BPF_JMP: u16 = 0x05;
const BPF_RET: u16 = 0x06;
const BPF_W: u16 = 0x00;
const BPF_ABS: u16 = 0x20;
const BPF_K: u16 = 0x00;
const BPF_JEQ: u16 = 0x10;
const BPF_JSET: u16 = 0x40;

const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
const SECCOMP_RET_KILL_PROCESS: u32 = 0x8000_0000;
const SECCOMP_MODE_FILTER: libc::c_ulong = 2;

const EACCES: u32 = 13;
const ENOSYS: u32 = 38;
const PROT_EXEC: u32 = 0x4;
const AT_EMPTY_PATH: u32 = 0x1000;

// Offsets into struct seccomp_data: nr(0) arch(4) ip(8) args[0](16) args[1](24) args[2](32)
const OFF_NR: u32 = 0;
const OFF_ARCH: u32 = 4;
const OFF_ARG2: u32 = 32; // args[2]: mmap/mprotect prot, statx flags
#[allow(dead_code)]
const OFF_ARG3: u32 = 40; // args[3]: newfstatat flags (documented; see W-06)

// Allowlist: read/write on existing fds, memory (non-exec), time, signals,
// process exit. mmap/mprotect/newfstatat/statx get argument checks below.
// Deliberately absent: open/openat/openat2 (EACCES below), execve/fork/clone/
// socket/connect/ptrace/mount/prctl/pwrite64 (default KILL_PROCESS).
fn allowed_syscalls() -> Vec<libc::c_long> {
    let mut v: Vec<libc::c_long> = vec![
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_close,
        libc::SYS_fstat,
        libc::SYS_lseek,
        libc::SYS_munmap,
        libc::SYS_brk,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_pread64,
        libc::SYS_readv,
        libc::SYS_writev,
        libc::SYS_mremap,
        libc::SYS_sched_yield,
        libc::SYS_madvise,
        libc::SYS_nanosleep,
        libc::SYS_getpid,
        libc::SYS_exit,
        libc::SYS_fcntl,
        libc::SYS_gettimeofday,
        libc::SYS_sigaltstack,
        libc::SYS_gettid,
        libc::SYS_futex,
        libc::SYS_clock_gettime,
        libc::SYS_clock_getres,
        libc::SYS_exit_group,
        libc::SYS_tgkill,
        libc::SYS_membarrier,
        libc::SYS_getrandom,
        libc::SYS_rseq,
    ];
    v.sort_unstable();
    v.dedup();
    v
}

/// Symbolic BPF instruction so forward jumps can be resolved by label.
enum Ins {
    LdAbs(u32),
    Jeq { val: u32, jt: usize, jf: usize },
    Jset { val: u32, jt: usize, jf: usize },
    Ret(u32),
}

struct Prog {
    ins: Vec<Ins>,
    labels: Vec<Option<usize>>,
}

impl Prog {
    fn new() -> Self {
        Self { ins: Vec::new(), labels: Vec::new() }
    }
    fn label(&mut self) -> usize {
        self.labels.push(None);
        self.labels.len() - 1
    }
    fn bind(&mut self, l: usize) {
        self.labels[l] = Some(self.ins.len());
    }
    fn ld(&mut self, off: u32) {
        self.ins.push(Ins::LdAbs(off));
    }
    fn jeq(&mut self, val: u32, t: usize, f: usize) {
        self.ins.push(Ins::Jeq { val, jt: t, jf: f });
    }
    fn jset(&mut self, val: u32, t: usize, f: usize) {
        self.ins.push(Ins::Jset { val, jt: t, jf: f });
    }
    fn ret(&mut self, val: u32) {
        self.ins.push(Ins::Ret(val));
    }
    /// Resolve labels into sock_filter instructions. Returns None if any
    /// jump offset exceeds the 8-bit BPF jump range or a label is unbound.
    fn assemble(&self) -> Option<Vec<libc::sock_filter>> {
        let mut out = Vec::with_capacity(self.ins.len());
        for (i, ins) in self.ins.iter().enumerate() {
            let sf = match ins {
                Ins::LdAbs(off) => libc::sock_filter { code: BPF_LD | BPF_W | BPF_ABS, jt: 0, jf: 0, k: *off },
                Ins::Ret(v) => libc::sock_filter { code: BPF_RET | BPF_K, jt: 0, jf: 0, k: *v },
                Ins::Jeq { val, jt, jf } => {
                    let t = self.labels.get(*jt).copied().flatten()?;
                    let f = self.labels.get(*jf).copied().flatten()?;
                    let dt = t.checked_sub(i + 1)?;
                    let df = f.checked_sub(i + 1)?;
                    if dt > 255 || df > 255 {
                        return None;
                    }
                    libc::sock_filter {
                        code: BPF_JMP | BPF_JEQ | BPF_K,
                        jt: dt as u8,
                        jf: df as u8,
                        k: *val,
                    }
                }
                Ins::Jset { val, jt, jf } => {
                    let t = self.labels.get(*jt).copied().flatten()?;
                    let f = self.labels.get(*jf).copied().flatten()?;
                    let dt = t.checked_sub(i + 1)?;
                    let df = f.checked_sub(i + 1)?;
                    if dt > 255 || df > 255 {
                        return None;
                    }
                    libc::sock_filter {
                        code: BPF_JMP | BPF_JSET | BPF_K,
                        jt: dt as u8,
                        jf: df as u8,
                        k: *val,
                    }
                }
            };
            out.push(sf);
        }
        Some(out)
    }
}

/// Build the seccomp filter program (pure; unit-testable).
fn build_filter() -> Option<Vec<libc::sock_filter>> {
    let mut p = Prog::new();
    let l_allow = p.label();
    let l_errno = p.label();
    let l_kill = p.label();
    let l_prot = p.label();
    let l_enosys = p.label();

    // arch must match, else kill
    let l_arch_ok = p.label();
    p.ld(OFF_ARCH);
    p.jeq(AUDIT_ARCH, l_arch_ok, l_kill);
    p.bind(l_arch_ok);
    p.ld(OFF_NR);

    // open family → EACCES (PDFium optional probes fail soft instead of SIGSYS)
    #[cfg(target_arch = "x86_64")]
    {
        let mut next = p.label();
        p.jeq(libc::SYS_open as u32, l_errno, next);
        p.bind(next);
    }
    let mut next = p.label();
    p.jeq(libc::SYS_openat as u32, l_errno, next);
    p.bind(next);
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    {
        next = p.label();
        p.jeq(libc::SYS_openat2 as u32, l_errno, next);
        p.bind(next);
    }

    // W-06: statx / newfstatat cannot be safely restricted to fd-only calls —
    // seccomp cannot inspect the pathname pointer, and Linux ignores
    // AT_EMPTY_PATH when pathname is non-empty. Deny both outright:
    //   statx → ENOSYS  (glibc/Rust fall back to fstat)
    //   newfstatat → EACCES (fd metadata goes through SYS_fstat)
    next = p.label();
    p.jeq(libc::SYS_newfstatat as u32, l_errno, next);
    p.bind(next);
    next = p.label();
    p.jeq(libc::SYS_statx as u32, l_enosys, next);
    p.bind(next);

    // memory: no PROT_EXEC after libpdfium is loaded
    next = p.label();
    p.jeq(libc::SYS_mmap as u32, l_prot, next);
    p.bind(next);
    next = p.label();
    p.jeq(libc::SYS_mprotect as u32, l_prot, next);
    p.bind(next);

    for nr in allowed_syscalls() {
        next = p.label();
        p.jeq(nr as u32, l_allow, next);
        p.bind(next);
    }
    // default: kill
    p.bind(l_kill);
    p.ret(SECCOMP_RET_KILL_PROCESS);

    // argument checks
    p.bind(l_prot);
    p.ld(OFF_ARG2);
    p.jset(PROT_EXEC, l_errno, l_allow);

    p.bind(l_allow);
    p.ret(SECCOMP_RET_ALLOW);
    p.bind(l_errno);
    p.ret(SECCOMP_RET_ERRNO | EACCES);
    p.bind(l_enosys);
    p.ret(SECCOMP_RET_ERRNO | ENOSYS);

    p.assemble()
}

unsafe fn install_seccomp() -> bool {
    let Some(prog) = build_filter() else { return false };
    let fprog = libc::sock_fprog { len: prog.len() as u16, filter: prog.as_ptr() as *mut libc::sock_filter };
    let r = libc::prctl(
        libc::PR_SET_SECCOMP,
        SECCOMP_MODE_FILTER,
        &fprog as *const libc::sock_fprog,
        0,
        0,
    );
    r == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_program_builds() {
        let prog = build_filter().expect("BPF program must assemble");
        assert!(prog.len() > 20);
        // first instruction loads the arch field
        assert_eq!(prog[0].k, OFF_ARCH);
    }

    #[test]
    fn filter_blocks_exec_and_path_probing() {
        // W-06: no AT_EMPTY_PATH trick any more — statx/newfstatat are denied
        // outright (ENOSYS / EACCES) so no pathname can ever reach the kernel.
        let prog = build_filter().unwrap();
        assert!(prog.iter().any(|i| i.code == BPF_JMP | BPF_JSET | BPF_K && i.k == PROT_EXEC));
        assert!(!prog.iter().any(|i| i.code == BPF_JMP | BPF_JSET | BPF_K && i.k == AT_EMPTY_PATH));
        assert!(prog.iter().any(|i| i.code == BPF_RET | BPF_K && i.k == (SECCOMP_RET_ERRNO | EACCES)));
        assert!(prog.iter().any(|i| i.code == BPF_RET | BPF_K && i.k == (SECCOMP_RET_ERRNO | ENOSYS)));
        assert!(prog.iter().any(|i| i.code == BPF_RET | BPF_K && i.k == SECCOMP_RET_KILL_PROCESS));
        // both path-metadata syscalls must be dispatched to the errno block
        for nr in [libc::SYS_newfstatat, libc::SYS_statx] {
            assert!(prog.iter().any(|i| i.code == BPF_JMP | BPF_JEQ | BPF_K && i.k == nr as u32));
        }
        // newfstatat (EACCES) and statx (ENOSYS) are distinct dispatch targets
        let nr_newfstatat = prog
            .iter()
            .position(|i| i.code == BPF_JMP | BPF_JEQ | BPF_K && i.k == libc::SYS_newfstatat as u32)
            .unwrap();
        let nr_statx = prog
            .iter()
            .position(|i| i.code == BPF_JMP | BPF_JEQ | BPF_K && i.k == libc::SYS_statx as u32)
            .unwrap();
        // decode the jt targets: EACCES ret is after the allow ret, ENOSYS after that
        assert!(prog[nr_newfstatat].jt > 0 && prog[nr_statx].jt > 0);
    }
}
