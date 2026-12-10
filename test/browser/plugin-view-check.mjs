// A plugin's view in a real browser, opaque: a page of one origin, the
// dashboard's stand-in, frames views of another origin, the gate's stand-in,
// through <tehas-plugin-view> (host/fun/kit/plugin-view.js). The views are
// served as the plugin gate serves them under a version's path
// (console/plugin/src/gate.rs): the view's policy with `connect-src 'none'`
// and `sandbox allow-scripts`, the kit's import map, and the files with
// `Access-Control-Allow-Origin: *` and `Cross-Origin-Resource-Policy:
// cross-origin`. It loads the page in headless Chromium and checks that:
//
// - the view's module and the kit's Solid run in the opaque frame, and the
//   view says ready over its port;
// - the module's fetch has origin `null` and carries no cookie, though the
//   gate's origin has one;
// - a fetch from the view, to its own origin or to another, is refused and
//   reaches no server;
// - a view whose files lack `Access-Control-Allow-Origin` never runs: the
//   header is what lets the module load;
// - an element made before the kit's module is loaded is upgraded and runs
//   its view too;
// - a view with no version, served at its plain path, runs its module from
//   there, as the gate shares an unversioned view's own files.
//
//   node test/browser/plugin-view-check.mjs
//
// scripts/verify.sh runs it. Where no Chromium is found it prints a
// SKIPPED line, which the gate shows as a skip line, and exits 0. TEHAS_CHROMIUM names one; otherwise it looks for
// Playwright's headless shell under ~/.cache/ms-playwright.
//
// Exit: 0 passed or skipped, 1 a check failed.
import { createServer } from "node:http";
import { createHash } from "node:crypto";
import { execFile } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const ROOT = new URL("../..", import.meta.url).pathname;
const KIT = join(ROOT, "host/fun/kit/");
// The view's version, one served as the gate serves it and one without the
// CORS header, and the kit's version.
const V = "0123456789abcdef";
const BARE = "fedcba9876543210";
const KV = "00112233aabbccdd";

function chromium() {
  if (process.env.TEHAS_CHROMIUM) return { bin: process.env.TEHAS_CHROMIUM, env: {} };
  const cache = join(homedir(), ".cache/ms-playwright");
  if (!existsSync(cache)) return null;
  const shells = readdirSync(cache).filter((d) => d.startsWith("chromium_headless_shell-")).sort();
  const dir = shells.length && join(cache, shells.at(-1));
  const bin = dir && ["chrome-linux/headless_shell", "chrome-headless-shell-linux64/chrome-headless-shell"].map((b) => join(dir, b)).find(existsSync);
  if (!bin) return null;
  // Playwright's own copies of the system libraries it needs, where it put them.
  const libs = join(cache, "extra-libs/root/usr/lib/x86_64-linux-gnu");
  return { bin, env: existsSync(libs) ? { LD_LIBRARY_PATH: libs } : {} };
}

// A one-pixel GIF.
const GIF = Buffer.from("R0lGODlhAQABAAAAACw=", "base64");
const hash = (text) => `'sha256-${createHash("sha256").update(text).digest("base64")}'`;

// Every request each server saw: its path, its Origin and whether a cookie
// came with it.
const seen = { host: [], gate: [] };
const note = (who, req) => seen[who].push({ path: req.url, origin: req.headers.origin ?? null, cookie: "cookie" in req.headers });

let HOST = "";
let GATE = "";

// The view's module: it imports the kit's Solid by the import map's name,
// tries a fetch to its own origin and to the host's, and says ready over its
// port only once both were refused. A view that could fetch never says ready.
const VIEW_JS = () => `import { createSignal } from "solid-js";
const [n] = createSignal(1);
const refused = (url) => fetch(url).then(() => false, () => true);
const both = Promise.all([refused(new URL("/probe-own", location.href).href), refused("${HOST}/probe-other")]);
addEventListener("message", (e) => {
  if (e.data?.type !== "port" || !e.ports[0]) return;
  const port = e.ports[0];
  both.then(([own, other]) => { if (own && other && n() === 1) port.postMessage({ type: "ready", v: 1 }); });
});
`;

const MAP = () => JSON.stringify({ imports: { "solid-js": `/_kit/_v/${KV}/vendor/solid.js`, "@solidjs/web": `/_kit/_v/${KV}/vendor/solid.js` } });
const PAGE = () => `<!doctype html><script type="importmap">${MAP()}</script><p>view</p><script type="module" src="./app.js"></script>`;
// The view's policy, as csp::around makes it: the gate's test
// the_browser_check_serves_the_view_s_policy_as_the_gate_makes_it holds the
// file to it.
const POLICY = readFileSync(join(ROOT, "test/fixtures/plugin-view-policy.txt"), "utf8").trimEnd();
const VIEW_CSP = () => POLICY.replace("{script}", hash(MAP())).replace("{dashboard}", HOST);

function gate(req, res) {
  note("gate", req);
  const path = new URL(req.url, "http://x").pathname;
  const shared = { "access-control-allow-origin": "*", "cross-origin-resource-policy": "cross-origin" };
  const js = { "content-type": "text/javascript; charset=utf-8" };
  // A view under its version, one without the CORS header, and a view with
  // no version at its plain path, whose files are shared as the versioned
  // ones and never kept.
  const views = [
    [`/_v/${V}/`, shared],
    [`/_v/${BARE}/`, { "cross-origin-resource-policy": "same-origin" }],
    ["/plain/", { ...shared, "cache-control": "private, no-store" }],
  ];
  for (const [at, cors] of views) {
    if (path === at) {
      return res.writeHead(200, { ...cors, "content-type": "text/html; charset=utf-8", "content-security-policy": VIEW_CSP() }).end(PAGE());
    }
    if (path === `${at}app.js`) return res.writeHead(200, { ...cors, ...js }).end(VIEW_JS());
  }
  // A cookie of the gate's origin, as a session is, set before any view
  // loads: the frames' navigations carry it, and the modules' fetches must
  // not.
  if (path === "/set-cookie") {
    return res.writeHead(200, { "set-cookie": "probe=1; Path=/; HttpOnly; SameSite=Lax", "content-type": "image/gif" }).end(GIF);
  }
  if (path === `/_kit/_v/${KV}/vendor/solid.js`) {
    return res.writeHead(200, { ...shared, ...js }).end(readFileSync(join(KIT, "vendor/solid.js")));
  }
  res.writeHead(404, { "content-type": "text/plain" }).end("not found");
}

// The dashboard's stand-in. One view is in the page before the kit's module
// loads, so the element is upgraded; the others are made after.
const HOST_JS = () => `await new Promise((r) => { const i = new Image(); i.onload = i.onerror = r; i.src = "${GATE}/set-cookie"; });
const make = (at) => {
  const view = document.createElement("tehas-plugin-view");
  view.setAttribute("name", "probe");
  view.setAttribute("src", "${GATE}" + at);
  document.body.append(view);
  return view;
};
const early = make("/_v/${V}/");
await import("/kit/plugin-view.js");
const views = { early, opaque: make("/_v/${V}/"), bare: make("/_v/${BARE}/"), plain: make("/plain/") };
const states = () => Object.fromEntries(Object.entries(views).map(([k, v]) => [k, v.getAttribute("data-tehas-state")]));
const settled = () => Object.values(states()).every((s) => s === "ready" || s === "failed");
const end = Date.now() + 30000;
while (!settled() && Date.now() < end) await new Promise((r) => setTimeout(r, 100));
const out = document.createElement("pre");
out.id = "result";
out.textContent = JSON.stringify({ states: states(), sandbox: views.opaque.querySelector("iframe")?.getAttribute("sandbox") ?? null });
document.body.append(out);
`;

function host(req, res) {
  note("host", req);
  const path = new URL(req.url, "http://x").pathname;
  const csp = `default-src 'self'; script-src 'self'; style-src 'self'; img-src ${GATE}; frame-src ${GATE}; base-uri 'none'`;
  if (path === "/") return res.writeHead(200, { "content-type": "text/html", "content-security-policy": csp }).end('<!doctype html><script type="module" src="/host.js"></script>');
  if (path === "/host.js") return res.writeHead(200, { "content-type": "text/javascript" }).end(HOST_JS());
  if (path === "/kit/plugin-view.js") return res.writeHead(200, { "content-type": "text/javascript" }).end(readFileSync(join(KIT, "plugin-view.js")));
  res.writeHead(404, { "content-type": "text/plain" }).end("not found");
}

const browser = chromium();
if (!browser) {
  console.log("SKIPPED: no Chromium; set TEHAS_CHROMIUM");
  process.exit(0);
}

const listen = async (f) => {
  const s = createServer(f).listen(0, "127.0.0.1");
  await new Promise((r) => s.once("listening", r));
  return s;
};
const hostServer = await listen(host);
const gateServer = await listen(gate);
HOST = `http://127.0.0.1:${hostServer.address().port}`;
GATE = `http://127.0.0.1:${gateServer.address().port}`;

const dom = await new Promise((resolve, reject) =>
  execFile(
    browser.bin,
    ["--headless", "--no-sandbox", "--disable-gpu", "--virtual-time-budget=40000", "--dump-dom", `${HOST}/`],
    { env: { ...process.env, ...browser.env }, timeout: 90000, maxBuffer: 1 << 24 },
    (err, out, errOut) => (err ? reject(new Error(`${err.message}\n${errOut}`)) : resolve(out)),
  ),
);
hostServer.close();
gateServer.close();

const raw = /<pre id="result">([^<]*)<\/pre>/.exec(dom)?.[1];
if (!raw) {
  console.log("FAIL  a plugin's view in a browser: the page wrote no result");
  process.exit(1);
}
const found = JSON.parse(raw.replaceAll("&quot;", '"').replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&"));
if (process.env.PLUGIN_VIEW_CHECK_DUMP) console.log(JSON.stringify({ found, seen }, null, 1));
const pages = seen.gate.filter((r) => r.path === `/_v/${V}/`);
const module = seen.gate.filter((r) => r.path === `/_v/${V}/app.js`);
const plain = seen.gate.filter((r) => r.path === "/plain/app.js");
const bare = seen.gate.filter((r) => r.path === `/_v/${BARE}/app.js`);
const probes = [...seen.gate, ...seen.host].filter((r) => r.path.startsWith("/probe"));
const checks = [
  ["the element frames the view with scripts alone", found.sandbox === "allow-scripts", found.sandbox],
  ["the view's module and the kit's Solid run opaque and it says ready", found.states.opaque === "ready", found.states],
  ["an element made before the kit loaded is upgraded and its view says ready", found.states.early === "ready", found.states],
  ["the kit's Solid was loaded under its version", seen.gate.some((r) => r.path === `/_kit/_v/${KV}/vendor/solid.js` && r.origin === "null"), seen.gate],
  ["the gate's origin has a cookie: the frames' navigations carry it", pages.length > 0 && pages.every((r) => r.cookie), pages],
  ["the module's fetch is of origin null, with no cookie", module.length > 0 && module.every((r) => r.origin === "null" && !r.cookie), module],
  ["a fetch from the view, to its own origin or another, reaches no server", probes.length === 0, probes],
  ["a view with no version runs from its plain path, its module of origin null with no cookie", found.states.plain === "ready" && plain.length > 0 && plain.every((r) => r.origin === "null" && !r.cookie), [found.states.plain, plain]],
  ["without Access-Control-Allow-Origin the module is fetched but never runs", bare.length > 0 && found.states.bare === "failed", [bare, found.states.bare]],
];
let failed = 0;
for (const [name, ok, got] of checks) {
  if (ok) console.log(`ok    ${name}`);
  else {
    failed += 1;
    console.log(`FAIL  ${name}: ${JSON.stringify(got)}`);
  }
}
console.log(`${failed ? "FAIL" : "ok  "}  a plugin's view in a browser: ${checks.length - failed} of ${checks.length}`);
process.exit(failed ? 1 : 0);
