//! What a plugin `requires` of tehas, held to the tehas that runs it (#4145).
//! The check fails closed: a need tehas cannot show it meets leaves the
//! plugin off, with the reason said. Industry and its annexes check their
//! own parts; tehas reads their needs only for their shape, in the reader.
//!
//! A need `<major>.<minor>` is met by a tehas of the same major at that
//! minor or a later one, a pre-release of it included: `2.1` is met by
//! `v2.1.0-beta.1`, `v2.1.3` and `v2.4.0`, and not by `v2.0.1` or `v3.0.0`.

use super::manifest::Required;

/// The part of [`super::manifest::PARTS`] tehas checks itself.
pub const TEHAS: &str = "tehas";

/// The `<major>.<minor>` of a release as `docs/version.txt` names it: its
/// first line, such as `v2.1.0-alpha.2+abc1234`, read up to the `+`. None
/// when it names no `v<major>.<minor>.<patch>` release, such as a bare
/// commit.
pub fn line_of(version_txt: &str) -> Option<(u32, u32)> {
    let first = version_txt.lines().next().unwrap_or("").trim();
    let tag = first.split('+').next().unwrap_or("");
    let release = tag.strip_prefix('v')?;
    let numbers = release.split_once('-').map_or(release, |(n, _)| n);
    let parts: Vec<&str> = numbers.split('.').collect();
    let whole = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    if parts.len() != 3 || !parts.iter().all(|p| whole(p)) {
        return None;
    }
    Some((parts[0].parse().ok()?, parts[1].parse().ok()?))
}

/// Why the plugin is left off for what it requires of tehas, or None when
/// it requires nothing of tehas or the running tehas meets it. `running` is
/// [`line_of`] the host's `docs/version.txt`.
pub fn tehas_unmet(requires: &[Required], running: Option<(u32, u32)>) -> Option<String> {
    let need = requires.iter().find(|r| r.part == TEHAS)?;
    let wanted = format!("requires tehas {}.{}", need.major, need.minor);
    match running {
        None => Some(format!(
            "it {wanted}, and this tehas names no release in docs/version.txt"
        )),
        Some((major, minor)) if major != need.major || minor < need.minor => {
            Some(format!("it {wanted}, and this tehas is {major}.{minor}"))
        }
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn need(part: &str, major: u32, minor: u32) -> Required {
        Required {
            part: part.into(),
            major,
            minor,
        }
    }

    #[test]
    fn the_line_of_a_release_is_its_major_and_minor() {
        assert_eq!(line_of("v2.1.0-alpha.2+abc1234\n"), Some((2, 1)));
        assert_eq!(line_of("v2.0.1\n"), Some((2, 0)));
        assert_eq!(line_of("v10.20.30-rc.1"), Some((10, 20)));
        for none in [
            "", "abc1234", "2.1.0", "v2.1", "v2.1.x", "v2..0", "\nv2.1.0",
        ] {
            assert_eq!(line_of(none), None, "{none:?}");
        }
    }

    #[test]
    fn a_need_of_tehas_is_met_by_its_major_at_that_minor_or_later() {
        let r = [need("tehas", 2, 1)];
        assert_eq!(tehas_unmet(&r, Some((2, 1))), None);
        assert_eq!(tehas_unmet(&r, Some((2, 4))), None);
        assert_eq!(
            tehas_unmet(&r, Some((2, 0))).as_deref(),
            Some("it requires tehas 2.1, and this tehas is 2.0")
        );
        assert_eq!(
            tehas_unmet(&r, Some((3, 0))).as_deref(),
            Some("it requires tehas 2.1, and this tehas is 3.0")
        );
    }

    #[test]
    fn a_need_of_tehas_fails_closed_when_tehas_names_no_release() {
        assert_eq!(
            tehas_unmet(&[need("tehas", 2, 1)], None).as_deref(),
            Some("it requires tehas 2.1, and this tehas names no release in docs/version.txt")
        );
    }

    #[test]
    fn only_a_need_of_tehas_is_checked_here() {
        let r = [need("industry", 9, 9), need("obeya", 9, 9)];
        assert_eq!(tehas_unmet(&r, None), None);
        assert_eq!(tehas_unmet(&[], Some((2, 1))), None);
    }
}
