import { useTranslation } from "react-i18next";

import type { PreviewChange } from "@/lib/preview.ts";
import type { Milestones } from "@/lib/profile.ts";
import { formatClock, formatNumber } from "@/lib/units.ts";
import type { PreviewState } from "@/state/preview.ts";

function Figure({ name, value, note }: { name: string; value: string; note: string }) {
  return (
    <div className="flex min-w-0 flex-col">
      <dt className="truncate text-[13px] text-muted-foreground">{name}</dt>
      <dd className="flex min-w-0 items-baseline gap-2">
        <span className="shrink-0 tabular text-lg font-semibold">{value}</span>
        <span className="truncate tabular text-[13px] text-muted-foreground" title={note}>
          {note}
        </span>
      </dd>
    </div>
  );
}

/** The three figures under the curve: DROP, first crack, and what changed. */
export function PreviewFigures({
  state,
  milestones,
  against,
}: {
  state: PreviewState;
  milestones: Milestones;
  /** The version compared with, and how the burner differs from it. */
  against: { version: number; heat: PreviewChange["heat"] } | null;
}) {
  const { t } = useTranslation();
  const { now, before, problem } = state;
  if (!now)
    return (
      <p className="shrink-0 text-[13px] text-muted-foreground" role="status">
        {problem
          ? t("No preview: {{why}}", { why: problem })
          : t("Working out what this recipe will do…")}
      </p>
    );

  const deg = (v: number) => `${formatNumber(v, 0)} °C`;
  const { drop } = now;
  const range =
    drop.low !== undefined && drop.high !== undefined
      ? t("{{low}}–{{high}} °C, plan {{plan}}", {
          low: formatNumber(drop.low, 0),
          high: formatNumber(drop.high, 0),
          plan: deg(milestones.drop.bt),
        })
      : t("plan {{plan}}", { plan: deg(milestones.drop.bt) });
  const diff = before ? Math.round(drop.bt - before.drop.bt) : 0;
  const heat = against?.heat;
  return (
    <section aria-label={t("Expected with this recipe")} className="flex shrink-0 flex-col gap-1.5">
      <p className="flex items-center gap-2 text-[13px] text-muted-foreground">
        <span
          aria-hidden
          className="w-6 shrink-0 border-t-2 border-dashed border-[var(--chart-forecast)]"
        />
        <span className="truncate">
          {t("Expected with this recipe")}
          {" · "}
          {now.calibrated
            ? now.lot_roasts > 0
              ? t("learned from {{n}} roasts, {{k}} of them with this coffee", {
                  n: now.roasts,
                  k: now.lot_roasts,
                })
              : t("learned from {{n}} roasts", { n: now.roasts })
            : t("not enough roasts yet, so without a range")}
        </span>
      </p>
      <dl className="grid grid-cols-1 gap-x-6 gap-y-2 sm:grid-cols-3">
        <Figure
          name={t("Expected at {{time}}", { time: formatClock(drop.t) })}
          value={deg(drop.bt)}
          note={range}
        />
        <Figure
          name={t("{{bt}}, first crack in the plan", { bt: deg(milestones.firstCrack.bt) })}
          value={now.first_crack_s === null ? t("not reached") : formatClock(now.first_crack_s)}
          note={t("plan {{plan}}", { plan: formatClock(milestones.firstCrack.t) })}
        />
        {against && before && (
          <Figure
            name={t("Compared with v{{n}}", { n: against.version })}
            value={
              diff === 0
                ? t("same at drop")
                : diff > 0
                  ? t("{{d}} °C hotter", { d: diff })
                  : t("{{d}} °C cooler", { d: -diff })
            }
            note={
              heat
                ? heat.more
                  ? t("more heat from {{time}}", { time: formatClock(heat.t) })
                  : t("less heat from {{time}}", { time: formatClock(heat.t) })
                : t("same burner steps")
            }
          />
        )}
      </dl>
    </section>
  );
}
