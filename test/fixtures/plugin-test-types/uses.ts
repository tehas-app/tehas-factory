// A test file typed against api/tehas.d.ts and api/tehas-test.d.ts as a
// builder writes one: cases through the prelude, the fake arranged and read
// back, and the two exports of the plugin-test world.
import { fs, log } from "tehas";
import type * as Driver from "tehas:plugin/driver@2.0.0";
import { assert, fake, test } from "tehas-test";
import type { Case } from "tehas-test";

export { tests } from "tehas-test";

function run(ctx: string): string {
  const n = fs.list("/product", true).length;
  log.log(`files ${n}`);
  fs.write("/out/count.bin", Uint8Array.of(n));
  return ctx;
}

export const driver: typeof Driver = { run };

test("counts the product's files", () => {
  fake.grants(["product"]);
  fake.file("/product/README.md", Uint8Array.of(1));
  const sha: string = fake.commit({
    subject: "Add a file",
    author: "a",
    time: 0,
    changes: [{ path: "a.txt", data: Uint8Array.of(2) }, { path: "b.txt", data: undefined }],
  });
  fake.leaveOut(".env");
  fake.answer({ text: "yes", tokens: 3 });
  fake.fail("git.head", { tag: "unavailable", val: "down" });
  assert.equal(run("{}"), "{}");
  assert.deepEqual(fake.written("/out/count.bin"), Uint8Array.of(1));
  assert.deepEqual(fake.writes(), ["/out/count.bin"]);
  assert.equal(fake.asked().length, 0);
  assert.deepEqual(fake.logged(), ["files 1"], sha);
});

test("a write under /state without keep is not granted", () => {
  const e = assert.throws(() => fs.write("/state/x", Uint8Array.of()), "not-granted");
  assert.ok(e);
  fake.reset();
});

export function failed(cases: Case[]): string[] {
  return cases.filter((c) => c.failure !== undefined).map((c) => c.name);
}
