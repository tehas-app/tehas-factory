//! The test world's `fake` interface over a `Host` of the fakes
//! (`tehas_plugin_api::fake::Asks`, `Host::for_tests`): the functions
//! linked are the WIT's, a test's grants are read by the host's reader of
//! asks and replace the manifest's, a word that is no ask is refused, and
//! reset goes back to the manifest's grants and an empty host.

use tehas_plugin_api::bindings::tehas::plugin::fs::Host as _;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::fake::{Asks, Fake};
use tehas_plugin_api::grant::{Grant, Name};
use tehas_plugin_api::host::Host;

/// A reader of two asks: `product` gives product, `view` gives nothing,
/// and every other word is no ask.
fn reader(word: &str) -> Result<Option<Grant>, String> {
    match word {
        "product" => Ok(Some(Grant::Product)),
        "view" => Ok(None),
        _ => Err("is no ask".into()),
    }
}

fn host(first: &[&str]) -> Host<Fake> {
    let first = first.iter().map(|w| w.to_string()).collect();
    let asks = Asks::new(reader, first, vec![Name::parse("score").unwrap()]);
    Host::for_tests(asks).expect("the manifest's asks read")
}

fn read(h: &mut Host<Fake>) -> Result<Vec<u8>, Error> {
    h.ports_mut().file("/product/a", b"x".to_vec()).unwrap();
    h.read("/product/a".into()).unwrap()
}

#[test]
fn a_case_starts_from_the_manifests_grants() {
    assert_eq!(read(&mut host(&["product"])), Ok(b"x".to_vec()));
    assert!(matches!(
        read(&mut host(&["view"])),
        Err(Error::NotGranted(_))
    ));
}

#[test]
fn a_tests_grants_replace_the_manifests_and_reset_goes_back() {
    let mut h = host(&["view"]);
    h.test_grants(&["product".into()]).unwrap();
    assert_eq!(read(&mut h), Ok(b"x".to_vec()));
    h.log_line("a line");
    h.test_reset();
    assert!(h.ports().logged().is_empty(), "an empty host");
    assert!(matches!(read(&mut h), Err(Error::NotGranted(_))));
    h.test_grants(&["product".into()]).unwrap();
    assert_eq!(read(&mut h), Ok(b"x".to_vec()), "the asks outlive a reset");
}

#[test]
fn a_word_that_is_no_ask_is_refused_and_the_grants_stay() {
    let mut h = host(&["product"]);
    let got = h.test_grants(&["weather".into()]);
    assert!(
        matches!(got, Err(Error::Refused(ref why)) if why.contains("weather")),
        "{got:?}"
    );
    assert_eq!(read(&mut h), Ok(b"x".to_vec()));
    assert!(Host::for_tests(Asks::new(reader, vec!["weather".into()], vec![])).is_err());
}

#[test]
fn a_host_that_reads_no_asks_refuses_a_tests_grants() {
    let mut h = Host::new(Default::default(), Fake::new());
    assert!(matches!(h.test_grants(&[]), Err(Error::Refused(_))));
}

trait LogLine {
    fn log_line(&mut self, line: &str);
}

impl LogLine for Host<Fake> {
    fn log_line(&mut self, line: &str) {
        use tehas_plugin_api::bindings::tehas::plugin::log::Host as _;
        self.log(line.into()).unwrap();
    }
}

/// The functions `add_to_linker` links under `fake` are those of the WIT's
/// `interface fake`, by name and in order.
#[test]
fn the_fake_linked_is_the_wits_fake() {
    use tehas_plugin_api::fake::FAKE;
    let mut resolve = wit_parser::Resolve::new();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../api/wit");
    let (pkg, _) = resolve.push_dir(dir).expect("api/wit resolves");
    let fake = resolve.packages[pkg].interfaces["fake"];
    let names: Vec<&str> = resolve.interfaces[fake]
        .functions
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(names, FAKE);
}
