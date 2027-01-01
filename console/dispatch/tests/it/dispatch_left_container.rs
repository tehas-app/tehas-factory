//! A container that outlived its cycle, over several polls. Nobody but the poll takes
//! it away here: docker gives it up to `rm -f` alone, or not at all.

use crate::common;

use common::{containers, docker_with, pin_ready, ready_credit, slot_lines, World};
use tehas_ports::fake::World as Site;

/// A host with one place, #7 and #8 ready, and the containers `left`.
fn host(name: &str, left: &[(&str, &str)]) -> (World, common::Stand) {
    let site = Site::new();
    let (ready, asked) = ready_credit(&site);
    let ticket = |site: Site, n: u64| {
        site.ticket(n, |t| {
            t.title(&format!("Issue {n}"))
                .text(common::WORDS)
                .mark(ready.clone())
                .seeded(asked.clone())
        })
    };
    let world = ticket(ticket(site.clone(), 7), 8);
    let w = World::new(name);
    let s = w.serve(world);
    let lines = slot_lines(&s.world, &w);
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(1, &words);
    pin_ready(&w);
    docker_with(&w, left);
    (w, s)
}

#[test]
fn the_poll_ends_a_left_container_and_its_issue_starts() {
    for (left, folder) in [
        ("tehas-work-7", "widget-7"),
        ("tehas-finish-7-41", "widget-7"),
        ("tehas-prepare-7-41", "widget-7.starting.5"),
    ] {
        let (w, _s) = host("left-ended", &[(left, folder)]);
        let r = w.poll();
        assert_eq!(w.started().trim(), "7", "{left}: {}", r.out);
        assert_eq!(containers(&w), "");
    }
}

#[test]
fn an_issue_whose_container_stays_gives_its_place_to_the_next() {
    let (w, _s) = host("left-stays", &[("tehas-work-7", "widget-7")]);
    std::fs::write(w.t().join("stays"), "").unwrap();
    let r = w.poll();
    assert_eq!(w.started().trim(), "8", "{}", r.out);
    assert!(r.out.contains("rm -f tehas-work-7"), "{}", r.out);
    let left = tehas_core::left_containers::read(&w.home).left;
    assert_eq!(left.keys().collect::<Vec<_>>(), [&7]);
}

/// Two factories on one docker, each with an issue #7. The other's cycle works on, our #7
/// waits for it, and every other issue goes on.
#[test]
fn a_cycle_of_another_factory_works_on_and_holds_one_issue_alone() {
    let (w, s) = host("left-another", &[("tehas-work-7", "/other/work/widget-7")]);
    let r = w.poll();
    assert_eq!(w.started().trim(), "8", "{}", r.out);
    assert_eq!(containers(&w), "tehas-work-7");
    let why = "the container tehas-work-7 is not this factory's, since its folder is /other/work/widget-7";
    assert!(r.out.contains(why), "{}", r.out);
    assert!(!r.out.contains("rm -f"), "{}", r.out);
    // It ended by itself: ours starts.
    std::fs::write(w.t().join("left"), "").unwrap();
    w.slots(
        2,
        &slot_lines(&s.world, &w)
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    );
    let r = w.poll();
    assert!(w.started().contains('7'), "{}", r.out);
}

/// Nothing is picked while docker does not say what it has, and the approval stands.
#[test]
fn a_docker_that_is_silent_for_one_poll_costs_that_poll_alone() {
    let (w, _s) = host("left-silent", &[("tehas-work-7", "widget-7")]);
    std::fs::write(w.t().join("silent"), "").unwrap();
    let r = w.poll();
    assert_eq!(w.started(), "", "{}", r.out);
    assert_eq!(containers(&w), "tehas-work-7");
    assert!(r.out.contains("picks nothing to start"), "{}", r.out);
    assert!(!r.out.contains("start #"), "{}", r.out);
    std::fs::remove_file(w.t().join("silent")).unwrap();
    let r = w.poll();
    assert_eq!(w.started().trim(), "7", "{}", r.out);
}

/// The first poll after an update from a version that ended no such container and kept
/// one folder beside the workspace: the container goes, the issue starts, and both
/// trees stand as they were.
#[test]
fn an_update_meets_a_container_and_the_folders_of_the_version_before() {
    let (w, _s) = host("left-update", &[("tehas-work-7", "widget-7")]);
    let works = w.home.join("work");
    std::fs::create_dir_all(&works).unwrap();
    std::fs::write(works.join(".tehas-workspaces"), "").unwrap();
    let trees = ["widget-7", "widget-7.before-retry"].map(|t| works.join(t));
    for tree in &trees {
        std::fs::create_dir_all(tree).unwrap();
        std::fs::write(tree.join("work.txt"), "work").unwrap();
    }
    w.poll();
    assert_eq!(w.started().trim(), "7");
    w.poll();
    assert!(tehas_core::left_containers::read(&w.home).left.is_empty());
    for tree in &trees {
        assert!(tree.join("work.txt").exists(), "{}", tree.display());
    }
    let found = tehas_core::issue_folders::trees_in(&works).unwrap();
    assert_eq!(found, [(7, trees.to_vec())]);
}

/// A cycle that died with its host has no end, so nobody but the poll that parks its
/// issue says where its work is.
#[test]
fn the_park_of_a_cycle_that_died_with_its_host_says_where_the_work_is() {
    use tehas_ports::{Mark, State};
    let world = Site::new().ticket(7, |t| {
        t.title("Issue 7")
            .text(common::WORDS)
            .mark(Mark::State(State::Running))
    });
    let w = World::new("left-died");
    let s = w.serve(world);
    let lines = slot_lines(&s.world, &w);
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(1, &words);
    let works = w.home.join("work");
    std::fs::create_dir_all(&works).unwrap();
    std::fs::write(works.join(".tehas-workspaces"), "").unwrap();
    // The project is `project` now, and had other names before.
    assert!(lines[0].ends_with("/project"), "{}", lines[0]);
    let trees = [
        "project-7",
        "project-7.before-retry.5",
        "alpha-7",
        "zeta-7",
        "zeta-7.before-retry.5",
    ];
    for tree in trees {
        std::fs::create_dir_all(works.join(tree)).unwrap();
    }
    let r = w.poll();
    let notes = s.notes_on(7).join("\n");
    assert!(
        notes.contains("What its cycles left is at"),
        "{notes}\n{}",
        r.out
    );
    for tree in trees {
        assert!(notes.contains(&format!("/{tree}`")), "{tree}: {notes}");
    }
    let at = |tree: &str| notes.find(&format!("/{tree}`"));
    assert!(at("project-7") < at("alpha-7"), "{notes}");
}
