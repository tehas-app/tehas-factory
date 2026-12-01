// The error's cases are closed: "denied" is not one.
import { types } from "tehas";

export function denied(e: types.Error): boolean {
  return e.tag === "denied"; // rejected: TS2367
}
