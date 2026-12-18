// The WebAssembly route (an optional part): a note's score, from the score
// module, dist/wasm/score.wasm, built from src/wasm/score/ (spec v2 part
// 1.1). Pure: main.ts loads the module and hands its score in as a function.
// Only numbers cross: `Module.call(name, args)` takes and gives Float64Arrays. bin/new --no-wasm removes this file and the lines marked
// `part: wasm`.
/**
 * The module's `score` export as a Score. `module` is the instance
 * wasm.load gave, new for this run and let go of at its end.
 */
export function scoreCall(module) {
    return (len, seed) => {
        const out = module.call("score", new Float64Array([len, seed]))[0];
        if (out === undefined)
            throw new Error("the score module gave no number");
        return out;
    };
}
/** The text's seed: the sum of its UTF-16 code units, as a u32. */
export function seedOf(text) {
    let s = 0;
    for (let i = 0; i < text.length; i++)
        s = (s + text.charCodeAt(i)) >>> 0;
    return s;
}
/** The score of `text` from the module's `score`. */
export function scoreOf(text, score) {
    if (!score)
        throw new Error("the score module has no score");
    return score(text.length, seedOf(text)) >>> 0;
}
