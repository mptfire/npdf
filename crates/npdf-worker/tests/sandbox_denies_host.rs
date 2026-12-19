//! W-05: the sandbox must deny host filesystem access from inside the worker.
//! Runs in its own test binary so `fork()` cannot race the parallel test harness.

use npdf_worker::sandbox;

#[test]
fn sandbox_denies_host_file_access() {
    unsafe {
        let pid = libc::fork();
        if pid == 0 {
            // child: only raw syscalls + sandbox::apply (no threads, no harness)
            let st = sandbox::apply();
            if !st.no_new_privs || !st.seccomp {
                libc::_exit(3);
            }
            let path = b"/etc/hostname\0";
            let open_rc = libc::syscall(
                libc::SYS_openat,
                libc::AT_FDCWD,
                path.as_ptr(),
                0, // O_RDONLY
                0,
            );
            let open_denied = open_rc < 0;
            let mut stbuf = [0u8; 256];
            let stat_rc = libc::syscall(
                libc::SYS_newfstatat,
                libc::AT_FDCWD,
                path.as_ptr(),
                stbuf.as_mut_ptr(),
                0, // flags: no AT_EMPTY_PATH -> path-based, must be denied
            );
            let stat_denied = stat_rc < 0;
            // closing an already-open fd must still work after the sandbox
            let close_rc = libc::syscall(libc::SYS_close, 2); // stderr is open
            let close_ok = close_rc == 0;
            libc::_exit(if open_denied && stat_denied && close_ok { 0 } else { 1 });
        }
        let mut status: libc::c_int = 0;
        let waited = libc::waitpid(pid, &mut status, 0);
        assert_eq!(waited, pid);
        assert!(libc::WIFEXITED(status), "child did not exit normally");
        assert_eq!(
            libc::WEXITSTATUS(status),
            0,
            "child exit code (1 = host access not denied, 3 = sandbox failed to attach)"
        );
    }
}
