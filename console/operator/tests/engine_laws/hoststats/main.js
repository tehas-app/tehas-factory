// The driver's entry, and its one shell module: every host call is made
// here (AGENTS R13). One run copies the host snapshot from the feed mount
// to /out/host.json, the bytes unchanged; the view draws it from the run's
// output over its port (spec v2 rev 8 part 6.3). The press of "refresh"
// answers with the copy's outcome; every other trigger, a run by hand or
// the timed run of every:1m, copies too. A timed run that stands for
// missed dues copies once, as the spec's one run.
//
// The 1.x refresh filled /out with the view's files, which tehas served as
// the page; the v2 view is served from dist/, so the snapshot is what the
// run writes now, and it is written byte for byte as the feed gave it.
import { fs, log } from "tehas";
import { FEED, failed, OUT, ok, source } from "./host.js";
/**
 * Why a call failed. A host function throws the WIT's error as the payload
 * of an Error whose message only says to look there (types/tehas.d.ts), so
 * the payload's case and text are the reason; anything else gives its message.
 */
function reason(e) {
    const payload = e instanceof Error && "payload" in e ? e.payload : undefined;
    if (typeof payload === "object" && payload !== null && "tag" in payload && "val" in payload) {
        return `${String(payload.tag)}: ${String(payload.val)}`;
    }
    return e instanceof Error ? e.message : String(e);
}
/** Copies the snapshot to /out, and answers with the copy or its reason. `by` names the run on the log. */
function copy(by) {
    let bytes;
    try {
        bytes = fs.read(FEED);
    }
    catch (e) {
        const why = reason(e);
        log.log(`${by}: ${FEED} unreadable: ${why}`);
        return failed(`the feed is unreadable: ${why}`);
    }
    try {
        fs.write(OUT, bytes);
    }
    catch (e) {
        const why = reason(e);
        log.log(`${by}: ${OUT} unwritable: ${why}`);
        return failed(`the output is unwritable: ${why}`);
    }
    log.log(`${by}: copied ${bytes.length} byte(s) to ${OUT}`);
    return ok(bytes.length);
}
/**
 * Runs once. The host passes the context as JSON text (api/plugin-ctx.schema.json)
 * and takes the answer back as JSON text. Every trigger copies the snapshot, so a
 * trigger word this driver does not know reads as unknown and copies too.
 */
export function run(raw) {
    const ctx = JSON.parse(raw);
    return JSON.stringify(copy(source(ctx)));
}
