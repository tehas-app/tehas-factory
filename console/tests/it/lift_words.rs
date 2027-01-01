//! The words of the manual that the plugins lift (tehas-app/tehas-factory#3307)
//! must keep. The lift took plugins off the held list, and three examples fell
//! out of step with what the programs now say: the features page dropped the
//! review path from the vetting clause, and the lab build examples still named
//! plugins, which no release holds off. The review path still vets, giving its
//! `dist/` to the vetting where only review runs (the review of the ops plugin
//! module), so the clause names it. A lab build names a feature still being
//! built, and work-orders is one, so the examples name it. These laws pin the
//! lifted words so the pages cannot fall out of step again.

use crate::common;

use common::root;
use std::fs;
use std::path::Path;

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn the_vetting_clause_names_the_review_path_that_still_vets() {
    let page = read(&root().join("host/docs/features.md"));
    assert!(
        page.contains(
            "the vetting of a plugin's `dist/` by `tehas plugin check`, `review` and `tehas update`"
        ),
        "the vetting clause lost the review path, which still gives its dist/ to the vetting"
    );
}

#[test]
fn the_lab_build_examples_name_a_feature_still_being_built() {
    let status = read(&root().join("host/docs/tools-status.md"));
    assert!(
        status.contains("TEHAS_TEST_FEATURES names work-orders, still being built"),
        "the status page's lab line names no feature still being built"
    );
    assert!(
        !status.contains("TEHAS_TEST_FEATURES names plugins"),
        "the status page still says a lab build names plugins, which has lifted"
    );
    let update = read(&root().join("host/docs/tools-update.md"));
    assert!(
        update.contains("TEHAS_TEST_FEATURES=work-orders ./install.sh --lab-build"),
        "the update page's lab build example names no feature still being built"
    );
    assert!(
        update.contains(
            "echo 'TEHAS_TEST_FEATURES=work-orders' > ~/.config/environment.d/tehas-lab.conf"
        ),
        "the update page's unit example names no feature still being built"
    );
    assert!(
        !update.contains("TEHAS_TEST_FEATURES=plugins"),
        "the update page still names plugins in a lab build example, which has lifted"
    );
}
