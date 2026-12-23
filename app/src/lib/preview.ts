import type { PlannedAction, PreviewPoint, ProfileDetail, RoastSummary } from "@/api/types.ts";
import { type CurvePoint, type Milestones, plannedTime } from "./profile.ts";

/** A recipe's effect beside another version's. */
export interface PreviewChange {
  /** Warmer (+) or cooler (−) at DROP, °C. */
  dropC: number;
  /** The first burner difference: when, and whether it is more heat. */
  heat: { t: number; more: boolean } | null;
}

/** The coffee this profile was last roasted with, so its roasts count more. */
export function lotOf(detail: ProfileDetail, roasts: readonly RoastSummary[]): string | null {
  const versions = new Set(detail.versions.map((v) => v.id));
  const newest = roasts
    .filter((r) => !r.simulated && r.lot_id && versions.has(r.profile_version_id ?? ""))
    .sort((a, b) => b.roasted_at.localeCompare(a.roasted_at))[0];
  return newest?.lot_id ?? null;
}

interface Planned {
  curve: readonly CurvePoint[];
  milestones: Milestones;
  recipe: readonly PlannedAction[];
}

function burnerSteps({ curve, milestones, recipe }: Planned): { t: number; v: number }[] {
  return recipe
    .filter((s) => s.actuator === "burner")
    .map((s) => ({ t: plannedTime(s.trigger, milestones, curve), v: s.value }))
    .filter((s): s is { t: number; v: number } => s.t !== null)
    .sort((a, b) => a.t - b.t);
}

/** Where the burner first differs from `before`, by the plan's clock. */
export function heatChange(now: Planned, before: Planned): PreviewChange["heat"] {
  const a = burnerSteps(now);
  const b = burnerSteps(before);
  const at = (steps: { t: number; v: number }[], t: number) =>
    steps.filter((s) => s.t <= t).at(-1)?.v ?? null;
  const end = Math.min(now.milestones.drop.t, before.milestones.drop.t);
  const times = [...new Set([...a, ...b].map((s) => s.t))].sort((x, y) => x - y);
  for (const t of times) {
    if (t >= end) break;
    const x = at(a, t);
    const y = at(b, t);
    if (x !== null && y !== null && x !== y) return { t, more: x > y };
  }
  return null;
}

/** The expected temperature at `t`, between two points of the answer. */
export function expectedAt(points: readonly PreviewPoint[], t: number): number | null {
  const i = points.findIndex((p) => p.t >= t);
  if (i < 0) return null;
  const b = points[i];
  const a = points[i - 1];
  if (!a || b.t === t) return b.t === t ? b.bt : null;
  return a.bt + ((b.bt - a.bt) * (t - a.t)) / (b.t - a.t);
}
