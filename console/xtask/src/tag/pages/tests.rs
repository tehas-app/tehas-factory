//! The read of the list of releases, with a stand-in for gh that takes the one
//! line the read writes.

use super::super::tests::Remote;
use super::*;
use std::process::Command;

/// The list is read from every page of it, the drafts left out, and one line that
/// is no release is no answer. The bytes are those of the answer a host gets.
#[test]
fn the_list_of_releases_is_every_published_page_and_is_weighed_as_it_is_sent() {
    let r = Remote::new();
    let release = |tag: &str, draft: bool, body: &str| {
        format!(
            r#"{{"id":7,"tag_name":"{tag}","name":null,"draft":{draft},"prerelease":true,"html_url":"https://github.com/a/b/releases/tag/{tag}","body":{body},"assets":[{{"name":"f.gz","size":70000,"url":"u"}}]}}"#
        )
    };
    r.write(
        "p1",
        &format!(
            "[{},{}]",
            release("v2", false, r#""a\nb""#),
            release("v3", true, "null")
        ),
    );
    r.write("p2", &format!("[{}]", release("v1", false, "null")));
    r.exe(
        "bin/gh",
        "#!/bin/sh\n[ \"$1 $2 $3\" = 'api --paginate --jq' ] || exit 2\n[ \"$5\" = 'repos/a/b/releases?per_page=100' ] || exit 3\ncd \"$(dirname \"$0\")/..\" && jq -r \"$4\" p1 p2\n",
    );
    let out = Command::new(r.at("bin/gh"))
        .args(asked("a/b"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let out = String::from_utf8(out.stdout).unwrap();
    let list = read(&out).unwrap();
    let tags: Vec<&str> = list.iter().map(|r| r.tag.as_str()).collect();
    assert_eq!(tags, ["v2", "v1"]);
    assert_eq!((list[0].notes.as_str(), list[0].files.len()), ("a\nb", 1));
    // By hand: the names of the nine fields and the values of each, with the
    // head of every text, number and list.
    let fields: usize = [
        "id",
        "tag",
        "title",
        "draft",
        "prerelease",
        "published",
        "notes",
        "files",
        "link",
    ]
    .map(|f| f.len() + 1)
    .iter()
    .sum();
    let link = 2 + "https://github.com/a/b/releases/tag/v1".len();
    let file = 1 + (1 + 4) + (1 + 4) + (1 + 4) + 5;
    let one = 1 + fields + (1 + 1) + (1 + 2) + 1 + 1 + 1 + 5 + 1 + (1 + file) + link;
    assert_eq!(size(&list).unwrap(), 64 + 1 + 2 * one + 3);
    // The page that a tag adds is weighed beside them, each byte of it.
    let left_with = |n| free(list.clone(), "a/b", "v3.0.0", &"x".repeat(n)).unwrap();
    let left = (LIST_MAX - size(&list).unwrap()) as i64;
    assert_eq!(left - left_with(300), 792);
    assert_eq!(left_with(1000) - left_with(11_000), 10_000);
    for bad in [
        "{}",
        "[7]",
        "<html>",
        "",
        &out.replace("\"body\"", "\"text\""),
    ] {
        assert_eq!(read(&format!("{bad}\n")), None, "{bad}");
    }
    assert_eq!(read(""), Some(vec![]));
}
