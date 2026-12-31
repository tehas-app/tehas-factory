//! What reads a kept workspace for a run: git's sending side, in a container
//! that has the workspace alone.
//!
//! The container holds no other folder of the host, so what the workspace's `.git`
//! says of another place finds nothing there. The host's git takes the pack that
//! comes out and reads nothing of that `.git`.
//!
//! There is no other way to read it: a host without the image finishes nothing.

use super::cmd::{Done, BOUND};
use std::path::Path;
use tehas_core::install::quoted;
use tehas_core::sandbox::{send_run, SendRun};

/// git's sending side: by the packs that lie in the folder and by no list of
/// packs, with git's own numbers for a pack. These words win over the
/// workspace's own config. The threads and their memory are few, since git else
/// starts one for each processor and the container holds 64 and
/// [`tehas_core::sandbox::READER_MIB`].
const SENDS: [&str; 24] = [
    "-c",
    "safe.directory=*",
    "-c",
    "core.multiPackIndex=false",
    "-c",
    "pack.threads=4",
    "-c",
    "pack.compression=-1",
    "-c",
    "core.compression=-1",
    "-c",
    "pack.window=10",
    "-c",
    "pack.depth=50",
    "-c",
    "pack.windowMemory=64m",
    "-c",
    "pack.deltaCacheSize=64m",
    "-c",
    "pack.allowPackReuse=true",
    "-c",
    "core.bigFileThreshold=512m",
    "upload-pack",
    "--strict",
];

/// The container of one run.
#[derive(Debug)]
pub struct Sandbox {
    /// The sandbox image, as the settings name it now.
    pub image: String,
    /// The account it runs as, `<uid>:<gid>`: the workspace's own.
    pub user: String,
    /// [`tehas_core::finish_folder::container`].
    pub name: String,
    /// The command that builds the image on this host.
    pub build: String,
}

impl Sandbox {
    /// Why the image cannot be used, from what docker said when asked for it.
    pub(super) fn unusable(&self, asked: &Done) -> Option<String> {
        if asked.ok() {
            return None;
        }
        let image = &self.image;
        Some(
            if asked.err.to_ascii_lowercase().contains("no such image") {
                format!(
                    "the sandbox image {image}, in which the workspace is read, is not on this host: build it with {}, then ask again",
                    self.build
                )
            } else {
                format!("docker could not say whether the sandbox image {image} is on this host")
            },
        )
    }
}

/// How the sending side is started.
#[derive(Debug)]
pub(super) enum Sender {
    Container(Sandbox),
    /// git itself, for the cases that ask what a run does with what it was sent.
    #[cfg(test)]
    Plain,
}

impl Sender {
    pub(super) fn container(&self) -> Option<&Sandbox> {
        match self {
            Sender::Container(c) => Some(c),
            #[cfg(test)]
            Sender::Plain => None,
        }
    }

    /// The words that start it for `workspace` with the host's `docker`, for the
    /// shell that git gives them to. git puts the folder it is to read behind them.
    pub(super) fn words(&self, docker: &str, workspace: &Path) -> String {
        match self {
            Sender::Container(c) => {
                let run = SendRun {
                    name: &c.name,
                    user: &c.user,
                    workspace: &workspace.display().to_string(),
                    image: &c.image,
                    seconds: BOUND.as_secs(),
                };
                let mut words = send_run(&run, &SENDS);
                // It is the first word, by its bare name.
                words[0] = docker.to_string();
                shell(&words)
            }
            #[cfg(test)]
            Sender::Plain => plain(),
        }
    }
}

fn shell<S: AsRef<str>>(words: &[S]) -> String {
    let all: Vec<String> = words.iter().map(|w| quoted(w.as_ref())).collect();
    all.join(" ")
}

#[cfg(test)]
pub(super) fn plain() -> String {
    format!("GIT_NO_LAZY_FETCH=1 git {}", shell(&SENDS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use tehas_core::sandbox::DOCKER;

    fn sandbox() -> Sandbox {
        Sandbox {
            image: "img".into(),
            user: "1000:1000".into(),
            name: "tehas-finish-7-41".into(),
            build: "/h/sandbox/build.sh".into(),
        }
    }

    /// The shell gives docker each word as it was, whatever the folder's name.
    #[test]
    fn each_word_comes_through_the_shell_as_it_is() {
        let at = "/h/it's $(touch x) `y`; *-7";
        let line = Sender::Container(sandbox()).words(DOCKER, Path::new(at));
        let out = Command::new("sh")
            .args(["-c", &format!("printf '%s\\n' {line}")])
            .output()
            .unwrap();
        let run = SendRun {
            name: "tehas-finish-7-41",
            user: "1000:1000",
            workspace: at,
            image: "img",
            seconds: 600,
        };
        let got = String::from_utf8(out.stdout).unwrap();
        let got: Vec<&str> = got.lines().collect();
        assert_eq!(got, send_run(&run, &SENDS));
        assert!(got.contains(&format!("{at}:{at}:ro").as_str()), "{got:?}");
        for word in [
            "core.multiPackIndex=false",
            "GIT_NO_LAZY_FETCH=1",
            "pack.threads=4",
        ] {
            assert!(got.contains(&word), "{word}: {got:?}");
        }
        assert_eq!(got[got.len() - 2..], ["upload-pack", "--strict"]);
    }

    #[test]
    fn an_image_that_is_not_there_is_told_from_a_docker_that_does_not_answer() {
        let said = |status, err: &str| {
            sandbox().unusable(&Done {
                status,
                out: String::new(),
                err: err.into(),
                ours: None,
            })
        };
        assert_eq!(said(Some(0), ""), None);
        let gone = said(Some(1), "Error response from daemon: No such image: img").unwrap();
        assert!(gone.contains("img"), "{gone}");
        assert!(gone.contains("build it with /h/sandbox/build.sh"), "{gone}");
        for none in [
            said(Some(1), "Cannot connect to the Docker daemon"),
            said(None, "it did not end"),
        ] {
            let none = none.unwrap();
            assert!(none.contains("docker could not say"), "{none}");
        }
    }
}
