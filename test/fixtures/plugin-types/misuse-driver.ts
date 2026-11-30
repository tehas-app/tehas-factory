// The driver answers JSON text, not an object.
import type * as Driver from "tehas:plugin/driver@2.0.0";

export const driver: typeof Driver = { run: (ctx: string) => ({ ctx }) }; // rejected: TS2322
