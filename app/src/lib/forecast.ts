import type { Forecast } from "@/api/types.ts";

/** Drop times are shown to 10 s: finer would claim more than is known. */
const DROP_STEP_S = 10;

/** The forecast `min` minutes from now. */
export function inMinutes(
  f: Forecast,
  min: number,
): { bt: number; low: number; high: number } | null {
  const now = f.points[0]?.t;
  const p = f.points.find((x) => x.t >= (now ?? 0) + min * 60 - 0.5);
  return p?.low !== undefined && p.high !== undefined
    ? { bt: p.bt, low: p.low, high: p.high }
    : null;
}

/** When the drop temperature is reached, widened to whole steps of 10 s. */
export function dropWindow(
  f: Forecast,
): { bt: number; from: number | null; to: number | null } | null {
  if (!f.drop) return null;
  const { bt, from_s, to_s } = f.drop;
  return {
    bt,
    from: from_s === null ? null : Math.floor(from_s / DROP_STEP_S) * DROP_STEP_S,
    to: to_s === null ? null : Math.ceil(to_s / DROP_STEP_S) * DROP_STEP_S,
  };
}
