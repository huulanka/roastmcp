import { describe, expect, it } from "vitest";

import type { PlannedAction, ProfileDetail, RoastSummary } from "@/api/types.ts";
import { expectedAt, heatChange, lotOf } from "./preview.ts";
import { TEMPLATE_MILESTONES, templateCurve } from "./profile.ts";

const burner = (t: number, value: number): PlannedAction => ({
  trigger: { at: "time", roast_time_s: t },
  actuator: "burner",
  value,
});
const plan = (recipe: PlannedAction[]) => ({
  milestones: TEMPLATE_MILESTONES,
  curve: templateCurve(TEMPLATE_MILESTONES),
  recipe,
});

describe("what a recipe change does to the heat", () => {
  it("finds the first difference", () => {
    const before = plan([burner(0, 85), burner(300, 70)]);
    expect(heatChange(plan([burner(0, 85), burner(300, 60)]), before)).toEqual({
      t: 300,
      more: false,
    });
    expect(heatChange(plan([burner(0, 85), burner(340, 70)]), before)).toEqual({
      t: 300,
      more: true,
    });
  });
  it("sees none in the same burner steps", () => {
    const p = plan([burner(0, 85)]);
    const air: PlannedAction = { ...burner(200, 40), actuator: "air" };
    expect(heatChange(plan([burner(0, 85), air]), p)).toBeNull();
  });
});

describe("the coffee of a profile", () => {
  const detail = { versions: [{ id: "v2" }, { id: "v1" }] } as ProfileDetail;
  const roast = (over: Partial<RoastSummary>) =>
    ({ profile_version_id: "v1", lot_id: "a", roasted_at: "2026-01-01", ...over }) as RoastSummary;
  it("is the one of its newest real roast", () => {
    expect(
      lotOf(detail, [
        roast({}),
        roast({ lot_id: "b", roasted_at: "2026-02-01", profile_version_id: "v2" }),
        roast({ lot_id: "c", roasted_at: "2026-03-01", simulated: true }),
        roast({ lot_id: "d", roasted_at: "2026-03-01", profile_version_id: "other" }),
      ]),
    ).toBe("b");
    expect(lotOf(detail, [])).toBeNull();
  });
});

describe("the expected temperature", () => {
  it("lies between two points, and nowhere after the end", () => {
    const points = [
      { t: 0, bt: 200 },
      { t: 10, bt: 180 },
    ];
    expect(expectedAt(points, 5)).toBe(190);
    expect(expectedAt(points, 10)).toBe(180);
    expect(expectedAt(points, 11)).toBeNull();
  });
});
