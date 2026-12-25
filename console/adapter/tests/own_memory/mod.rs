//! The memory a process holds for itself alone, as the kernel counts it.

/// The anonymous memory of the process `pid`, in whole MB: its heap, its
/// stacks and the code it compiled. What the system swapped out is counted
/// too, so a machine short of memory does not move the figure. Pages of a
/// file are left out. Those of a program copied a moment ago count as private
/// dirty until the system has written them, so that count would move with the
/// disk.
pub fn mb(pid: u32) -> u64 {
    let text = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))
        .expect("the kernel tells a process's memory");
    let kb = |name: &str| -> u64 {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|kb| kb.parse().ok())
            .unwrap_or_else(|| panic!("no {name} in kB"))
    };
    (kb("Anonymous:") + kb("Swap:")) / 1024
}
