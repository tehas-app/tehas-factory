// The greeting, as data: pure, so the tests hand it a login and a moment.
export const UNAVAILABLE = "not available: needs the grant viewer:login, which an admin gives by hand";
// GitHub's rule for a login. The answer is shown, so nothing else passes.
const LOGIN = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})$/;
/** Asks tehas for the signed-in login through `call`, and says how it went. */
export function lookUp(call) {
    if (call === undefined)
        return { state: "unavailable", why: UNAVAILABLE };
    let login;
    try {
        login = call();
    }
    catch (e) {
        return { state: "failed", why: `tehas did not answer: ${e instanceof Error ? e.message : String(e)}` };
    }
    if (login === null || login === "")
        return { state: "failed", why: "tehas knows no signed-in user" };
    if (!LOGIN.test(login))
        return { state: "failed", why: "tehas answered something that is not a login" };
    return { state: "ok", login };
}
/** The greeting for `login` at `now`: "Hello, <login>", or "Hello, world". */
export function answer(login, now) {
    const who = login.state === "ok" ? login.login : "world";
    return { message: `Hello, ${who}`, at: now.toISOString(), login };
}
