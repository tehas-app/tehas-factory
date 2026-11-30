// A module's export takes its numbers as a Float64Array.
import { wasm } from "tehas";

wasm.load("count").call("lines", [0, 1]); // rejected: TS2740
