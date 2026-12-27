// The "nota del die": a short note of random Interlingua, made by the timed
// run. Pure but for `rand`, so the tests hand it a fixed one. The words come
// from the stand-in text of tehas-plugin-pageticket's prototype.
const TEXT = "Sia hereditage instruction e, nos il asia active traducite, al commun occidental nos. Le toto regno origine sed. " +
    "Subjecto primarimente sia ha, nos de technic distinguer. Nos e servi secundarimente. Es uno multo facto instruite, " +
    "ille primarimente se con. Usate spatios introduction per de, le via lista origine medical. Duce scriber abstracte in non. " +
    "Origine quotidian conferentias ma pan. Basate movimento in duo, e union articulos uno.";
export const WORDS = [
    ...new Set(TEXT.toLowerCase()
        .replace(/[^a-z ]/g, " ")
        .split(/\s+/)
        .filter((w) => w.length > 1)),
];
/** How many notes the notes view shows, newest first. */
export const KEEP = 7;
const pick = (rand) => WORDS[Math.floor(rand() * WORDS.length)] ?? "nota";
const words = (n, rand) => Array.from({ length: n }, () => pick(rand));
const capital = (w) => w.map((x, i) => (i === 0 ? x.charAt(0).toUpperCase() + x.slice(1) : x)).join(" ");
const hex = (n, rand) => Array.from({ length: n }, () => Math.floor(rand() * 16).toString(16)).join("");
/** A new note of `day` (YYYY-MM-DD), from `rand` (Math.random on a factory). */
export function nota(day, rand) {
    return {
        id: `nota-${hex(6, rand)}`,
        day,
        title: capital(words(3 + Math.floor(rand() * 3), rand)),
        text: `${capital(words(12 + Math.floor(rand() * 9), rand))}.`,
    };
}
/** The kept notes with `n` added: newest first, at most KEEP. */
export function keep(notes, n) {
    return [n, ...notes].slice(0, KEEP);
}
/** The kept notes from /state, or none: a missing or broken file starts over. */
export function parseNotes(text) {
    if (text === null)
        return [];
    try {
        const v = JSON.parse(text);
        return Array.isArray(v) ? v.filter(isNota).slice(0, KEEP) : [];
    }
    catch {
        return [];
    }
}
function isNota(v) {
    if (typeof v !== "object" || v === null)
        return false;
    const o = v;
    return ["id", "day", "title", "text"].every((k) => typeof o[k] === "string");
}
