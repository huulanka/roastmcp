import type { Lot, RoastSummary } from "@/api/types.ts";
import { weightLossPct } from "./units.ts";

/** The periods the dashboard offers; `null` days is everything. */
export const PERIODS = [
  { key: "30d", days: 30, label: "30 days" },
  { key: "90d", days: 90, label: "90 days" },
  { key: "365d", days: 365, label: "12 months" },
  { key: "all", days: null, label: "All" },
] as const;
export type PeriodKey = (typeof PERIODS)[number]["key"];

/** Real roasts (no simulator) of the period that were weighed in. */
export function roastsOfPeriod(
  roasts: RoastSummary[],
  period: PeriodKey,
  now: Date = new Date(),
): RoastSummary[] {
  const days = PERIODS.find((p) => p.key === period)?.days ?? null;
  const since = days === null ? -Infinity : now.getTime() - days * 86_400_000;
  return roasts
    .filter((r) => !r.simulated && new Date(r.roasted_at).getTime() >= since)
    .sort((a, b) => a.roasted_at.localeCompare(b.roasted_at));
}

function mean(values: number[]): number | null {
  return values.length ? values.reduce((a, b) => a + b, 0) / values.length : null;
}

const finite = (v: number | null | undefined): v is number =>
  typeof v === "number" && Number.isFinite(v);

export interface Totals {
  count: number;
  /** Green coffee roasted, g. */
  greenG: number;
  /** Roasted coffee out of the drum (only roasts that were weighed), g. */
  roastedG: number;
  /** Mean weight loss of the weighed roasts, %. */
  lossPct: number | null;
  /** Mean time from CHARGE to DROP, s. */
  totalS: number | null;
  /** Mean drop temperature, °C. */
  dropBt: number | null;
  /** Mean development time ratio, %. */
  dtrPct: number | null;
  /** Mean time of first crack from CHARGE, s. */
  firstCrackS: number | null;
}

export function totals(roasts: RoastSummary[]): Totals {
  const weighed = roasts.filter(
    (r) => weightLossPct(r.green_weight_g, r.roasted_weight_g) !== null,
  );
  return {
    count: roasts.length,
    greenG: roasts.reduce((sum, r) => sum + (r.green_weight_g ?? 0), 0),
    roastedG: weighed.reduce((sum, r) => sum + (r.roasted_weight_g ?? 0), 0),
    lossPct: mean(
      weighed.map((r) => weightLossPct(r.green_weight_g, r.roasted_weight_g)).filter(finite),
    ),
    totalS: mean(roasts.map((r) => r.total_s).filter(finite)),
    dropBt: mean(roasts.map((r) => r.drop_bt).filter(finite)),
    dtrPct: mean(roasts.map((r) => r.dtr_pct).filter(finite)),
    firstCrackS: mean(roasts.map((r) => r.first_crack_s).filter(finite)),
  };
}

export interface Bucket {
  key: string;
  label: string;
  /** Green coffee, g. */
  greenG: number;
  count: number;
}

/** Green coffee per calendar month, oldest first, without gaps in between. */
export function perMonth(roasts: RoastSummary[]): Bucket[] {
  if (!roasts.length) return [];
  const sums = new Map<string, Bucket>();
  for (const r of roasts) {
    const d = new Date(r.roasted_at);
    const key = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
    const b = sums.get(key) ?? { key, label: key, greenG: 0, count: 0 };
    b.greenG += r.green_weight_g ?? 0;
    b.count += 1;
    sums.set(key, b);
  }
  const keys = [...sums.keys()].sort();
  const out: Bucket[] = [];
  let [y, m] = keys[0].split("-").map(Number);
  const [lastY, lastM] = keys[keys.length - 1].split("-").map(Number);
  while (y < lastY || (y === lastY && m <= lastM)) {
    const key = `${y}-${String(m).padStart(2, "0")}`;
    out.push(sums.get(key) ?? { key, label: key, greenG: 0, count: 0 });
    m += 1;
    if (m > 12) {
      m = 1;
      y += 1;
    }
  }
  return out;
}

/** Green coffee per origin country of the roast's bean, largest first. */
export function perOrigin(roasts: RoastSummary[], lots: Lot[]): Bucket[] {
  const byId = new Map(lots.map((l) => [l.id, l]));
  return group(roasts, (r) => {
    const lot = r.lot_id ? byId.get(r.lot_id) : undefined;
    return lot?.origin_country?.trim() || null;
  });
}

/** Green coffee per bean (lot), largest first. */
export function perLot(roasts: RoastSummary[], lots: Lot[]): Bucket[] {
  const byId = new Map(lots.map((l) => [l.id, l]));
  return group(roasts, (r) => {
    const lot = r.lot_id ? byId.get(r.lot_id) : undefined;
    return lot?.name ?? r.beans?.split("\n")[0]?.trim() ?? null;
  });
}

/** Green coffee per process of the roast's bean (natural, washed …), largest first. */
export function perProcess(roasts: RoastSummary[], lots: Lot[]): Bucket[] {
  const byId = new Map(lots.map((l) => [l.id, l]));
  return group(roasts, (r) => {
    const lot = r.lot_id ? byId.get(r.lot_id) : undefined;
    return lot?.process ?? null;
  });
}

/** Sums by `keyOf`; roasts without a key go together as an empty key. */
function group(roasts: RoastSummary[], keyOf: (r: RoastSummary) => string | null): Bucket[] {
  const sums = new Map<string, Bucket>();
  for (const r of roasts) {
    const key = keyOf(r) ?? "";
    const b = sums.get(key) ?? { key, label: key, greenG: 0, count: 0 };
    b.greenG += r.green_weight_g ?? 0;
    b.count += 1;
    sums.set(key, b);
  }
  return [...sums.values()].sort((a, b) => b.greenG - a.greenG || a.key.localeCompare(b.key));
}

export interface SeriesPoint {
  at: number;
  value: number;
  label: string;
}

/** One value per roast over time, for the trend charts; roasts without it are left out. */
export function series(
  roasts: RoastSummary[],
  pick: (r: RoastSummary) => number | null | undefined,
): SeriesPoint[] {
  const out: SeriesPoint[] = [];
  for (const r of roasts) {
    const value = pick(r);
    if (!finite(value)) continue;
    out.push({ at: new Date(r.roasted_at).getTime(), value, label: r.batch_no ?? r.title });
  }
  return out;
}

export const lossOf = (r: RoastSummary) => weightLossPct(r.green_weight_g, r.roasted_weight_g);
