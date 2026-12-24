//! Minimal PTY session used by the Rune UI vertical slice.
//!
//! Unix uses `rustty-os::pty` for the PTY pair and a fork/exec of the user's
//! shell. The reader thread forwards bytes to the UI thread through a shared
//! buffer and Rune's `Waker`. Windows support is tracked for Phase 5 (ConPTY).

use std::sync::{Arc, Mutex};

use rune::Waker;

#[cfg(unix)]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd};

    use rustty_os::pty::{winsize, Pty};

    pub struct PtySession {
        master: Arc<File>,
        child: libc::pid_t,
        incoming: Arc<Mutex<Vec<u8>>>,
    }

    impl PtySession {
        /// Spawn the user's shell (or `shell_override`) in a new PTY of the
        /// given grid size. `wake` is called whenever new output arrives.
        pub fn spawn(
            rows: u16,
            cols: u16,
            shell_override: Option<&str>,
            cwd: Option<&str>,
            wake: Option<Waker>,
        ) -> Result<PtySession, String> {
            let shell = shell_override
                .map(str::to_owned)
                .or_else(|| std::env::var("SHELL").ok())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "/bin/sh".to_owned());
            Self::spawn_program(&shell, &[&shell], rows, cols, cwd, wake)
        }

        pub fn spawn_command(
            program: &str,
            args: &[&str],
            rows: u16,
            cols: u16,
            wake: Option<Waker>,
        ) -> Result<PtySession, String> {
            let mut argv = Vec::with_capacity(args.len() + 1);
            argv.push(program);
            argv.extend_from_slice(args);
            Self::spawn_program(program, &argv, rows, cols, None, wake)
        }

        fn spawn_program(
            program: &str,
            argv: &[&str],
            rows: u16,
            cols: u16,
            cwd: Option<&str>,
            wake: Option<Waker>,
        ) -> Result<PtySession, String> {
            let pty = Pty::open(winsize {
                ws_row: rows,
                ws_col: cols,
                ws_xpixel: 0,
                ws_ypixel: 0,
            })
            .map_err(|e| format!("openpty failed: {e:?}"))?;

            let program_c = CString::new(program).map_err(|_| "program contains NUL".to_owned())?;
            let args_c: Vec<CString> = argv
                .iter()
                .map(|a| CString::new(*a))
                .collect::<Result<_, _>>()
                .map_err(|_| "argument contains NUL".to_owned())?;
            let term_c = CString::new("TERM").unwrap();
            let term_val = CString::new("xterm-256color").unwrap();
            let color_c = CString::new("COLORTERM").unwrap();
            let color_val = CString::new("truecolor").unwrap();
            let cwd_c = match cwd {
                Some(dir) => Some(CString::new(dir).map_err(|_| "cwd contains NUL".to_owned())?),
                None => None,
            };
            let mut argv_ptrs: Vec<*const libc::c_char> =
                args_c.iter().map(|a| a.as_ptr()).collect();
            argv_ptrs.push(std::ptr::null());

            let slave = pty.slave;
            let master = pty.master;

            let pid = unsafe { libc::fork() };
            if pid < 0 {
                unsafe {
                    libc::close(master);
                    libc::close(slave);
                }
                return Err("fork failed".to_owned());
            }

            if pid == 0 {
                // Child: wire stdio to the slave, make the PTY our controlling
                // terminal, set TERM/COLORTERM, then exec the program.
                unsafe {
                    let _ = libc::dup2(slave, libc::STDIN_FILENO);
                    let _ = libc::dup2(slave, libc::STDOUT_FILENO);
                    let _ = libc::dup2(slave, libc::STDERR_FILENO);
                    let _ = pty.childPreExec();
                    libc::setenv(term_c.as_ptr(), term_val.as_ptr(), 1);
                    libc::setenv(color_c.as_ptr(), color_val.as_ptr(), 1);
                    if let Some(dir) = &cwd_c {
                        let _ = libc::chdir(dir.as_ptr());
                    }
                    libc::execvp(program_c.as_ptr(), argv_ptrs.as_ptr());
                    libc::_exit(127);
                }
            }

            // Parent.
            unsafe {
                libc::close(slave);
            }
            let master_file = unsafe { File::from_raw_fd(master) };
            let master = Arc::new(master_file);
            let incoming = Arc::new(Mutex::new(Vec::new()));
            let reader_master = Arc::clone(&master);
            let reader_buf = Arc::clone(&incoming);
            let reader_wake = wake;
            std::thread::Builder::new()
                .name("rustty-rune-pty".to_owned())
                .spawn(move || {
                    let mut buf = [0u8; 8192];
                    loop {
                        let n = {
                            let mut f: &File = &reader_master;
                            match f.read(&mut buf) {
                                Ok(0) => break,
                                Ok(n) => n,
                                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                                Err(_) => break,
                            }
                        };
                        if n == 0 {
                            continue;
                        }
                        {
                            let mut guard = reader_buf.lock().unwrap_or_else(|e| e.into_inner());
                            guard.extend_from_slice(&buf[..n]);
                        }
                        if let Some(wake) = &reader_wake {
                            wake();
                        }
                    }
                    if let Some(wake) = &reader_wake {
                        wake();
                    }
                })
                .map_err(|e| format!("spawn reader thread failed: {e}"))?;

            Ok(PtySession {
                master,
                child: pid,
                incoming,
            })
        }

        /// Take buffered output produced since the last drain.
        pub fn drain(&self) -> Vec<u8> {
            let mut guard = self.incoming.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *guard)
        }

        /// Write input bytes to the shell.
        pub fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
            let mut f: &File = &self.master;
            f.write_all(bytes)
        }

        /// Resize the PTY grid and signal the foreground process group.
        pub fn resize(&self, rows: u16, cols: u16) {
            let ws = winsize {
                ws_row: rows,
                ws_col: cols,
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            unsafe {
                let _ = libc::ioctl(
                    self.master.as_raw_fd(),
                    libc::TIOCSWINSZ,
                    &ws as *const winsize,
                );
            }
        }
    }

    impl Drop for PtySession {
        fn drop(&mut self) {
            unsafe {
                let _ = libc::kill(self.child, libc::SIGHUP);
                let mut status = 0;
                let _ = libc::waitpid(self.child, &mut status, 0);
            }
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::io::{Read, Write};

    use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};

    /// Windows PTY backed by ConPTY through `portable-pty`.
    pub struct PtySession {
        master: Box<dyn MasterPty + Send>,
        writer: Arc<Mutex<Box<dyn Write + Send>>>,
        child: Mutex<Box<dyn Child + Send + Sync>>,
        incoming: Arc<Mutex<Vec<u8>>>,
    }

    impl PtySession {
        pub fn spawn(
            rows: u16,
            cols: u16,
            shell_override: Option<&str>,
            cwd: Option<&str>,
            wake: Option<Waker>,
        ) -> Result<PtySession, String> {
            let shell = shell_override
                .map(str::to_owned)
                .or_else(|| std::env::var("COMSPEC").ok())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "cmd.exe".to_owned());
            Self::spawn_program(&shell, &[&shell], rows, cols, cwd, wake)
        }

        pub fn spawn_command(
            program: &str,
            args: &[&str],
            rows: u16,
            cols: u16,
            wake: Option<Waker>,
        ) -> Result<PtySession, String> {
            let mut argv = Vec::with_capacity(args.len() + 1);
            argv.push(program);
            argv.extend_from_slice(args);
            Self::spawn_program(program, &argv, rows, cols, None, wake)
        }

        fn spawn_program(
            program: &str,
            argv: &[&str],
            rows: u16,
            cols: u16,
            cwd: Option<&str>,
            wake: Option<Waker>,
        ) -> Result<PtySession, String> {
            let pair = native_pty_system()
                .openpty(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(|e| format!("ConPTY open failed: {e}"))?;
            let mut cmd = CommandBuilder::new(program);
            for arg in argv.iter().skip(1) {
                cmd.arg(arg);
            }
            if let Some(dir) = cwd {
                cmd.cwd(dir);
            }
            cmd.env("TERM", "xterm-256color");
            cmd.env("COLORTERM", "truecolor");
            let child = pair
                .slave
                .spawn_command(cmd)
                .map_err(|e| format!("ConPTY spawn failed: {e}"))?;
            drop(pair.slave);
            let mut reader = pair
                .master
                .try_clone_reader()
                .map_err(|e| format!("ConPTY reader failed: {e}"))?;
            let writer = Arc::new(Mutex::new(
                pair.master
                    .take_writer()
                    .map_err(|e| format!("ConPTY writer failed: {e}"))?,
            ));
            let incoming = Arc::new(Mutex::new(Vec::new()));
            let reader_buf = Arc::clone(&incoming);
            let reader_writer = Arc::clone(&writer);
            let reader_wake = wake;
            std::thread::Builder::new()
                .name("rustty-rune-conpty".to_owned())
                .spawn(move || {
                    let mut buf = [0u8; 8192];
                    loop {
                        match reader.read(&mut buf) {
                            Ok(0) => break,
                            Ok(n) => {
                                {
                                    let mut guard =
                                        reader_buf.lock().unwrap_or_else(|e| e.into_inner());
                                    guard.extend_from_slice(&buf[..n]);
                                }
                                // ConPTY opens with a cursor-position query (DSR 6n)
                                // and waits for a reply before running the child.
                                if buf[..n].windows(4).any(|w| w == b"\x1b[6n") {
                                    let mut writer =
                                        reader_writer.lock().unwrap_or_else(|e| e.into_inner());
                                    let _ = writer.write_all(b"\x1b[1;1R");
                                    let _ = writer.flush();
                                }
                                if let Some(wake) = &reader_wake {
                                    wake();
                                }
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                            Err(_) => break,
                        }
                    }
                    if let Some(wake) = &reader_wake {
                        wake();
                    }
                })
                .map_err(|e| format!("spawn reader thread failed: {e}"))?;
            Ok(PtySession {
                master: pair.master,
                writer,
                child: Mutex::new(child),
                incoming,
            })
        }

        pub fn drain(&self) -> Vec<u8> {
            let mut guard = self.incoming.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *guard)
        }

        pub fn write(&self, bytes: &[u8]) -> std::io::Result<()> {
            let mut writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
            writer.write_all(bytes)
        }

        pub fn resize(&self, rows: u16, cols: u16) {
            let _ = self.master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
    }

    impl Drop for PtySession {
        fn drop(&mut self) {
            let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    use super::*;

    pub struct PtySession;

    impl PtySession {
        pub fn spawn(
            _rows: u16,
            _cols: u16,
            _shell_override: Option<&str>,
            _cwd: Option<&str>,
            _wake: Option<Waker>,
        ) -> Result<PtySession, String> {
            Err("PTY spawning is not supported on this platform".to_owned())
        }

        pub fn spawn_command(
            _program: &str,
            _args: &[&str],
            _rows: u16,
            _cols: u16,
            _wake: Option<Waker>,
        ) -> Result<PtySession, String> {
            Err("PTY spawning is not supported on this platform".to_owned())
        }

        pub fn drain(&self) -> Vec<u8> {
            Vec::new()
        }

        pub fn write(&self, _bytes: &[u8]) -> std::io::Result<()> {
            Ok(())
        }

        pub fn resize(&self, _rows: u16, _cols: u16) {}
    }
}

#[cfg(unix)]
pub use imp::PtySession;
#[cfg(not(any(unix, windows)))]
pub use imp::PtySession;
#[cfg(windows)]
pub use win::PtySession;
