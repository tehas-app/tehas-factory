// Sizes are numbers: the world has no u64, so no bigint.
import { fs } from "tehas";

const size: bigint = fs.stat("/out").size; // rejected: TS2322
