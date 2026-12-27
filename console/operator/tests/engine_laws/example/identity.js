// Who is signed in: the viewer's login, from ctx.
//
// The grant viewer:login, which only an admin gives, by hand: turning a
// plugin on never gives it. A run started by a person's press then gets
// ctx.viewer.login, the login only, with no token. A ctx with no viewer
// means the grant was not given (or the run is no press), and the hop says
// it is not available. Never read cookies or tokens instead.
/** The ctx in the string `run` is given. A string that is no JSON object with a trigger is an error. */
export function parseCtx(text) {
    const v = JSON.parse(text);
    if (typeof v !== "object" || v === null || Array.isArray(v))
        throw new Error("ctx is no JSON object");
    if (typeof v.trigger !== "string")
        throw new Error("ctx has no trigger");
    return v;
}
/** The call that gives the viewer's login, or undefined with no viewer:login. */
export function viewerLogin(ctx) {
    const viewer = ctx.viewer;
    if (viewer === undefined)
        return undefined;
    return () => viewer.login ?? null;
}
