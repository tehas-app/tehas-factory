//! tehas-plugin: a legacy stub. The 1.x plugin runner is gone (#3312); the
//! release workflow still builds and packs a program of this name, so the
//! name stays until that workflow drops it. It runs nothing and exits 78.

fn main() {
    eprintln!("tehas-plugin: the 1.x plugin runner is gone (#3312): nothing runs");
    std::process::exit(78);
}
