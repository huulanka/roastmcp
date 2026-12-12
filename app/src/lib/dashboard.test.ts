import { describe, expect, it } from "vitest";

import type { Lot, RoastSummary } from "@/api/types.ts";
import {
  perLot,
  perMonth,
  perOrigin,
  perProcess,
  roastsOfPeriod,
  series,
  totals,
  lossOf,
} from "./dashboard.ts";

const roast = (o: Partial<RoastSummary>): RoastSummary => ({
  id: Math.random().toString(),
  title: "t",
  roasted_at: "2026-11-10T17:00:00Z",
  total_s: 600,
  drop_bt: 200,
  green_weight_g: 200,
  roasted_weight_g: 172,
  ...o,
});
const lot = (o: Partial<Lot>): Lot => ({
  id: "l",
  name: "Lot",
  archived: false,
  created_at: "2026-01-01T00:00:00Z",
  stock_g: 0,
  ...o,
});

describe("dashboard", () => {
  const now = new Date("2026-12-12T12:00:00Z");
  const all = [
    roast({ roasted_at: "2026-09-01T10:00:00Z", lot_id: "a", dtr_pct: 15, first_crack_s: 500 }),
    roast({ roasted_at: "2026-11-10T10:00:00Z", lot_id: "a", dtr_pct: 17, total_s: 660 }),
    roast({ roasted_at: "2026-12-05T10:00:00Z", lot_id: "b", roasted_weight_g: null }),
    roast({ roasted_at: "2026-12-06T10:00:00Z", simulated: true }),
  ];

  it("leaves out the simulator and roasts outside the period", () => {
    expect(roastsOfPeriod(all, "all", now)).toHaveLength(3);
    expect(roastsOfPeriod(all, "30d", now)).toHaveLength(1);
    expect(roastsOfPeriod(all, "365d", now).map((r) => r.roasted_at.slice(0, 7))).toEqual([
      "2026-09",
      "2026-11",
      "2026-12",
    ]);
  });

  it("totals the weights and averages only what is known", () => {
    const t = totals(roastsOfPeriod(all, "all", now));
    expect(t.count).toBe(3);
    expect(t.greenG).toBe(600);
    // The third roast was not weighed out: it has no loss and no roasted weight.
    expect(t.roastedG).toBe(344);
    expect(t.lossPct).toBeCloseTo(14, 5);
    expect(t.totalS).toBeCloseTo(620, 5);
    expect(t.dtrPct).toBe(16);
    expect(t.firstCrackS).toBe(500);
    expect(totals([]).lossPct).toBeNull();
  });

  it("sums per month without gaps", () => {
    const months = perMonth(roastsOfPeriod(all, "all", now));
    expect(months.map((m) => [m.key, m.greenG, m.count])).toEqual([
      ["2026-09", 200, 1],
      ["2026-10", 0, 0],
      ["2026-11", 200, 1],
      ["2026-12", 200, 1],
    ]);
    expect(perMonth([])).toEqual([]);
  });

  it("groups by origin, bean and process, largest first", () => {
    const lots = [
      lot({ id: "a", name: "Utengule / Natural", origin_country: "Tansania", process: "natural" }),
      lot({ id: "b", name: "Milenio", origin_country: "Costa Rica", process: "honey" }),
    ];
    const r = roastsOfPeriod(all, "all", now);
    expect(perOrigin(r, lots).map((b) => [b.label, b.greenG])).toEqual([
      ["Tansania", 400],
      ["Costa Rica", 200],
    ]);
    expect(perLot(r, lots)[0].label).toBe("Utengule / Natural");
    expect(perProcess(r, lots).map((b) => b.label)).toEqual(["natural", "honey"]);
    // A roast without a bean falls under the empty key.
    expect(perOrigin([roast({})], lots)[0].key).toBe("");
  });

  it("makes a series without the roasts that lack the value", () => {
    const r = roastsOfPeriod(all, "all", now);
    expect(series(r, (x) => x.dtr_pct)).toHaveLength(2);
    expect(series(r, lossOf).map((p) => Math.round(p.value))).toEqual([14, 14]);
  });
});
