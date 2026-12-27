//! The roads a release takes while two minors are open, one table for the
//! tagging command and the look of the release workflow at the tag's place.

use std::collections::BTreeMap;

/// Each commit of the history and its parents. 2.2 is made on main (`a`, `m`)
/// and patched on its branch (`h…`); 2.3 is made on its own (`x…`), lands on
/// main (`l`, `n…`) and is patched on its own (`k` without its first final,
/// `km…` with it); 2.4 is made on its own (`y`) and lands on main (`q…`). `g…`
/// is main with the patch of 2.2, `qk…` main with the one of 2.3, and `bad` the
/// branch of 2.3 into which main was merged.
pub const COMMITS: &str = "a: m:a h1:a h2:h1 h3:h2 x:m x2:x l:m,x n:l n2:n n3:n2 g:n,h2 g2:g \
     k:x2 km:k,n km2:km y:n q:n2,y q2:q qk:q,km qk2:qk bad:k,q";

/// The tags and their commits; the published finals; where main ends; the tag,
/// and the branch and the commit it is made on; whether the command makes it and
/// the workflow takes it, which is one answer.
const TABLE: &str = "
v2.2.0@a | v2.2.0 | m | v2.3.0-alpha.1 v2.3@x | yes
v2.2.0@a v2.3.0-alpha.1@x | v2.2.0 | n | v2.3.0-beta.1 main@n | yes
v2.2.0@a v2.3.0-beta.1@l | v2.2.0 | n | v2.3.0-rc.1 main@n | yes
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n | v2.3.0 main@n | yes
v2.2.0@a v2.3.0-alpha.1@x | v2.2.0 | n | v2.3.0-rc.1 v2.3@x2 | no
v2.2.0@a v2.3.0-alpha.1@x | v2.2.0 | m | v2.2.1 main@m | yes
v2.2.0@a v2.3.0-alpha.1@x v2.3.0-beta.1@x2 | v2.2.0 | m | v2.2.1 v22_riphub@h1 | yes
v2.2.0@a v2.3.0-beta.1@l | v2.2.0 | n | v2.2.1 main@n | no
v2.2.0@a v2.3.0-beta.1@l | v2.2.0 | n | v2.2.1 v22_riphub@h1 | yes
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n | v2.2.1 main@n | no
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n | v2.2.1 v22_riphub@h1 | yes
v2.2.0@a v2.2.1@h1 v2.3.0@n | v2.3.0 v2.2.1 v2.2.0 | n2 | v2.2.2-rc.1 v22_riphub@h2 | yes
v2.2.0@a v2.2.1@h1 v2.3.0@n | v2.3.0 v2.2.1 v2.2.0 | n2 | v2.2.2 v22_riphub@h2 | yes
v2.2.0@a v2.2.1@h1 v2.3.0-rc.1@l | v2.2.1 v2.2.0 | n | v2.3.0-rc.2 main@n | no
v2.2.0@a v2.2.1@h2 v2.3.0-rc.1@l | v2.2.1 v2.2.0 | g | v2.3.0-rc.2 main@g | yes
v2.2.0@a v2.2.1@h2 v2.3.0-rc.1@l | v2.2.1 v2.2.0 | g | v2.3.0 main@g | yes
v2.2.0@a v2.2.1@h2 v2.3.0-rc.1@l | v2.2.1 v2.2.0 | g2 | v2.2.2 v22_riphub@h3 | yes
v2.3.0@n | v2.3.0 | n2 | v2.3.1 main@n2 | yes
v2.3.0@n v2.4.0-alpha.1@y | v2.3.0 | n2 | v2.3.1 main@n2 | yes
v2.3.0@n v2.4.0-alpha.1@y | v2.3.0 | n2 | v2.3.1 v2.3@km | yes
v2.3.0@n v2.4.0-beta.1@q | v2.3.0 | q2 | v2.3.1 main@q2 | no
v2.3.0@n v2.4.0-beta.1@q | v2.3.0 | q2 | v2.3.1 v2.3@k | no
v2.3.0@n v2.4.0-beta.1@q | v2.3.0 | q2 | v2.3.1 v2.3@km | yes
v2.3.0@n v2.4.0-rc.1@q | v2.3.0 | q2 | v2.3.1 v2.3@k | no
v2.3.0@n v2.4.0-rc.1@q | v2.3.0 | q2 | v2.3.1 v2.3@km | yes
v2.3.0@n v2.4.0-rc.1@q | v2.3.0 | q2 | v2.3.1 v2.3@bad | no
v2.3.0@n v2.3.1@km v2.4.0-rc.1@q | v2.3.1 v2.3.0 | q2 | v2.3.2 v2.3@km2 | yes
v2.3.0@n v2.3.1@km v2.4.0-rc.1@q | v2.3.0 | q2 | v2.3.2 v2.3@km2 | yes
v2.3.0@n v2.3.1@n2 | v2.3.0 | n3 | v2.3.2 main@n3 | yes
v2.3.0@n v2.3.1@km v2.4.0-rc.1@q | v2.3.1 v2.3.0 | qk | v2.4.0 main@qk | yes
v2.3.0@n v2.3.1@km v2.4.0@qk | v2.4.0 v2.3.1 v2.3.0 | qk2 | v2.4.1 main@qk2 | yes
v2.2.0@a v2.3.0-rc.1@l v2.4.0-alpha.1@y | v2.2.0 | n2 | v2.3.0-rc.2 main@n2 | yes
v2.2.0@a v2.3.0-rc.1@l v2.4.0-alpha.1@y | v2.2.0 | n2 | v2.3.0 main@n2 | yes
v2.2.0@a v2.3.0-rc.1@l v2.4.0-alpha.1@q | v2.2.0 | q2 | v2.3.0-rc.2 main@q2 | no
v2.2.0@a v2.3.0-rc.1@l v2.4.0-alpha.1@q | v2.2.0 | q2 | v2.3.0-rc.2 v2.3@k | no
v2.2.0@a v2.3.0-rc.1@l v2.4.0-alpha.1@q | v2.2.0 | q2 | v2.3.0 main@q2 | no
v2.2.0@a v2.3.0-rc.1@l v2.4.0-alpha.1@q | v2.2.0 | q2 | v2.3.0 v2.3@k | no
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n | v2.4.0-alpha.1 main@n | no
v2.2.0@a v2.3.0-alpha.1@x | v2.2.0 | m | v2.4.0-alpha.1 main@m | no
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n | v2.4.0-alpha.1 v2.4@y | yes
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n | v2.4.0-beta.1 v2.4@y | yes
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n | v2.4.0-alpha.1 v2.4@n | no
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n | v2.4.0-beta.1 v2.4@n | no
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n2 | v2.4.0-alpha.1 v2.4@n | no
v2.3.0@n | v2.3.0 | n2 | v2.4.0-alpha.1 main@n2 | yes
v2.3.0@n v2.3.1-beta.1@n2 | v2.3.0 | n3 | v2.4.0-alpha.1 main@n3 | yes
v2.3.0@n | v2.3.0 | n2 | v2.4.0-alpha.1 v2.4@y | yes
v2.3.0@n | v2.3.0 | n2 | v2.3.1 v2.3@km | yes
v2.3.0@n | v2.3.0 | n2 | v2.3.1-rc.1 v2.3@km | yes
v2.3.0@n | v2.3.0 | n2 | v2.3.1 v2.3@k | no
v2.3.0@n | v2.3.0 | n2 | v2.3.1 v2.4@y | no
v2.3.0@n | v2.2.0 | n2 | v2.3.1 v2.3@km | no
v2.2.0@a v2.3.0-rc.1@l | v2.2.0 | n | v2.3.1 v2.3@km | no
v2.3.0@n v2.3.1@km | v2.3.1 v2.3.0 | n2 | v2.3.2 v2.3@km2 | yes
v2.3.0@n v2.3.1@km | v2.3.1 v2.3.0 | n2 | v2.3.2 v2.3@k | no
v2.3.0@n v2.3.1@km | v2.3.1 v2.3.0 | n2 | v2.3.2 main@n2 | no
v2.3.0@n v2.3.1@km | v2.3.1 v2.3.0 | n2 | v2.4.0-alpha.1 main@n2 | no
v2.3.0@n v2.3.1@km | v2.3.1 v2.3.0 | n2 | v2.4.0-alpha.1 v2.4@y | no
v2.3.0@n v2.3.1@km | v2.3.0 | n3 | v2.3.2 main@n3 | no
v2.3.0@n v2.3.1@km | v2.3.0 | n3 | v2.3.2 v2.3@n3 | yes
v2.3.0@n | v2.3.0 | l | v2.3.1 main@l | no
v2.2.0@a v2.2.1@h1 v2.3.0-alpha.1@x | v2.2.1 v2.2.0 | m | v2.3.0-alpha.2 v2.3@x2 | no
v2.2.0@a v2.2.1@h1 v2.3.0@n | v2.3.0 v2.2.1 v2.2.0 | n2 | v2.2.2-beta.1 v22_riphub@h2 | yes
v2.3.0@n | v2.3.0 | n2 | v2.3.1-beta.1 v2.3@km | yes
v2.3.0@n | v2.2.0 | n2 | v2.3.1-beta.1 v2.3@km | no
v2.3.0@n v2.3.1@km v2.4.0@qk | v2.4.0 v2.3.1 v2.3.0 | qk2 | v2.3.2-alpha.1 v2.3@km2 | yes
v2.3.0@n v2.3.1@km v2.4.0@qk | v2.4.0 v2.3.1 v2.3.0 | qk2 | v2.3.2-beta.1 v2.3@km2 | yes
v2.3.0@n v2.3.1@km v2.4.0@qk | v2.4.0 v2.3.1 v2.3.0 | qk2 | v2.3.2 v2.3@km2 | yes
v2.3.0@n v2.3.1@km v2.4.0@qk | v2.4.0 v2.3.1 v2.3.0 | qk2 | v2.3.2-beta.1 v2.3@k | no
v2.3.0@n v2.3.1@km v2.4.0@qk | v2.4.0 v2.3.1 v2.3.0 | qk2 | v2.3.2-beta.1 v2.3@bad | no
v2.3.0@n v2.3.1@km v2.4.0@qk | v2.4.0 v2.3.1 v2.3.0 | qk2 | v2.3.2-beta.1 main@qk2 | no
v2.3.0@n v2.3.1@km v2.4.0@qk | v2.3.0 v2.4.0 | qk2 | v2.3.2-beta.1 v2.3@km2 | yes
";

/// One line of the table, as the command or the workflow answers it.
#[derive(Debug)]
pub struct Road {
    pub tags: Vec<(&'static str, &'static str)>,
    pub published: Vec<&'static str>,
    pub main: &'static str,
    pub tag: &'static str,
    /// The branch the tag is made on and the commit it ends at.
    pub on: (&'static str, &'static str),
    pub taken: bool,
}

pub fn roads() -> Vec<Road> {
    let pair = |t: &'static str| t.split_once('@').unwrap();
    let lines = TABLE.trim().lines();
    lines
        .map(|line| {
            let part: Vec<&str> = line.split(" | ").collect();
            let (tag, on) = part[3].split_once(' ').unwrap();
            assert!(["yes", "no"].contains(&part[4]), "{line}");
            Road {
                tags: part[0].split(' ').map(pair).collect(),
                published: part[1].split(' ').collect(),
                main: part[2],
                tag,
                on: pair(on),
                taken: part[4] == "yes",
            }
        })
        .collect()
}

/// Makes the commits, all with one tree, and names each: `git` runs in the
/// checkout and answers what it printed. The first stands on `base`, if any.
pub fn history(
    git: impl Fn(&[&str]) -> String,
    tree: &str,
    base: Option<&str>,
) -> BTreeMap<&'static str, String> {
    let mut at: BTreeMap<&str, String> = BTreeMap::new();
    for commit in COMMITS.split_whitespace() {
        let (name, from) = commit.split_once(':').unwrap();
        let mut args = vec!["commit-tree", "-m", name];
        let from: Vec<&str> = from.split(',').filter(|p| !p.is_empty()).collect();
        for p in from.iter().map(|p| at[p].as_str()) {
            args.extend(["-p", p]);
        }
        if from.is_empty() {
            args.extend(base.iter().flat_map(|b| ["-p", *b]));
        }
        args.push(tree);
        let made = git(&args);
        at.insert(name, made);
    }
    at
}
