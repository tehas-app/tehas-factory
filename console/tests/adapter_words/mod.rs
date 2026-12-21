//! GitHub's words that the console's tests read the stubs' calls against,
//! each written once: the API host curl is pointed at, and gh's question
//! for a user id.

#[allow(dead_code)] // each test file uses a part of this module
/// GitHub's API, as the console asks it through curl.
pub const API: &str = "https://api.github.com/";

#[allow(dead_code)] // each test file uses a part of this module
/// gh's question for the user id of `login`.
pub fn user_id(login: &str) -> String {
    format!("api users/{login} --jq .id")
}
