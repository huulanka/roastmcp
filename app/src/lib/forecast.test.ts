import { describe, expect, it } from "vitest";

import type { Forecast } from "@/api/types.ts";
import { dropWindow, inMinutes } from "./forecast.ts";

const forecast: Forecast = {
  points: Array.from({ length: 25 }, (_, i) => ({
    t: 341.3 + i * 10,
    bt: 170 + i,
    low: 169 + i,
    high: 171 + i,
  })),
  drop: { bt: 205, from_s: 553.2, to_s: 612.8 },
  with_recipe: true,
};

describe("the live forecast", () => {
  it("reads the range some minutes ahead", () => {
    expect(inMinutes(forecast, 2)).toEqual({ bt: 182, low: 181, high: 183 });
    expect(inMinutes(forecast, 4)?.bt).toBe(194);
    expect(inMinutes(forecast, 5)).toBeNull();
  });
  it("widens the drop time to 10 s and keeps what is unknown", () => {
    expect(dropWindow(forecast)).toEqual({ bt: 205, from: 550, to: 620 });
    const never = { ...forecast, drop: { bt: 205, from_s: null, to_s: null } };
    expect(dropWindow(never)).toEqual({ bt: 205, from: null, to: null });
    expect(dropWindow({ ...forecast, drop: null })).toBeNull();
  });
});
