// The versions at the foot of the dashboard and the host messages at its
// top come from the factory's health (/live/health.json, tehasbot health):
// tehas from checks.platform, the harness the image runs from checks.harness,
// the managing program from checks.manager, and the messages of tehas
// host-message from checks.hostMessages. Footer, banner, /health and MCP
// tell one story.
//
// line() and messages() are pure steps; draw() sets the banner through the
// document it is given. All tested without a browser
// (test/versions_test.mjs). From the network: a value of another shape is
// left out; words are set as text.
(() => {
  const VERSION = /^v[0-9]{1,6}(\.[0-9]{1,6}){1,3}(-[0-9A-Za-z.]{1,32})?$/;
  const COMMIT = /^[0-9a-f]{7,40}$/;
  const NAME = /^[A-Za-z0-9._-]{1,40}$/;
  const WEB = /^https?:\/\/[^\s]+$/;
  const LEVELS = { alert: "Alert", warn: "Warning", info: "Notice" };
  const version = (v) => (typeof v === "string" && VERSION.test(v) ? v : null);
  const name = (v, or = "manager") => (typeof v === "string" && NAME.test(v) ? v : or);
  const commit = (c) => (typeof c === "string" && COMMIT.test(c) ? c.slice(0, 7) : null);
  const object = (o) => (o !== null && typeof o === "object" ? o : {});
  const text = (s) => (typeof s === "string" ? s.slice(0, 200) : "");

  // "tehas v0.24.6 · pi-rukas v0.14.54 · industry v0.9.0", or null when the
  // file names none of them. The labels are the harness's name, or "harness",
  // and the manager's name, or "manager".
  function line(health) {
    const checks = object(object(health).checks);
    const platform = object(checks.platform);
    const harness = object(checks.harness);
    const mgr = object(checks.manager);
    const parts = [
      ["tehas", version(platform.release) ?? commit(platform.commit)],
      [name(harness.name, "harness"), version(harness.version) ?? commit(harness.commit)],
      [name(mgr.name), version(mgr.version)],
    ];
    const said = parts.filter(([, v]) => v).map(([name, v]) => `${name} ${v}`);
    return said.length ? said.join(" · ") : null;
  }

  // "4 h ago": how long ago <since> was at <now> (ms), or "" for no time.
  function ago(since, now) {
    const t = typeof since === "string" ? Date.parse(since) : NaN;
    if (Number.isNaN(t)) return "";
    const s = Math.max(0, Math.floor((now - t) / 1000));
    if (s < 120) return "just now";
    if (s < 7200) return `${Math.floor(s / 60)} min ago`;
    if (s < 172800) return `${Math.floor(s / 3600)} h ago`;
    return `${Math.floor(s / 86400)} days ago`;
  }

  // The host messages, each as { word, text, ago, link }: none for
  // a file with no list or one that cannot be read. A message of a level this
  // page does not know is left out.
  function messages(health, now = Date.now()) {
    const list = object(object(object(health).checks).hostMessages).list;
    if (!Array.isArray(list)) return [];
    return list
      .map(object)
      .filter((m) => typeof m.level === "string" && Object.hasOwn(LEVELS, m.level))
      .map((m) => ({
        word: LEVELS[m.level],
        text: text(m.text),
        ago: ago(m.at, now),
        link: typeof m.link === "string" && WEB.test(m.link) ? m.link : null,
      }));
  }

  // The banner: one line for each message, hidden when there is none.
  function draw(el, list, doc) {
    const node = (name, cls, words) => {
      const n = doc.createElement(name);
      if (cls) n.className = cls;
      if (words) n.textContent = words;
      return n;
    };
    el.replaceChildren(
      ...list.map((m) => {
        const p = node("p", "host-message");
        p.append(node("b", "", m.word), node("span", "", m.text));
        if (m.ago) p.append(node("small", "", `set ${m.ago}`));
        if (m.link) {
          const l = node("a", "", "Open");
          l.href = m.link;
          l.setAttribute("target", "_blank");
          l.setAttribute("rel", "noopener noreferrer");
          p.append(l);
        }
        return p;
      }),
    );
    el.hidden = list.length === 0;
  }

  globalThis.TEHAS_VERSIONS = { line, messages, draw };

  if (typeof document === "undefined") return;
  const el = document.getElementById("versions");
  const banner = document.getElementById("host-messages");
  if (!el && !banner) return;

  async function refresh() {
    if (document.hidden) return;
    let health = null;
    try {
      const r = await fetch("/live/health.json", { cache: "no-store" });
      if (r.ok) health = await r.json();
    } catch {
      health = null;
    }
    // No health yet keeps what the page showed last, or nothing.
    if (health === null) return;
    if (banner) draw(banner, messages(health), document);
    const said = line(health);
    if (!el || said === null) return;
    el.textContent = said;
    el.hidden = false;
  }

  refresh();
  setInterval(refresh, 60000);
  document.addEventListener("visibilitychange", refresh);
})();
