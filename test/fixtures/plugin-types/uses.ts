// A driver typed against api/tehas.d.ts as a builder writes one: its calls
// through `tehas`, its typed errors, and the driver it exports.
import { fs, git, log, model, run, types, wasm } from "tehas";
import type * as Driver from "tehas:plugin/driver@2.0.0";

// The case of a host function's error, or nothing for any other throw.
function failure(e: unknown): types.Error | undefined {
  if (e instanceof Error && "payload" in e) {
    return (e as Error & { payload: types.Error }).payload;
  }
  return undefined;
}

function summary(ctx: string): string {
  const entries: fs.Entry[] = fs.list("/product", true).filter((e) => e.kind === "file");
  const stat: fs.FileStat = fs.stat("/product/README.md");
  const size: number = stat.size + stat.mtimeMs;
  fs.write("/out/size.bin", new Uint8Array(new Float64Array([size]).buffer));
  try {
    fs.write("/state/seen.json", fs.read("/product/README.md"));
  } catch (e) {
    const f = failure(e);
    if (f?.tag === "not-granted" || f?.tag === "refused") {
      log.log(`no state: ${f.val}`);
    } else {
      throw e;
    }
  }
  fs.remove("/out/old.txt");

  const head = git.head();
  const recent: git.Commit[] = git.log(head, undefined, 10);
  const changed: git.Change[] = git.status();
  const tree: git.TreeEntry[] = git.tree(head, "");
  const patch: string = git.diff(git.defaultBranch(), head);
  const ancestor: boolean = git.isAncestor(recent[0]?.sha ?? head, head);
  const files: string[] = git.files(head);
  const readme: Uint8Array = git.show(head, "README.md");
  const blob: Uint8Array = git.blob(tree[0]?.sha ?? "");

  const answer: model.ChatAnswer = model.chat({
    messages: [
      { role: "system", content: "Summarise." },
      { role: "user", content: patch },
    ],
    maxTokens: 400,
  });

  const exit: run.Exit = run.module("dist/count.js", ["--all"], [["LANG", "C"]]);

  const counter: wasm.Module = wasm.load("count");
  counter.copyIn(0, readme);
  const [lines] = counter.call("lines", new Float64Array([0, readme.length]));
  const back: Uint8Array = counter.copyOut(0, 4);
  counter[Symbol.dispose]();

  return JSON.stringify({
    ctx: JSON.parse(ctx),
    entries: entries.length,
    commits: recent.length,
    changed: changed.length,
    ancestor,
    files: files.length,
    blob: blob.length,
    text: answer.text,
    tokens: answer.tokens,
    code: exit.code,
    stdout: exit.stdout,
    lines,
    back: back.length,
  });
}

export const driver: typeof Driver = { run: summary };
