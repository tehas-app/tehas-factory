# Supply chain of the child host

The child host (`tehas-adapter --child`, design DS4 3.2) puts a fence of
three layers over itself before it starts any thread: no new privileges,
core dumps off, a Landlock rule set and a seccomp filter. Two crates came
in for the two kernel layers, and one feature flag for the prctl and the
resource limit. The kernel calls are the unit's; the crates only name
what the kernel already understands.

## Added crates

| Crate | Version | License | Source | Checksum |
| --- | --- | --- | --- | --- |
| landlock | 0.4.8 | MIT OR Apache-2.0 | registry+https://github.com/rust-lang/crates.io-index | 03795bb5dba9d001e861618f7301289e3ad0bb146d0a8192ff5fd8b06d069087 |
| seccompiler | 0.5.0 | Apache-2.0 OR BSD-3-Clause | registry+https://github.com/rust-lang/crates.io-index | a4ae55de56877481d112a559bbc12667635fdaf5e005712fd4e2b2fa50ffc884 |
| enumflags2 | 0.7.12 | MIT OR Apache-2.0 | registry+https://github.com/rust-lang/crates.io-index | 1027f7680c853e056ebcec683615fb6fbbc07dbaa13b4d5d9442b146ded4ecef |
| enumflags2_derive | 0.7.12 | MIT OR Apache-2.0 | registry+https://github.com/rust-lang/crates.io-index | 67c78a4d8fdf9953a5c9d458f9efe940fd97a0cab0941c075a813ac594733827 |

### landlock

The Landlock layer of the fence: the component's folder for reading, the
child's own directory for writing, and the child's parent folder for the
one right of removing the child's own directory at the end. The crate is
a thin safe wrapper over the `landlock_create_ruleset`,
`landlock_add_rule` and `landlock_restrict_self` system calls; it brings
no vendored kernel code. It is pinned to `=0.4.8`. The crate declares no
features at all, so nothing is turned on or off beyond its plain
rule-set API. Its own dependencies are `enumflags2`
(below), `libc` and `thiserror`, and the last two were already in the
lock for other crates, so they enter no new code. The crate opens no
network and reads no settings: it makes the three calls above and turns
their answers into types.

### seccompiler

The seccomp layer of the fence: the filter that refuses `socket` and
`socketpair` of `AF_UNIX`, `execve`, `execveat`, `ptrace`,
`process_vm_readv`, `process_vm_writev`, `io_uring_setup` and
`pidfd_getfd`, answering EPERM, and allows all else. The crate compiles
a filter description to BPF in pure Rust and applies it with the
`seccomp` system call through its one dependency, `libc`, which was
already in the lock. It is the filter compiler Firecracker uses, from
the same rust-vmm family, and it is pinned to `=0.5.0`. Default features
only: the optional `json` front end (which would pull `serde` and
reading a filter from a file) stays off, because the unit states its
refused syscalls in code beside the kernel's own tables, not in a file
the child could be talked into.

### enumflags2 and enumflags2_derive

They come in as `landlock`'s own dependencies: the crate's access masks
are `enumflags2` bitflags, and `enumflags2_derive` is a required
dependency of `enumflags2`, pinned to the same version, holding the
derive macro that expands those bitflag types. Neither is named by the
unit directly. Both are MIT OR Apache-2.0, both are small (the derive
pulls only `proc-macro2`, `quote` and `syn`, all already in the lock),
the optional `serde` of `enumflags2` stays off, and neither opens a
network or touches a setting.

## Added crate of the direct wire

| Crate | Version | License | Source | Checksum |
| --- | --- | --- | --- | --- |
| webpki-roots | 1.0.12 | CDLA-Permissive-2.0 | registry+https://github.com/rust-lang/crates.io-index | 7265c9301c16a8711c992c2d8da90ee77ef54b1ed51482d6dfeb00dc756b1297 |

### webpki-roots

It comes in with the direct wire of F-WIRE: where no upstream proxy is
named, the host opens its own HTTPS wire, and `tokio-rustls` needs roots
to judge the server it reaches. The crate is generated data and nothing
else, the Mozilla root program's certificates handed over as
`rustls-pki-types` trust anchors. Its one dependency, `rustls-pki-types`,
was already in the lock for `rustls` and `tokio-rustls`, so it brings no
new code. It runs no logic of its own, opens no network and reads no
setting: it is a table of anchors the TLS layer asks once. The adapter
manifest pins it to `=1.0.12`, beside the other pinned crates of this
record.

## Feature flags on crates already in the lock

- `rustix` 1.1.6 gained the `thread` feature, next to the `std`, `net`
  and `process` the adapter already used. The reason is one prctl:
  `thread::set_no_new_privs`, the kernel's no-new-privileges bit, which
  makes the Landlock and seccomp layers irreversible. The same crate's
  `process::setrlimit`, already reachable under `process`, puts core
  dumps off. The version was not moved; the workspace's pin holds, and
  no new crate entered for the two calls.

## Why not the wider crates

The `seccomp` crate was not taken: it links the C library `libseccomp`,
which would put a C dependency and its build into the host's smallest
program, and its coverage of the arches the appliance runs on needs a
configure step. The `caps` and `nix` crates were not taken: the fence
asks nothing of capabilities, and `nix` would carry far more than the
two calls above. Where a call belongs to `rustix`, it went there.
