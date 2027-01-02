//! `tehasbot adapter-token`, `tehasbot git-credential`, `tehas adapter check` and `console ids record` end
//! to end: the GitHub App's installation token, made from a signed JWT and
//! kept until 10 minutes are left (console/ops/src/github.rs). openssl and
//! curl are stubs: no key is read, no network is asked. The rules of the
//! token's parts are beside the code.

mod common;

use common::*;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use tehas_core::home::{State, TokenDir};
use tehas_core::time::now;

/// dgst signs with a fixed signature, unless SIGN_FAILS, where it says what openssl says of
/// a key that it cannot read; the stub records the key it was given.
const OPENSSL: &str = r#"case "$1" in
dgst) cat >/dev/null
  if [ -n "${SIGN_FAILS:-}" ]; then echo "Could not find private key from madeUp01" >&2; exit 1; fi
  printf "signature" ;;
esac"#;

/// Its config on standard input, where the bearer goes, is kept in
/// `calls/auth`, apart from the arguments the stub records. The token
/// exchange answers a token that runs out in an hour, its word counted in
/// `$T/mints`, unless CURL_FAILS or CURL_ANSWER says otherwise; an answer
/// also names the repository the token was given, with that repository's
/// own id (acme/widget 123456, acme/releases 654321), as GitHub's does; the
/// repository list names acme/widget, or a full page of others first when
/// REPOS_PAGED; the URL of a later page of it is kept in `calls/pages`.
/// With INSTALL_404 the installation lookup answers GitHub's 404, an App
/// not installed on the repository.
/// With APP_HELD naming the permissions one installation holds, a mint
/// whose body asks a permission beyond them is refused with curl's own
/// exit for a refused answer, as GitHub refuses one it was never given
/// (#5118).
const CURL: &str = r#"case " $* " in *" -K - "*) cat >>"$T/calls/auth" ;; esac
[ -z "${CURL_FAILS:-}" ] || exit 22
case "$*" in
*access_tokens*)
  if [ -n "${APP_HELD:-}" ]; then
    all=$*
    body=${all#*--data }
    body=${body%% *}
    perms=
    case "$body" in *'"permissions":{'*)
      perms=${body#*\"permissions\":\{}
      perms=${perms%%\}*} ;;
    esac
    for pair in ${perms//,/ }; do
      k=${pair%%:*}
      k=${k//\"/}
      case " $APP_HELD " in *" $k "*) ;; *) exit 22 ;; esac
    done
  fi
  if [ -n "${CURL_ANSWER:-}" ]; then printf "%s" "$CURL_ANSWER"; else
  n=$(($(cat "$T/mints" 2>/dev/null || echo 0) + 1)); echo "$n" >"$T/mints"
  # The answer names the repository the token was given, each with its own
  # id, as GitHub's does.
  repos=
  case "$*" in *'"repositories":['*)
    all=$*
    name=${all#*\"repositories\":\[\"}
    name=${name%%\"*}
    case "$name" in widget) id=123456 ;; releases) id=654321 ;; *) id=999999 ;; esac
    repos=",\"repositories\":[{\"id\":$id,\"full_name\":\"acme/$name\"}]" ;;
  esac
  printf "{\"token\":\"ghs_fresh%s\",\"expires_at\":\"%s\"%s}" "$n" "$(date -u -d "+1 hour" +%FT%TZ)" "$repos"; fi ;;
*/repos/*/installation*) if [ -n "${INSTALL_404:-}" ]; then echo "curl: (22) The requested URL returned error: 404" >&2; exit 22; fi
  if [ -n "${INSTALL_ANSWER:-}" ]; then printf "%s" "$INSTALL_ANSWER"; else printf '{"id":174742089,"account":{"login":"acme"},"permissions":{"contents":"write","pull_requests":"write","issues":"read"}}'; fi ;;
*/app) printf "{\"slug\":\"tehas-app-bot\"}" ;;
*/users/tehas-app-bot%5Bbot%5D) [ -z "${USERS_DOWN:-}" ] || exit 22
  printf "{\"login\":\"tehas-app-bot[bot]\",\"id\":903}" ;;
# The log holds each argument from its last space on, a trimmed view the
# test reads for the page's query alone; this match is what holds the
# request to GitHub's path, as it sees all of curl's arguments.
# GitHub answers each repository with the id it has of its own, and the
# reach read wants the id of the one it names (#3437).
*installation/repositories*page=2*) printf '%s\n' "${*##* }" >>"$T/calls/pages"
  printf "{\"repositories\":[{\"id\":123456,\"full_name\":\"acme/widget\"}]}" ;;
*installation/repositories*) if [ -n "${REPOS_PAGED:-}" ]; then
  printf "{\"repositories\":[%s]}" "$(seq -f "{\"full_name\":\"acme/r%g\"}" 1 100 | paste -sd,)"
  else printf "{\"repositories\":[{\"id\":123456,\"full_name\":\"acme/widget\"}]}"; fi ;;
esac"#;

const APP: &[&str] = &["TEHAS_REPO=acme/widget", "TEHAS_ADAPTER_APP_ID=5452597"];

fn host(name: &str) -> World {
    let w = World::new(&format!("github-app-{name}"));
    w.stub("openssl", OPENSSL);
    w.stub("curl", CURL);
    reset(&w);
    w
}

/// No state but the app's installation and login, the app's key in place
/// with mode 600, no token kept, and nothing called yet.
fn reset(w: &World) {
    w.clear_calls();
    for gone in [
        w.at().state_dir(),
        w.t().join("home/.config"),
        w.t().join("mints"),
    ] {
        let _ = fs::remove_dir_all(&gone);
        let _ = fs::remove_file(&gone);
    }
    fs::create_dir_all(w.t().join("home/.config/tehas")).unwrap();
    fs::write(key(w), "a key\n").unwrap();
    fs::set_permissions(key(w), fs::Permissions::from_mode(0o600)).unwrap();
    w.set_env(&[]);
    let dir = app_dir(w);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("installation"), "acme 174742089\n").unwrap();
    fs::write(w.at().state(State::BotLogin), "tehas-app-bot[bot]\n").unwrap();
    w.instance(APP);
}

fn app_dir(w: &World) -> PathBuf {
    w.at().token_dir(TokenDir::App)
}

fn kept_file(w: &World) -> PathBuf {
    app_dir(w).join("token")
}

fn kept(w: &World) -> String {
    fs::read_to_string(kept_file(w))
        .unwrap()
        .trim_end()
        .to_string()
}

fn key(w: &World) -> PathBuf {
    w.t().join("home/.config/tehas/adapter-app.pem")
}

/// A kept token, `word`, that runs out `left` seconds from now.
fn keep(w: &World, left: i64, word: &str) {
    fs::write(app_dir(w).join("user"), "tehas-bot[bot]\n").unwrap();
    fs::write(kept_file(w), format!("{word}\n")).unwrap();
    fs::write(
        app_dir(w).join("token.expires"),
        format!("{}\n", now() + left),
    )
    .unwrap();
}

fn token_cmd(words: &str) -> String {
    format!(
        "{} adapter-token {words}",
        root().join("bin/tehasbot").display()
    )
}

fn token(w: &World, words: &str) -> Run {
    w.sh(&token_cmd(words))
}

fn mints(w: &World) -> usize {
    w.calls("curl")
        .lines()
        .filter(|l| l.contains("access_tokens"))
        .count()
}

/// The claims of the first JWT that matter here: the app it names and its
/// times, read with serde_json from the payload of the bearer the curl stub
/// kept on `calls/auth`.
fn jwt_claims(w: &World) -> (String, i64, i64) {
    let auth = w.calls("auth");
    let bearer = auth
        .lines()
        .next()
        .expect("a bearer line")
        .split("Bearer ")
        .nth(1)
        .expect("the bearer");
    let payload = bearer.split('.').nth(1).expect("the payload part");
    let claims: Value =
        serde_json::from_slice(&b64url_decode(payload)).expect("the payload is JSON");
    let iss = claims["iss"].as_str().expect("the issuer").to_string();
    let iat = claims["iat"].as_i64().expect("the issue time");
    let exp = claims["exp"].as_i64().expect("the expiry");
    (iss, iat, exp)
}

/// base64url, the way a JSON Web Token writes a part, back to bytes.
/// `tehas_core::file` owns the other direction.
fn b64url_decode(word: &str) -> Vec<u8> {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = Vec::new();
    let mut value = 0u32;
    let mut bits = 0;
    for c in word.bytes() {
        let six = LETTERS
            .iter()
            .position(|&l| l == c)
            .expect("not a base64url letter") as u32;
        value = (value << 6) | six;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((value >> bits) as u8);
        }
    }
    out
}

/// The settings loaded as a login shell loads them, then `console ids record`.
fn ids_record(w: &World) -> Run {
    let r = root();
    w.sh(&format!(
        ". '{0}/lib/config.sh' && . '{0}/lib/adapter-app.sh' && tehas_load && \"$TEHAS_CONSOLE\" ids record",
        r.display()
    ))
}

#[test]
fn the_key_is_tehas_github_app_key_from_the_environment_else_the_installed_one() {
    let w = host("key");
    token(&w, "");
    has(
        &w.calls("openssl"),
        &format!("dgst -sha256 -sign {}", key(&w).display()),
    );
    reset(&w);
    let elsewhere = w.t().join("elsewhere.pem");
    fs::write(&elsewhere, "another key\n").unwrap();
    w.set_env(&[&format!("TEHAS_ADAPTER_APP_KEY={}", elsewhere.display())]);
    token(&w, "");
    w.set_env(&[]);
    has(
        &w.calls("openssl"),
        &format!("dgst -sha256 -sign {}", elsewhere.display()),
    );
}

#[test]
fn with_no_token_kept_one_is_made_kept_with_mode_600_and_printed() {
    let w = host("fresh");
    // The mint of the host is held to the record too: the store must
    // answer, and a fresh one answers none, which refuses nothing
    // (tehas-app/tehas-factory#5226).
    w.store_home();
    let r = token(&w, "");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "ghs_fresh");
    // With no adapter host asked, the App mints in this process and a
    // line on standard error says so before the token (#5226).
    has(
        &r.out,
        "no adapter host is asked, so the adapter's app mints the token in this process for acme/widget alone, with every permission it holds",
    );
    assert_eq!(kept(&w), r.out.lines().last().unwrap_or_default());
    let mode = fs::metadata(kept_file(&w)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let curl = w.calls("curl");
    has(&curl, "-X POST");
    has(&curl, "/app/installations/174742089/access_tokens");
    has(&curl, &format!("{}app/", adapter_words::API));
    // One JWT for the mint, one for GET /app, which says whether the app was
    // renamed since its login was kept, and the new token for the user id of
    // that login, looked at once.
    assert_eq!(w.calls("auth").lines().count(), 3);
    has(w.calls("auth").lines().last().unwrap(), "Bearer ghs_fresh1");
    has(
        &r.out,
        "tehas: tehas-app-bot[bot] is recorded with the user id 903, as the code host gives it",
    );

    // The JWT goes to curl on standard input, never on its command line.
    has(&w.calls("auth"), "header = \"Authorization: Bearer ");
    lacks(&curl, "Bearer");
    lacks(&curl, "Authorization");
    lacks(&w.calls("openssl"), "Bearer");

    // The JWT names the app and lasts at most ten minutes.
    let (iss, iat, exp) = jwt_claims(&w);
    assert_eq!(iss, "5452597");
    assert!(exp - iat <= 600, "the JWT lasts {exp} - {iat} seconds");
    assert!(iat <= now(), "the JWT is issued later than now");
}

#[test]
fn a_kept_token_with_more_than_10_minutes_left_is_printed_and_nothing_is_asked() {
    let w = host("kept");
    keep(&w, 3000, "ghs_kept");
    let r = token(&w, "");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "ghs_kept");
    assert_eq!(w.calls("curl"), "");
}

#[test]
fn a_kept_token_with_less_than_10_minutes_left_is_made_again() {
    let w = host("again");
    // The mint of the host is held to the record too: the store must
    // answer, and a fresh one answers none, which refuses nothing
    // (tehas-app/tehas-factory#5226).
    w.store_home();
    keep(&w, 300, "ghs_kept");
    let r = token(&w, "");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "ghs_fresh");
    assert_eq!(mints(&w), 1);
}

#[test]
fn an_exchange_that_fails_prints_no_token_keeps_the_old_one_and_says_why() {
    let w = host("fails");
    keep(&w, 300, "ghs_kept");
    w.set_env(&["CURL_FAILS=1"]);
    let r = token(&w, "");
    assert_eq!(r.rc, 1, "{}", r.out);
    lacks(&r.out, "ghs_");
    has(
        &r.out,
        "the code host did not give the app a token for installation 174742089",
    );
    assert_eq!(kept(&w), "ghs_kept");
}

#[test]
fn an_answer_with_no_token_or_no_expiry_is_a_failure_and_nothing_is_kept() {
    let w = host("answer");
    for answer in [
        r#"{"message":"Bad credentials"}"#,
        r#"{"token":"ghs_x"}"#,
        r#"{"token":"ghs_x","expires_at":"soon"}"#,
        "not json",
    ] {
        reset(&w);
        w.set_env(&[&format!("CURL_ANSWER={answer}")]);
        let r = token(&w, "");
        assert_eq!(r.rc, 1, "{answer}: {}", r.out);
        has(&r.out, "held no token and expiry");
        assert!(!kept_file(&w).exists(), "{answer}");
    }
}

#[test]
fn no_readable_key_asks_nothing_of_github() {
    let w = host("nokey");
    fs::remove_file(key(&w)).unwrap();
    let r = token(&w, "");
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!(
            "the key of the adapter's app is not readable at {}",
            key(&w).display()
        ),
    );
    assert_eq!(w.calls("curl"), "");
}

#[test]
fn a_key_that_cannot_sign_asks_nothing_of_github() {
    let w = host("nosign");
    w.set_env(&["SIGN_FAILS=1"]);
    let r = token(&w, "");
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "could not be signed");
    lacks(&r.out, "madeUp01");
    assert_eq!(w.calls("curl"), "");
}

#[test]
fn an_instance_with_no_app_is_exit_78_and_asks_nothing() {
    let w = host("noapp");
    w.instance(&["TEHAS_REPO=acme/widget"]);
    let r = token(&w, "");
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(w.calls("curl"), "");
}

#[test]
fn check_says_the_account_and_the_installation_and_mints_nothing() {
    let w = host("check");
    let r = token(&w, "--check");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "app 5452597, installation 174742089, acting as tehas-app-bot[bot]",
    );
    has(&r.out, "installed here on acme/widget");
    lacks(&r.out, "ghs_");
    lacks(&w.calls("curl"), "access_tokens");
    // The ask carries the app's own JWT, never a minted token.
    has(&w.calls("auth"), "header = \"Authorization: Bearer eyJ");
}

#[test]
fn tehas_adapter_check_is_the_same_check_under_its_public_name() {
    let w = host("public");
    let r = w.tehas("adapter", &["check"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "acting as tehas-app-bot[bot]");
    has(&r.out, "installed here on acme/widget");
    lacks(&r.out, "ghs_");
}

/// The check ends 78 for a protection of a plugin unit though the token's
/// answers passed, and says it with an upstream named too, where it asks
/// the app nothing.
#[test]
fn tehas_adapter_check_ends_78_where_the_operator_did_not_start_for_its_protections() {
    let w = host("fences");
    let records = w.t().join("etc/tehas/instances");
    fs::create_dir_all(&records).unwrap();
    let instance = w.t().join("instance");
    fs::write(
        records.join("0a1b2c3d"),
        format!("{}\n", instance.display()),
    )
    .unwrap();
    let etc = format!("BOOTSTRAP_ETC={}", w.t().join("etc").display());
    w.set_env(&[&etc]);
    let said = "tehas-op-0a1b2c3d.service: it ended at its start";
    let status = |code: u8| {
        w.stub(
            tehas_core::testing::SYSTEMCTL_BIN,
            &format!("case \"$*\" in *tehas-op-*MainPID*) echo MainPID=0; echo ExecMainStatus={code}; echo NoNewPrivileges=yes; echo PrivateNetwork=yes ;; *) exit 1 ;; esac"),
        );
    };
    for (code, rc) in [(0, 0), (77, 78)] {
        status(code);
        w.instance(&[APP[0], APP[1], "TEHAS_PLUGIN=on"]);
        let r = w.tehas("adapter", &["check"]);
        assert_eq!(r.rc, rc, "{}", r.out);
        has(&r.out, "installed here on acme/widget");
        assert_eq!(r.out.contains(said), rc == 78, "{}", r.out);
    }
    w.instance(&[
        APP[0],
        "TEHAS_PLUGIN=on",
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org:8443",
        "TEHAS_ADAPTER_UPSTREAM_SPKI=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key",
    ]);
    let r = w.tehas("adapter", &["check"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, said);
}

/// The check asks whether this host is a container, by the file systemd
/// writes there: a container is told to nest and has root's step for an
/// adapter host whose mounts were refused, and a plain host, where neither
/// helps, is told where to read what was refused.
#[test]
fn tehas_adapter_check_tells_a_container_from_a_plain_host() {
    let w = host("container");
    let records = w.t().join("etc/tehas/instances");
    let mark = w.t().join("boot/systemd/container");
    fs::create_dir_all(&records).unwrap();
    fs::create_dir_all(mark.parent().unwrap()).unwrap();
    let instance = w.t().join("instance");
    let record = format!("{}\n", instance.display());
    fs::write(records.join("0a1b2c3d"), record).unwrap();
    let etc = format!("BOOTSTRAP_ETC={}", w.t().join("etc").display());
    let run = format!("BOOTSTRAP_RUN={}", w.t().join("boot").display());
    w.set_env(&[&etc, &run]);
    w.instance(&[APP[0], APP[1], "TEHAS_PLUGIN=on"]);
    w.stub(
        tehas_core::testing::SYSTEMCTL_BIN,
        "echo MainPID=0; echo ExecMainStatus=226; echo NoNewPrivileges=yes; echo PrivateNetwork=yes",
    );
    for container in [false, true] {
        if container {
            fs::write(&mark, "lxc\n").unwrap();
        }
        let r = w.tehas("adapter", &["check"]);
        assert_eq!(r.rc, 78, "{}", r.out);
        has(
            &r.out,
            "tehas-ad-0a1b2c3d.service: it is down with status 226",
        );
        assert_eq!(r.out.contains("allows nesting"), container, "{}", r.out);
        assert_eq!(r.out.contains("\nRoot's step:"), container, "{}", r.out);
        let restart = "then restart tehas-ad-0a1b2c3d.service";
        assert_eq!(r.out.contains(restart), !container, "{}", r.out);
    }
}

#[test]
fn tehas_adapter_check_says_that_two_ids_of_the_app_differ_and_checks_the_new_one() {
    let w = host("two-ids");
    for (old, said) in [("5452598", true), ("5452597", false)] {
        let line = format!("TEHAS_GITHUB_APP_ID={old}");
        w.instance(&[APP[0], APP[1], &line]);
        let r = w.tehas("adapter", &["check"]);
        assert_eq!(r.rc, 0, "{}", r.out);
        has(&r.out, "app 5452597, installation 174742089");
        let differ = "TEHAS_GITHUB_APP_ID and TEHAS_ADAPTER_APP_ID are both set and differ: TEHAS_ADAPTER_APP_ID is used";
        assert_eq!(r.out.contains(differ), said, "{}", r.out);
        lacks(&r.out, "5452598");
    }
}

#[test]
fn check_of_an_installation_that_is_not_there_is_exit_1_and_says_install() {
    let w = host("absent");
    w.set_env(&["INSTALL_ANSWER={}"]);
    let r = token(&w, "--check");
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "the app is not installed here on acme/widget");
}

#[test]
fn check_names_every_permission_the_cycle_needs_and_the_installation_lacks() {
    let w = host("lacking");
    w.set_env(&[
        "INSTALL_ANSWER={\"id\":7,\"account\":{\"login\":\"acme\"},\"permissions\":{\"contents\":\"read\"}}",
    ]);
    let r = token(&w, "--check");
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "lacking contents write: the installation holds read",
    );
    has(
        &r.out,
        "lacking pull_requests write: the installation holds none",
    );
    has(&r.out, "lacking issues read: the installation holds none");
    has(&r.out, "installed here on acme/widget");
    lacks(&r.out, "lacking metadata");
}

#[test]
fn check_with_no_key_to_sign_answers_one_and_asks_curl_nothing() {
    let w = host("nokey");
    fs::remove_file(key(&w)).unwrap();
    let r = token(&w, "--check");
    assert_eq!(r.rc, 1, "{}", r.out);
    lacks(&w.calls("curl"), "/repos/acme/widget/installation");
}

#[test]
fn an_argument_it_does_not_know_is_exit_64() {
    let w = host("usage");
    assert_eq!(token(&w, "--print").rc, 64);
    assert_eq!(token(&w, "--check extra").rc, 64);
}

/// An installed home: a shell that sources its env.sh gives git the helper
/// of lib/adapter-app.sh. `git credential <verb>` there, as a push asks it.
fn git_credential(w: &World, verb: &str, asked: &str) -> Run {
    let home = w.at().root().to_path_buf();
    for (from, to) in [
        ("lib/config.sh", "lib/config.sh"),
        ("lib/paths.sh", "lib/paths.sh"),
        ("lib/adapter-app.sh", "lib/adapter-app.sh"),
        ("host/env.sh", "env.sh"),
        ("bin/tehasbot", "bin/tehasbot"),
    ] {
        fs::create_dir_all(home.join(to).parent().unwrap()).unwrap();
        fs::copy(root().join(from), home.join(to)).unwrap();
    }
    w.sh(&format!(
        ". \"$TEHAS_HOME/env.sh\"; printf '{asked}' | GIT_TERMINAL_PROMPT=0 git credential {verb} 2>\"$T/git-said\""
    ))
}

fn git_said(w: &World) -> String {
    fs::read_to_string(w.t().join("git-said")).unwrap()
}

#[test]
fn the_hosts_git_gets_the_kept_token_from_tehasbot_and_runs_no_gh() {
    let w = host("git-kept");
    keep(&w, 3000, "ghs_kept");
    let r = git_credential(&w, "fill", r"protocol=https\nhost=github.com\n\n");
    assert_eq!(r.rc, 0, "{}{}", r.out, git_said(&w));
    has(&r.out, "username=x-access-token");
    has(&r.out, "password=ghs_kept");
    lacks(&git_said(&w), "ghs_");
    assert_eq!(w.calls("curl"), "");
    // Another site gets no token, and none is made for it.
    let r = git_credential(&w, "fill", r"protocol=https\nhost=evil.example\n\n");
    assert_ne!(r.rc, 0);
    lacks(&r.out, "ghs_");
    assert_eq!(w.calls("curl"), "");
    // git tells the helper to drop a login it was refused: nothing changes.
    let asked = r"protocol=https\nhost=github.com\nusername=x\npassword=y\n\n";
    for verb in ["approve", "reject"] {
        let r = git_credential(&w, verb, asked);
        assert_eq!(r.rc, 0, "{}", r.out);
        assert_eq!(git_said(&w), "", "{verb}");
        assert_eq!(kept(&w), "ghs_kept", "{verb}");
    }
    assert!(!w.t().join("denied").exists(), "a denied program ran");
    w.no_gh_ran();
}

#[test]
fn the_hosts_git_gets_no_answer_when_no_token_can_be_had() {
    let w = host("git-none");
    keep(&w, 300, "ghs_old");
    w.set_env(&["CURL_FAILS=1"]);
    let r = git_credential(&w, "fill", r"protocol=https\nhost=github.com\n\n");
    assert_ne!(r.rc, 0);
    lacks(&r.out, "password=");
    has(&git_said(&w), "did not give the app a token");
    lacks(&git_said(&w), "ghs_");
    let bot = root().join("bin/tehasbot");
    let ask = format!(
        "printf 'protocol=https\\nhost=github.com\\n' | {} git-credential get 2>/dev/null",
        bot.display()
    );
    let r = w.sh(&ask);
    assert_eq!((r.rc, r.out.as_str()), (1, ""));
}

#[test]
fn two_commands_at_once_make_one_token() {
    let w = host("two");
    // The mint of the host is held to the record too: the store must
    // answer, and a fresh one answers none, which refuses nothing
    // (tehas-app/tehas-factory#5226).
    w.store_home();
    let cmd = token_cmd("");
    w.sh(&format!("{cmd} >\"$T/a\" & {cmd} >\"$T/b\" & wait"));
    assert_eq!(mints(&w), 1);
    let a = fs::read_to_string(w.t().join("a")).unwrap();
    assert_eq!(a, fs::read_to_string(w.t().join("b")).unwrap());
}

// On a first install the shim is not in place yet, so gh has no token unless
// the record makes one from the app's key (#1714).
/// tehas-app/tehas-factory#5522: with no adapter program beside the console
/// or in the home, the record starts no gh, makes no token, records
/// nothing, and its refusal names the adapter host's install as the cure.
#[test]
fn ids_record_with_no_adapter_program_refuses_with_78_naming_the_cure_and_asks_gh_nothing() {
    let w = host("ids-no-adapter");
    // The law is that gh is asked nothing: the denied recorder of the PATH
    // stands for it, records any run and fails it, and the host's end
    // checks the record of denied runs.
    let mut lines = APP.to_vec();
    lines.push("TEHAS_ALLOWED_LABELERS=alice");
    w.instance(&lines);
    let _ = fs::remove_file(w.at().state(State::AccountIds));
    let r = ids_record(&w);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        &format!("tehas: ids record: {}", tehas_ops::ids::NO_ADAPTER),
    );
    w.no_gh_ran();
    assert_eq!(w.calls("curl"), "", "no token was made");
    assert!(!w.at().state(State::AccountIds).exists());
}

/// The body of the host's own ask: its repository, no permission.
const HOST_ASK: &str = r#"{"repositories":["widget"]}"#;

/// The body of each mint curl was asked for, in order: the word after
/// `--data` on its line.
fn mint_bodies(w: &World) -> Vec<String> {
    w.calls("curl")
        .lines()
        .filter(|l| l.contains("access_tokens"))
        .map(|l| {
            l.split_once("--data ")
                .and_then(|(_, rest)| rest.split(' ').next())
                .unwrap_or("")
                .to_string()
        })
        .collect()
}

// #3338 and #5118: the tokens that may not get what the installation
// holds are narrowed. The host's own token — the one the gh shim, the
// dispatcher, the cycle supervisor and the console ask for with no flag,
// and the setup check mints — asks no permission: the App's own are
// its bound, and an ask naming more would leave an App made with fewer
// without any token at all.
#[test]
fn the_hosts_own_token_names_its_repository_and_no_permission() {
    let w = host("asks-nothing");
    // The mint of the host is held to the record too: the store must
    // answer, and a fresh one answers none, which refuses nothing
    // (tehas-app/tehas-factory#5226).
    w.store_home();
    let r = token(&w, "");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(mint_bodies(&w), [HOST_ASK]);
}

#[test]
fn the_hosts_own_token_mints_on_an_app_that_holds_less_than_the_table() {
    // GitHub answers a mint that asks a permission the installation was
    // never given with a refusal and no token ("the permissions requested
    // are not granted to this installation", #5118). The stub enforces
    // that rule against the installation named in APP_HELD: the setup
    // check, which mints the host's own token, must pass on an App made
    // without Actions, Checks and commit statuses.
    let w = host("held");
    // The mint of the host is held to the record too: the store must
    // answer, and a fresh one answers none, which refuses nothing
    // (tehas-app/tehas-factory#5226).
    w.store_home();
    w.set_env(&["APP_HELD=contents issues pull_requests metadata"]);
    let r = token(&w, "");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(mint_bodies(&w), [HOST_ASK]);
}

#[test]
fn each_flag_mints_its_callers_body_and_the_hosts_own_names_no_permission() {
    let w = host("each-flag");
    // A narrowed mint is held to the project's id on record: a home with
    // no record yet holds the token of a narrowed ask.
    w.store_home();
    for words in ["", "--cycle", "--session", "--read", "--lend"] {
        let r = token(&w, words);
        assert_eq!(r.rc, 0, "{words}: {}", r.out);
    }
    assert_eq!(
        mint_bodies(&w),
        [
            HOST_ASK,
            r#"{"repositories":["widget"],"permissions":{"contents":"write","pull_requests":"write","issues":"read"}}"#,
            r#"{"repositories":["widget"],"permissions":{"contents":"write","pull_requests":"write","issues":"read"}}"#,
            r#"{"repositories":["widget"],"permissions":{"contents":"read","issues":"read","pull_requests":"read"}}"#,
            r#"{"repositories":["widget"],"permissions":{"contents":"write","pull_requests":"write","issues":"read","actions":"read","checks":"read","statuses":"read"}}"#,
        ]
    );
}

#[test]
fn the_gates_token_is_kept_apart_from_the_hosts() {
    let w = host("read");
    w.store_home();
    let r = token(&w, "--read");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "no adapter host is asked, so the adapter's app mints the token in this process for acme/widget alone",
    );
    let kept = w.at().token_dir(TokenDir::Access).join("token");
    assert_eq!(
        fs::read_to_string(kept).unwrap().trim_end(),
        r.out.lines().last().unwrap_or_default()
    );
    assert!(!kept_file(&w).exists());
}

#[test]
fn the_token_flags_name_one_token_at_a_time() {
    let w = host("two-flags");
    for words in ["--read --cycle", "--session --read", "--lend --cycle"] {
        assert_eq!(token(&w, words).rc, 64, "{words}");
    }
    assert_eq!(mints(&w), 0);
}

#[test]
fn the_leaving_flags_answer_what_to_use_and_exit_64() {
    let w = host("leaving");
    for (words, needle) in [
        ("--access", "--read"),
        ("--login", "--check prints the account"),
    ] {
        let r = token(&w, words);
        assert_eq!(r.rc, 64, "{words}");
        has(&r.out, needle);
    }
    assert_eq!(mints(&w), 0);
    assert_eq!(w.calls("curl"), "");
}

/// `--release` is a token word again (#5622): with no release repository
/// named it stops with 78 before anything is minted or asked; the update's
/// read of such a repository rides this ask.
#[test]
fn the_release_ask_without_a_release_repository_stops_with_78() {
    let w = host("release-no-setting");
    let r = token(&w, "--release");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "TEHAS_RELEASE_REPO is not <owner>/<name>");
    assert_eq!(mints(&w), 0);
    assert_eq!(w.calls("curl"), "");
}

/// `--release` tells an App that is not installed on the release
/// repository apart with 3, the one answer after which the update reads
/// as nobody; another failure of the lookup is 1, and the host's own ask
/// answers 1 for an App not installed, as before (#5622).
#[test]
fn the_release_ask_tells_an_app_not_installed_apart_with_3() {
    let w = host("release-absent");
    let release = [
        "TEHAS_REPO=acme/widget",
        "TEHAS_ADAPTER_APP_ID=5452597",
        "TEHAS_RELEASE_REPO=acme/releases",
    ];
    w.instance(&release);
    w.set_env(&["INSTALL_404=1"]);
    let r = token(&w, "--release");
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "is not installed on acme/releases");
    assert_eq!(mints(&w), 0);
    reset(&w);
    w.instance(&release);
    w.set_env(&["CURL_FAILS=1"]);
    let r = token(&w, "--release");
    assert_eq!(r.rc, 1, "{}", r.out);
    lacks(&r.out, "is not installed");
    reset(&w);
    fs::remove_file(app_dir(&w).join("installation")).unwrap();
    w.set_env(&["INSTALL_404=1"]);
    let r = token(&w, "");
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "is not installed on acme/widget");
}

/// The release repository is none of the instance's projects: its mint is
/// not held to the project on record, whose id is TEHAS_REPO's. With a pin
/// recorded for acme/widget and GitHub answering the release repository's
/// own id, `--release` prints its token; the product's own rows stay held
/// to the pin: the same answer for `--cycle` is refused, and the
/// product's own answer gives its token (#5226, #5622).
#[test]
fn the_release_ask_is_not_held_to_the_pin_of_the_project() {
    let w = host("release-pinned");
    w.store_home();
    w.store_ok(&["project-pin", "123456"]);
    w.instance(&[
        "TEHAS_REPO=acme/widget",
        "TEHAS_ADAPTER_APP_ID=5452597",
        "TEHAS_RELEASE_REPO=acme/releases",
    ]);
    let r = token(&w, "--release");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "ghs_fresh");
    lacks(&r.out, "not for 123456");
    assert_eq!(
        mint_bodies(&w),
        [r#"{"repositories":["releases"],"permissions":{"contents":"read"}}"#]
    );
    let kept = w.at().token_dir(TokenDir::Release).join("token");
    // The first token also says the user id it recorded for the app's login.
    assert_eq!(
        fs::read_to_string(kept).unwrap().trim_end(),
        r.out.lines().last().unwrap_or_default()
    );
    let releases = r#"{"token":"ghs_other","expires_at":"2099-01-01T00:00:00Z","repositories":[{"id":654321,"full_name":"acme/releases"}]}"#;
    w.set_env(&[&format!("CURL_ANSWER={releases}")]);
    let r = token(&w, "--cycle");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "tehas: the token was minted for 654321, not for 123456 (the project was made again under its name, or the name moved)",
    );
    lacks(&r.out, "ghs_other");
    w.set_env(&[]);
    let r = token(&w, "--cycle");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "ghs_fresh");
}

fn keep_no_token(w: &World, of: TokenDir) {
    fs::remove_file(w.at().token_dir(of).join("token")).unwrap();
}

/// What a person is told to type of the user id of the app's login: a new
/// token of the factory's own, whichever ask found it, and the accept of the
/// id that differs from the one on record.
#[test]
fn a_user_id_not_read_or_not_accepted_names_the_command_to_type() {
    let w = host("id-lines");
    w.store_home();
    w.instance(&[
        "TEHAS_REPO=acme/widget",
        "TEHAS_ADAPTER_APP_ID=5452597",
        "TEHAS_RELEASE_REPO=acme/releases",
    ]);
    w.set_env(&["USERS_DOWN=1"]);
    let r = token(&w, "--release");
    assert_eq!(r.rc, 0, "{}", r.out);
    let own = w.at().token_dir(TokenDir::App).join("token");
    has(
        &r.out,
        &format!(
            "To ask now, run rm -f {} && tehasbot adapter-token >/dev/null",
            own.display()
        ),
    );
    w.set_env(&[]);
    let ids = w.at().state(State::AccountIds);
    fs::write(&ids, "code-host tehas-app-bot[bot] 7001\n").unwrap();
    // The settings may not hold the login a release token finds first.
    keep_no_token(&w, TokenDir::Release);
    let r = token(&w, "--release");
    has(
        &r.out,
        "Compare the new id with the one on an old comment that you know this bot wrote. If it is the same, or you made its app anew yourself, run tehas update\n",
    );
    let line = format!(
        "7 tehas-app-bot[bot] {}\n",
        adapter_words::API.trim_end_matches('/')
    );
    fs::write(app_dir(&w).join("login.app"), line).unwrap();
    let r = token(&w, "");
    has(
        &r.out,
        "tehas: the adapter's app is now 5452597, not 7, under the same login tehas-app-bot[bot]",
    );
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "has the user id 903, not the recorded 7001, so what the factory does under it counts as another account's. Compare the new id with the one on an old comment that you know this bot wrote. If it is the same, or you made its app anew yourself, run tehas update --accept-id 'tehas-app-bot[bot]'",
    );
}

/// The release token is kept with the repository it was asked for and
/// lent for no other (#5647): while TEHAS_RELEASE_REPO stays, the kept
/// token answers; a change of the name asks a new token for the new
/// repository, and a change back asks again.
#[test]
fn a_change_of_the_release_repository_asks_a_new_token() {
    let w = host("release-renamed");
    let named = |repo: &str| {
        w.instance(&[
            "TEHAS_REPO=acme/widget",
            "TEHAS_ADAPTER_APP_ID=5452597",
            &format!("TEHAS_RELEASE_REPO={repo}"),
        ])
    };
    named("acme/releases");
    let first = token(&w, "--release");
    assert_eq!(first.rc, 0, "{}", first.out);
    let again = token(&w, "--release");
    assert_eq!(
        again.out,
        first.out.lines().last().unwrap_or_default(),
        "the kept token answers its own repository"
    );
    assert_eq!(mints(&w), 1);
    named("acme/other");
    let other = token(&w, "--release");
    assert_eq!(other.rc, 0, "{}", other.out);
    assert_ne!(
        other.out, first.out,
        "the kept token was lent for another repository"
    );
    assert_eq!(mints(&w), 2);
    assert_eq!(
        mint_bodies(&w)[1],
        r#"{"repositories":["other"],"permissions":{"contents":"read"}}"#
    );
    let kept = w.at().token_dir(TokenDir::Release);
    assert_eq!(
        fs::read_to_string(kept.join("token.app"))
            .unwrap()
            .trim_end(),
        "5452597 acme/other"
    );
    named("acme/releases");
    let back = token(&w, "--release");
    assert_eq!(back.rc, 0, "{}", back.out);
    assert_ne!(back.out, other.out);
    assert_eq!(mints(&w), 3);
}

/// The files of the console that may hold the App's mint road at all:
/// the road itself and its one holder program live in ops/src/github.rs
/// (scanned away below), the ids record asks through that very road, and
/// setup is the exception this law names: it still makes the App's mint
/// itself. No other file may reach the key.
const KEY_ROAD_KEEPERS: [&str; 2] = ["ops/src/setup.rs", "ops/src/ids.rs"];

/// The words that reach the App's key: the road's mint asks and the App
/// the caller holds itself.
const KEY_ROAD_WORDS: [&str; 4] = ["token_env", "App::loaded", "github::App", ".jwt("];

/// The holder's four lending roads: a caller reaching the key through
/// them reaches it. After the move onto the token command no program
/// file calls them, and what had only tests for callers has gone out
/// (#5237): the roads stand for the token command itself and the
/// holder alone, so no keeper names a caller any more. The words stay
/// barred, `lender_with(` among them: a road that hands out a token
/// may not come back to a program file. The two former keepers of the
/// program roads are held by the law below, file by file.
const KEY_LEND_WORDS: [&str; 4] = [
    "token_for_the_child(",
    "give_gh_the_app(",
    "give_session_tokens(",
    "lender_with(",
];
const KEY_LEND_KEEPERS: [&str; 0] = [];

fn walk_rs(dir: &std::path::Path, words: &[&str], keepers: &[&str], found: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().unwrap() != "tests" {
                walk_rs(&path, words, keepers, found);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            let rel = path.strip_prefix(&root).unwrap().display().to_string();
            if keepers.contains(&rel.as_str()) {
                continue;
            }
            for (n, line) in text.lines().enumerate() {
                let said = line.trim_start();
                if said.starts_with("//") {
                    continue;
                }
                if words.iter().any(|w| line.contains(w)) {
                    found.push(format!("{rel}:{}", n + 1));
                }
            }
        }
    }
}

/// The key is opened by the holder alone: after this head no program of
/// the console reaches the App's mint road but the holder's own road,
/// the ids record that asks through it, and setup as the exception. A new
/// caller opening the key fails this law where it stands. The holder's
/// lending roads are known to it too: the child's token, the giving of
/// session tokens and the minted road's lender reach the key as much as
/// the mint words do, and after the move onto the token command no
/// program file calls them at all, the cycle's, the dispatcher's, the
/// MCP server's and the gate's files among the scanned ones
/// at all (#5226, tehas-app/tehas-factory#5237).
#[test]
fn the_key_is_opened_by_the_holder_alone() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for dir in [
        "src",
        "ops/src",
        "cycle/src",
        "dispatch/src",
        "mcp/src",
        "plugin-gate/src",
        "plugin/src",
    ] {
        walk_rs(
            &root.join(dir),
            &KEY_ROAD_WORDS,
            &KEY_ROAD_KEEPERS,
            &mut found,
        );
        walk_rs(
            &root.join(dir),
            &KEY_LEND_WORDS,
            &KEY_LEND_KEEPERS,
            &mut found,
        );
    }
    // The holder's own road: that file is the opening, not a caller.
    found.retain(|place| !place.starts_with("ops/src/github.rs:"));
    assert!(
        found.is_empty(),
        "the key was reached outside the holder: {found:?}"
    );
}

/// The three program roads, named file by file, held off limits to the
/// holder's in-process mint roads. Their asks go through the token
/// command alone (tehas-app/tehas-factory#5237): a call that returns
/// here fails this law where it stands, whatever the scan above allows.
const OFF_LIMITS_FILES: [&str; 3] = ["src/dev.rs", "src/plan/start.rs", "ops/src/setup.rs"];

/// The two in-process mint roads a program must never reach.
const MINT_ROAD_WORDS: [&str; 2] = ["token_for_the_child(", "give_session_tokens("];

/// The stone of the move held as a scan: the dev road, the plan road
/// and the setup road each stand named here, and no call of the
/// holder's in-process mint roads may return to any of them.
#[test]
fn the_program_roads_never_reach_the_in_process_mint_roads() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for rel in OFF_LIMITS_FILES {
        let text = fs::read_to_string(root.join(rel)).unwrap();
        for (n, line) in text.lines().enumerate() {
            let said = line.trim_start();
            if said.starts_with("//") {
                continue;
            }
            assert!(
                !MINT_ROAD_WORDS.iter().any(|w| line.contains(w)),
                "{rel}:{} calls an in-process mint road: the ask goes through the token command",
                n + 1
            );
        }
    }
}
