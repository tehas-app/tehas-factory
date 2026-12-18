// The driver's entry, and its one shell module: every host call is made
// here, and the other modules stay pure. `run` takes the ctx as a JSON
// string and answers a JSON string, synchronously. One run does one part's
// work, by ctx.trigger:
//
// - "clock" (the grant clock:daily@06:00): adds a "nota del die" to the kept
//   notes in /state/notes.json (the grant keep) and writes them to
//   /out/notes.json for the notes view. Its day is the host's local day of
//   ctx.clock.local, so missed dues still give one note, of the day the run
//   was due;
// - "press": answers the pressing view with a greeting for ctx.viewer, and
//   writes nothing, since a press's result is never the shared output. The
//   ctx does not say which action was pressed, and this plugin has one;
// - "once", or a trigger this driver does not know: writes the plain
//   greeting to /out/hello.json. Writing to /out needs no grant.
//
// A failed host call throws an Error whose `payload` is {tag, val}; the tag
// is what a driver tells failures apart by, never the message.
import { fs, log, wasm } from "tehas";
import { answer, lookUp } from "./hello.js";
import { parseCtx, viewerLogin } from "./identity.js";
import { keep, nota, parseNotes } from "./nota.js";
import { scoreCall, scoreOf } from "./score.js"; // part: wasm
const HELLO = "/out/hello.json";
const NOTES_OUT = "/out/notes.json";
const NOTES_KEPT = "/state/notes.json";
/** The tag of a host error, or null for any other throw. */
const tagOf = (e) => {
    const p = e?.payload;
    return typeof p?.tag === "string" ? p.tag : null;
};
/** Why a call failed: a host error's tag then its text; the tag alone decides what it is. */
const reason = (e) => {
    const tag = tagOf(e);
    if (tag === null)
        return e instanceof Error ? e.message : String(e);
    const val = e.payload.val;
    return typeof val === "string" && val !== "" ? `${tag}: ${val}` : tag;
};
const json = (v) => new TextEncoder().encode(`${JSON.stringify(v, null, 2)}\n`);
function write(path, v) {
    try {
        fs.write(path, json(v));
    }
    catch (e) {
        throw new Error(`could not write ${path}: ${reason(e)}`);
    }
}
/** A file's text, or null when there is no such file. Any other failure is the run's. */
function read(path) {
    try {
        return new TextDecoder().decode(fs.read(path));
    }
    catch (e) {
        if (tagOf(e) === "missing")
            return null;
        throw e;
    }
}
export function hello(ctx) {
    const greeting = answer(lookUp(viewerLogin(ctx)), new Date());
    if (ctx.trigger === "press") {
        log.log(`hello: answered a press (login: ${greeting.login.state})`);
        return greeting;
    }
    write(HELLO, greeting);
    log.log(`hello: wrote ${HELLO} (login: ${greeting.login.state})`);
    return greeting;
}
export function notaDelDie(ctx) {
    const n = nota(ctx.clock ? ctx.clock.local.slice(0, 10) : new Date().toISOString().slice(0, 10), Math.random);
    n.score = scoreOf(n.text, scoreCall(wasm.load("score"))); // part: wasm
    const notes = keep(parseNotes(read(NOTES_KEPT)), n);
    write(NOTES_KEPT, notes);
    write(NOTES_OUT, notes);
    log.log(`nota: wrote ${NOTES_OUT} (${notes.length} notes)`);
    return notes;
}
/** The ctx's work for its trigger: the answer, as data. */
export function work(ctx) {
    return ctx.trigger === "clock" ? notaDelDie(ctx) : hello(ctx);
}
/** Runs once: the ctx in as JSON text, the answer out as JSON text. */
export function run(ctx) {
    return JSON.stringify(work(parseCtx(ctx)));
}
