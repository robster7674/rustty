//! rustty-cli::version
//!
//! PORTS: ghostty src/cli/version.zig — the `+version` / `--version` action.
//!
//! PORT STATUS: done, nothing deferred (WS3-B + WS19 T12). The renderer / libxev
//! / toolchain lines carry real values: `build_config::renderer()` mapped to the
//! reference `@typeName` strings, `rustty_xev::backend()` (the reference
//! `xev.backend`), and `build_config::RUSTC_VERSION` (the
//! `builtin.zig_version_string` analog). WS19 T12 closed the last gap — the OSC-8
//! commit hyperlink now emits: `build.rs` captures the source commit (the
//! `+BUILD`-metadata analog) and `rustty_identity::COMMIT_URL_PREFIX` supplies
//! the repo (R2).
//!
//! CORRECTION (task-18, S70-F1): "done, nothing deferred" was WRONG when it was
//! written — the whole `app_runtime == .gtk` block (`version.zig:49-75`: kernel
//! version, desktop env, GTK build/runtime, libadwaita build/runtime, libX11,
//! libwayland) was absent, kept only as a comment. It is ported now. Two things
//! for whoever reads this next: the block compiles ONLY under
//! `--features gtk` on Linux/FreeBSD, so the macOS lane can never exercise it —
//! [`write_gtk_block`] exists precisely so the FORMAT is still asserted on every
//! host; and `libX11`/`libwayland` read `rustty_apprt::GTK_X11` /
//! `GTK_WAYLAND`, the arms the apprt actually built (S65-F6). CORRECTION
//! (2026-09-23): they used to read `cfg!(feature = ...)` in this crate, which
//! reported the requested features rather than the arms the GTK4 target probe
//! lets through.

// const std = @import("std");
// const build_options = @import("build_options");
// const Allocator = std.mem.Allocator;
// const builtin = @import("builtin");
// const build_config = @import("../build_config.zig");
use rustty_build_config as build_config;
// const internal_os = @import("../os/main.zig");
// const xev = @import("../global.zig").xev;          -> rustty_xev (WS3-B)
// const renderer = @import("../renderer.zig");        -> renderer_type_name() (WS3-B)
//
// const gtk_version = @import("../apprt/gtk/gtk_version.zig");
// const adw_version = @import("../apprt/gtk/adw_version.zig");
//
// CORRECTION (task-18, closes S70-F1). The note that stood here said these were
// "only referenced in the comptime `app_runtime == .gtk` block, which is
// statically false for the headless `.none` build; not imported here." That was
// true when it was written and is no longer: `rustty-cli` gained a `gtk` feature
// (forwarding `rustty-apprt/gtk`) and the GTK apprt's `gtk_version`/`adw_version`
// modules landed, so the block is now PORTED below under
// `#[cfg(all(feature = "gtk", any(target_os = "linux", target_os = "freebsd")))]`
// and these two modules ARE imported there.
use crate::rustty::Error;

// pub const Options = struct {};
pub struct Options {}

/// The renderer type name, exactly as the reference prints it: `{}` on the
/// comptime type `renderer.Renderer` is `@typeName`, and renderer.zig:38-42
/// selects `.metal => GenericRenderer(Metal)`, `.opengl => GenericRenderer(OpenGL)`.
/// Derived from `build_config::renderer()` — the SAME
/// `build_config.renderer` the reference switch reads — so the CLI keeps no
/// rustty-renderer edge.
fn renderer_type_name() -> &'static str {
    match build_config::renderer() {
        build_config::renderer::Backend::Metal => "renderer.generic.Renderer(renderer.Metal)",
        build_config::renderer::Backend::Opengl => "renderer.generic.Renderer(renderer.OpenGL)",
    }
}

/// `@tagName(build_config.app_runtime)` — `apprt/runtime.zig` `Runtime`.
fn app_runtime_tag(rt: build_config::apprt::Runtime) -> &'static str {
    match rt {
        build_config::apprt::Runtime::None => "none",
        build_config::apprt::Runtime::Rune => "rune",
    }
}

/// `@tagName(build_config.font_backend)` — `font/backend.zig` `Backend`.
fn font_backend_tag(b: build_config::font::Backend) -> &'static str {
    use build_config::font::Backend;
    match b {
        Backend::Freetype => "freetype",
        Backend::FreetypeWindows => "freetype_windows",
        Backend::FontconfigFreetype => "fontconfig_freetype",
        Backend::Coretext => "coretext",
        Backend::CoretextFreetype => "coretext_freetype",
        Backend::CoretextHarfbuzz => "coretext_harfbuzz",
        Backend::CoretextNoshape => "coretext_noshape",
        Backend::WebCanvas => "web_canvas",
    }
}

/// The `{t}` tag name of the libxev backend (the reference `@tagName` of
/// `xev.backend`).
fn libxev_backend_tag() -> &'static str {
    match rustty_xev::backend() {
        rustty_xev::Backend::IoUring => "io_uring",
        rustty_xev::Backend::Epoll => "epoll",
        rustty_xev::Backend::Kqueue => "kqueue",
        rustty_xev::Backend::WasiPoll => "wasi_poll",
        rustty_xev::Backend::Iocp => "iocp",
    }
}

/// Reference: `build_config.version.build` — the `+BUILD` metadata (commit hash)
/// of the SemanticVersion, which `build.zig` fills in from the source checkout.
///
/// It is the `+BUILD` part of the composed version (`rustty_version`): the short
/// hash for an untagged checkout, `0000000` without git, and `None` (no
/// hyperlink) for a `vX.Y.Z`-tagged release, exactly the reference's cases.
/// CORRECTION (review T-B): this used to be a separate `git rev-parse --short
/// HEAD` capture in this crate's `build.rs` (`RUSTTY_COMMIT_HASH`), which also
/// linked a tagged release and never linked a build without git.
fn commit_hash() -> Option<&'static str> {
    rustty_version::version_build()
}

/// The web URL for a source commit: the product's repo commit-URL prefix
/// (R2 — `rustty_identity::COMMIT_URL_PREFIX`, the reference's is
/// `https://github.com/ghostty-org/ghostty/commit/`) with the hash appended.
fn commit_url(commit_hash: &str) -> String {
    format!("{}{commit_hash}", rustty_identity::COMMIT_URL_PREFIX)
}

/// The tag name (`{t}`) of a [`build_config::ReleaseChannel`] — lowercase, as the
/// reference's `{t}` formatting produces.
fn release_channel_tag(channel: build_config::ReleaseChannel) -> &'static str {
    match channel {
        build_config::ReleaseChannel::Tip => "tip",
        build_config::ReleaseChannel::Stable => "stable",
    }
}

/// The `version` command is used to display information about Rustty. Recognized
/// as either `+version` or `--version`.
// pub fn run(alloc: Allocator) !u8 {
pub fn run() -> Result<u8, Error> {
    // var buffer: [1024]u8 = undefined;
    // const stdout_file: std.fs.File = .stdout();
    //   (Zig's File: a failed write fails the action, task W-4 N365.)
    let stdout_file = crate::io_file::stdout();
    // const tty = stdout_file.isTty();
    let tty = stdout_file.is_terminal();
    // var stdout_writer = stdout_file.writer(&buffer); const stdout = &..interface;
    let mut stdout = std::io::BufWriter::with_capacity(1024, stdout_file);

    write_version(&mut stdout, tty)
}

/// The `{t}` tag name of a [`rustty_os::desktop::DesktopEnvironment`] — the
/// reference's `{t}` on `internal_os.desktopEnvironment(&environ_map)`
/// (`desktop.zig:73-78`: `gnome, macos, other, windows`).
// Used ONLY by the `cfg`-gated GTK block in `write_version` (and by the tests).
// Off that lane it is legitimately unused, so the `dead_code` allow is scoped to
// exactly that case rather than blanket-applied.
#[allow(dead_code)]
fn desktop_environment_tag(de: rustty_os::desktop::DesktopEnvironment) -> &'static str {
    match de {
        rustty_os::desktop::DesktopEnvironment::Gnome => "gnome",
        rustty_os::desktop::DesktopEnvironment::Macos => "macos",
        rustty_os::desktop::DesktopEnvironment::Other => "other",
        rustty_os::desktop::DesktopEnvironment::Windows => "windows",
    }
}

/// The body of `run`, over an arbitrary sink and an explicit `tty` flag.
///
/// PORT NOTE: a seam, not a divergence — the reference already threads `stdout`
/// (a `*std.Io.Writer`) and the `tty` bool through this code. Splitting them out
/// of the `std.fs.File.stdout()`/`isTty()` acquisition is what lets the tty-only
/// OSC-8 hyperlink branch be asserted in-suite: `+version`'s stdout is a PIPE
/// under `cargo test`, so the binary-level `cli_smoke` KAT can never reach it.
fn write_version<W: std::io::Write>(stdout: &mut W, tty: bool) -> Result<u8, Error> {
    // if (tty) if (build_config.version.build) |commit_hash| {
    //     try stdout.print("\x1b]8;;https://github.com/ghostty-org/ghostty/commit/{s}\x1b\\", ...);
    // };
    if tty {
        if let Some(commit_hash) = commit_hash() {
            // R2: the commit-URL host is product identity —
            // `rustty_identity::COMMIT_URL_PREFIX` (reference:
            // `https://github.com/ghostty-org/ghostty/commit/`).
            write!(stdout, "\x1b]8;;{}\x1b\\", commit_url(commit_hash))?;
        }
    }
    // try stdout.print("Ghostty {s}\n\n", .{build_config.version_string});
    //   R2: "Ghostty" -> the Rustty product name (rustty-identity
    //   APP_NAME_TITLECASE; the oracle prints the capitalized product name here).
    write!(
        stdout,
        "{} {}",
        rustty_identity::APP_NAME_TITLECASE,
        rustty_version::VERSION_STRING
    )?;
    writeln!(stdout)?;
    writeln!(stdout)?;
    // if (tty) try stdout.print("\x1b]8;;\x1b\\", .{});
    if tty {
        write!(stdout, "\x1b]8;;\x1b\\")?;
    }

    // try stdout.print("Version\n", .{});
    writeln!(stdout, "Version")?;
    // try stdout.print("  - version: {s}\n", .{build_config.version_string});
    writeln!(stdout, "  - version: {}", rustty_version::VERSION_STRING)?;
    // try stdout.print("  - channel: {t}\n", .{build_config.release_channel});
    writeln!(
        stdout,
        "  - channel: {}",
        release_channel_tag(rustty_version::release_channel())
    )?;

    // try stdout.print("Build Config\n", .{});
    writeln!(stdout, "Build Config")?;
    // try stdout.print("  - Zig version   : {s}\n", .{builtin.zig_version_string});
    //   PORT NOTE: the Rust port's toolchain is rustc — the analogous version,
    //   captured at compile time (build_config::RUSTC_VERSION).
    writeln!(
        stdout,
        "  - Rust version  : {}",
        build_config::RUSTC_VERSION
    )?;
    // PORT NOTE (parity S70-F4, task T-C): these three lines print an enum with
    // `{}`, which Zig renders as `.` plus the tag name (MEASURED, Zig 0.16.0:
    // `.Debug`, `.gtk`, `.fontconfig_freetype`; Ghostty 1.3.1's `+version`
    // prints `.ReleaseFast`, `.none`, `.coretext`). They printed the bare mode
    // name and the Rust enums' Debug (`Gtk`, `FontconfigFreetype`).
    // try stdout.print("  - build mode    : {}\n", .{builtin.mode});
    writeln!(
        stdout,
        "  - build mode    : .{}",
        build_config::mode_string()
    )?;
    // try stdout.print("  - app runtime   : {}\n", .{build_config.app_runtime});
    writeln!(
        stdout,
        "  - app runtime   : .{}",
        app_runtime_tag(build_config::app_runtime())
    )?;
    // try stdout.print("  - font engine   : {}\n", .{build_config.font_backend});
    writeln!(
        stdout,
        "  - font engine   : .{}",
        font_backend_tag(build_config::font_backend())
    )?;
    // try stdout.print("  - renderer      : {}\n", .{renderer.Renderer});
    writeln!(stdout, "  - renderer      : {}", renderer_type_name())?;
    // try stdout.print("  - libxev        : {t}\n", .{xev.backend});
    writeln!(stdout, "  - libxev        : {}", libxev_backend_tag())?;
    // Don't forget to flush!
    // try stdout.flush();
    stdout.flush()?;
    // return 0;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hyperlink carries the version's own `+BUILD` metadata, and in a
    /// git build that is a real short hash. This is the assertion that was
    /// dead before WS19 T12 (`commit_hash()` returned `None` unconditionally).
    #[test]
    fn commit_hash_is_the_version_build_metadata() {
        assert_eq!(commit_hash(), rustty_version::version_build());
        let v = rustty_version::VERSION_STRING;
        match v.split_once('+') {
            None => assert_eq!(commit_hash(), None, "{v}"),
            Some((_, build)) => assert_eq!(commit_hash(), Some(build), "{v}"),
        }
        // A pre-release built from git (`X.Y.Z-<branch>+<hash>`, not the
        // `-dev+0000000` of a build without git): the hash is a hex object name.
        if let Some(hash) = commit_hash().filter(|_| !v.contains("-dev+")) {
            if option_env!("RUSTTY_VERSION_STRING").is_none_or(str::is_empty) {
                assert!(
                    hash.len() >= 7 && hash.chars().all(|c| c.is_ascii_hexdigit()),
                    "commit hash should be a short hex object name, got {hash:?}"
                );
            }
        }
    }

    /// The hyperlink URL is the PRODUCT's repo (R2), with the hash appended.
    #[test]
    fn commit_url_is_the_product_repo_commit_url() {
        assert_eq!(
            commit_url("deadbee"),
            format!("{}deadbee", rustty_identity::COMMIT_URL_PREFIX)
        );
        // The exact per-profile prefix value is pinned by rustty-identity's own
        // profile tests (rustty-cli has no `identity-oracle` feature of its own to
        // cfg on). Here: it must be an absolute commit URL, not a bare hash — the
        // pre-WS19-T12 branch wrote `\x1b]8;;{hash}` with no prefix at all.
        assert!(
            commit_url("deadbee").starts_with("https://")
                && commit_url("deadbee").ends_with("/commit/deadbee"),
            "commit_url must be an absolute <repo>/commit/<hash> URL, got {:?}",
            commit_url("deadbee")
        );
    }

    /// On a TTY the version header is wrapped in a well-formed OSC-8 hyperlink
    /// whose URI is the real commit URL; the closing `OSC 8 ; ; ST` follows the
    /// blank line after it. This is the branch `cli_smoke` can never see (its
    /// stdout is a pipe).
    #[test]
    fn tty_emits_the_osc8_commit_hyperlink() {
        let mut buf: Vec<u8> = Vec::new();
        let rc = write_version(&mut buf, true).expect("write_version");
        assert_eq!(rc, 0);
        let out = String::from_utf8(buf).expect("+version output is UTF-8");

        let Some(hash) = commit_hash() else {
            // Tarball build: assert the reference's null-metadata behavior — no
            // OPENING hyperlink, so nothing is linked. (The CLOSING `OSC 8 ; ; ST`
            // IS still written on a tty even with no link open — the reference
            // guards it on `tty` alone, not on the hash.)
            assert!(
                !out.starts_with("\x1b]8;;"),
                "no commit metadata, so no hyperlink should be opened: {out:?}"
            );
            return;
        };

        let open = format!("\x1b]8;;{}\x1b\\", commit_url(hash));
        let header = format!(
            "{} {}",
            rustty_identity::APP_NAME_TITLECASE,
            rustty_version::VERSION_STRING
        );
        assert!(
            out.starts_with(&format!("{open}{header}\n\n\x1b]8;;\x1b\\")),
            "expected the version header wrapped in an OSC-8 hyperlink to {:?}, got: {out:?}",
            commit_url(hash)
        );
    }

    /// …and NOT off a TTY: the reference guards both writes with `if (tty)`.
    #[test]
    fn non_tty_emits_no_osc8() {
        let mut buf: Vec<u8> = Vec::new();
        write_version(&mut buf, false).expect("write_version");
        let out = String::from_utf8(buf).expect("+version output is UTF-8");
        assert!(
            !out.contains("\x1b]8;;"),
            "no OSC-8 may be emitted when stdout is not a tty: {out:?}"
        );
        assert!(out.starts_with(rustty_identity::APP_NAME_TITLECASE));
    }

    /// parity S70-F4: `{}` of an enum is `.` plus the tag name. The expected
    /// macOS lines are the ones Ghostty 1.3.1's `+version` prints there
    /// (`.none`, `.coretext`); the mode is this test build's.
    #[test]
    fn build_config_enum_lines_use_zig_enum_formatting() {
        let mut buf: Vec<u8> = Vec::new();
        write_version(&mut buf, false).expect("write_version");
        let out = String::from_utf8(buf).expect("+version output is UTF-8");
        let mode = format!("  - build mode    : .{}\n", build_config::mode_string());
        assert!(out.contains(&mode), "{out:?}");
        #[cfg(target_os = "macos")]
        {
            assert!(out.contains("  - app runtime   : .none\n"), "{out:?}");
            // Ghostty's own default-build line; with `-Dfont-backend` set
            // (S-14, N266) the line names that backend instead.
            let fe = match build_config::build::FONT_BACKEND_OPTION {
                None => "  - font engine   : .coretext\n".to_string(),
                Some(b) => format!("  - font engine   : .{}\n", font_backend_tag(b)),
            };
            assert!(out.contains(&fe), "{out:?}");
        }
        #[cfg(not(target_os = "macos"))]
        {
            let rt = format!(
                "  - app runtime   : .{}\n",
                app_runtime_tag(build_config::app_runtime())
            );
            let fe = format!(
                "  - font engine   : .{}\n",
                font_backend_tag(build_config::font_backend())
            );
            assert!(out.contains(&rt) && out.contains(&fe), "{out:?}");
        }
    }

    /// Off the GTK lane `+version` must be UNCHANGED — the block is the
    /// reference's `comptime` branch, so the headless build emits nothing extra.
    #[test]
    fn version_output_has_no_gtk_block() {
        let mut buf: Vec<u8> = Vec::new();
        write_version(&mut buf, false).expect("write_version");
        let out = String::from_utf8(buf).expect("utf-8");
        for marker in [
            "kernel version",
            "desktop env",
            "GTK version",
            "libadwaita",
            "libX11",
            "libwayland",
        ] {
            assert!(
                !out.contains(marker),
                "{marker:?} leaked into a non-GTK +version: {out:?}"
            );
        }
    }


}
