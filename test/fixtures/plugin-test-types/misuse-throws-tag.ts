// assert.throws takes a case of the closed error: "denied" is not one.
import { assert, test } from "tehas-test";

test("denied", () => {
  assert.throws(() => {}, "denied"); // rejected: TS2345
});
