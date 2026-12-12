import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { api, ApiError } from "@/api/client.ts";
import type { Lot, RoastSummary } from "@/api/types.ts";
import {
  lossOf,
  perLot,
  perMonth,
  perOrigin,
  perProcess,
  PERIODS,
  roastsOfPeriod,
  series,
  totals,
  type Bucket,
  type PeriodKey,
  type SeriesPoint,
} from "@/lib/dashboard.ts";
import { PROCESSES } from "@/lib/lot.ts";
import { formatClock, formatNumber } from "@/lib/units.ts";
import { cn } from "@/lib/utils.ts";
import { toast } from "@/state/toasts.ts";

const kgText = (g: number) => `${formatNumber(g / 1000, g >= 10_000 ? 1 : 2)} kg`;

/**
 * The dashboard: how much coffee was roasted and how the roasts looked, from
 * the real roasts in the list (the simulator is left out) and the beans of the
 * inventory. Everything is computed here from the two lists the app already
 * has; nothing is stored.
 */
export function DashboardScreen() {
  const { t } = useTranslation();
  const [roasts, setRoasts] = useState<RoastSummary[] | null>(null);
  const [lots, setLots] = useState<Lot[]>([]);
  const [period, setPeriod] = useState<PeriodKey>("365d");

  useEffect(() => {
    let alive = true;
    // The archived beans too: their roasts count.
    Promise.all([api.roasts(), api.lots(), api.lots(true).catch(() => [] as Lot[])])
      .then(([r, l, archived]) => {
        if (!alive) return;
        setRoasts(r);
        setLots([...l, ...archived]);
      })
      .catch((e) => toast("warning", e instanceof ApiError ? e.message : String(e)));
    return () => {
      alive = false;
    };
  }, []);

  const inPeriod = useMemo(() => roastsOfPeriod(roasts ?? [], period), [roasts, period]);
  const sum = useMemo(() => totals(inPeriod), [inPeriod]);
  const months = useMemo(() => perMonth(inPeriod), [inPeriod]);
  const origins = useMemo(() => perOrigin(inPeriod, lots), [inPeriod, lots]);
  const beans = useMemo(() => perLot(inPeriod, lots), [inPeriod, lots]);
  const processes = useMemo(() => perProcess(inPeriod, lots), [inPeriod, lots]);
  const processName = (key: string) =>
    key ? t(PROCESSES.find(([k]) => k === key)?.[1] ?? key) : "";

  return (
    <main className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto p-gutter">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-[22px] font-semibold">{t("Dashboard")}</h1>
        <div
          role="radiogroup"
          aria-label={t("Period")}
          className="flex gap-1 rounded-lg bg-segment-track p-1"
        >
          {PERIODS.map((p) => (
            <button
              key={p.key}
              type="button"
              role="radio"
              aria-checked={period === p.key}
              onClick={() => setPeriod(p.key)}
              className={cn(
                "h-9 cursor-pointer rounded-md px-4 text-[15px] transition-colors duration-150 outline-none focus-visible:ring-3 focus-visible:ring-ring/50",
                period === p.key
                  ? "bg-surface-selected font-medium text-foreground shadow-sm"
                  : "text-muted-foreground hover:text-foreground",
              )}
            >
              {t(p.label)}
            </button>
          ))}
        </div>
      </div>

      {roasts === null ? null : inPeriod.length === 0 ? (
        <p className="text-muted-foreground">
          {t("No real roasts in this period yet. The simulator is not counted.")}
        </p>
      ) : (
        <>
          <section
            aria-label={t("Key figures")}
            className="grid grid-cols-2 gap-3 md:grid-cols-4 xl:grid-cols-8"
          >
            <Stat label={t("Roasts")} value={String(sum.count)} />
            <Stat label={t("Green coffee")} value={kgText(sum.greenG)} />
            <Stat label={t("Roasted coffee")} value={sum.roastedG ? kgText(sum.roastedG) : "–"} />
            <Stat
              label={t("Weight loss")}
              value={sum.lossPct === null ? "–" : `${formatNumber(sum.lossPct, 1)} %`}
            />
            <Stat
              label={t("Roast time")}
              value={sum.totalS === null ? "–" : `${formatClock(sum.totalS)} min`}
            />
            <Stat
              label={t("First crack")}
              value={sum.firstCrackS === null ? "–" : formatClock(sum.firstCrackS)}
            />
            <Stat
              label={t("DTR")}
              value={sum.dtrPct === null ? "–" : `${formatNumber(sum.dtrPct, 1)} %`}
            />
            <Stat
              label={t("Drop")}
              value={sum.dropBt === null ? "–" : `${formatNumber(sum.dropBt, 1)} °C`}
            />
          </section>

          <div className="grid gap-4 xl:grid-cols-2">
            <Card title={t("Green coffee per month")}>
              <Columns buckets={months} />
            </Card>
            <Card title={t("By origin")}>
              <BarList buckets={origins} none={t("No origin")} />
            </Card>
            <Card title={t("By bean")}>
              <BarList buckets={beans} none={t("No bean")} />
            </Card>
            <Card title={t("By process")}>
              <BarList
                buckets={processes.map((b) => ({ ...b, label: processName(b.key) }))}
                none={t("No process")}
              />
            </Card>
            <Card title={t("Weight loss per roast")}>
              <Trend points={series(inPeriod, lossOf)} unit="%" decimals={1} />
            </Card>
            <Card title={t("DTR per roast")}>
              <Trend points={series(inPeriod, (r) => r.dtr_pct)} unit="%" decimals={1} />
            </Card>
            <Card title={t("Roast time per roast")}>
              <Trend
                points={series(inPeriod, (r) => (r.total_s ? r.total_s / 60 : null))}
                unit="min"
                decimals={1}
              />
            </Card>
            <Card title={t("Drop temperature per roast")}>
              <Trend points={series(inPeriod, (r) => r.drop_bt)} unit="°C" decimals={1} />
            </Card>
          </div>
        </>
      )}
    </main>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex min-w-0 flex-col gap-1 rounded-xl border border-border px-3.5 py-3">
      <span className="truncate text-[13px] text-muted-foreground">{label}</span>
      <span className="truncate tabular text-[22px] font-semibold">{value}</span>
    </div>
  );
}

function Card({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="flex min-w-0 flex-col gap-3 rounded-xl border border-border p-4">
      <h2 className="text-[15px] font-medium">{title}</h2>
      {children}
    </section>
  );
}

/** Green coffee per month as columns, the amount above and the month below. */
function Columns({ buckets }: { buckets: Bucket[] }) {
  const { t } = useTranslation();
  const max = Math.max(...buckets.map((b) => b.greenG), 1);
  return (
    <div
      role="img"
      aria-label={t("Green coffee per month")}
      className="flex h-56 items-end gap-1.5 border-b"
      style={{ borderColor: "var(--chart-grid)" }}
    >
      {buckets.map((b) => (
        <div
          key={b.key}
          title={`${b.label}: ${kgText(b.greenG)}, ${t("{{n}} roasts", { n: b.count })}`}
          className="flex h-full min-w-0 flex-1 flex-col justify-end gap-1"
        >
          <span className="truncate text-center tabular text-[12px] text-muted-foreground">
            {b.greenG ? formatNumber(b.greenG / 1000, 1) : ""}
          </span>
          <div
            className="rounded-t-sm"
            style={{
              height: `${(b.greenG / max) * 80}%`,
              background: "var(--chart-bt)",
            }}
          />
          <span className="truncate pt-1 pb-1 text-center tabular text-[12px] text-muted-foreground">
            {b.label.slice(2)}
          </span>
        </div>
      ))}
    </div>
  );
}

/** Horizontal bars with the name, the amount and the number of roasts. */
function BarList({ buckets, none }: { buckets: Bucket[]; none: string }) {
  const { t } = useTranslation();
  const max = Math.max(...buckets.map((b) => b.greenG), 1);
  const total = buckets.reduce((s, b) => s + b.greenG, 0) || 1;
  return (
    <ul className="flex flex-col gap-2.5">
      {buckets.slice(0, 12).map((b) => (
        <li key={b.key} className="flex flex-col gap-1">
          <div className="flex items-baseline justify-between gap-3 text-[14px]">
            <span className="truncate">{b.label || none}</span>
            <span className="shrink-0 tabular text-muted-foreground">
              {kgText(b.greenG)} · {formatNumber((b.greenG / total) * 100, 0)} % ·{" "}
              {t("{{n}} roasts", { n: b.count })}
            </span>
          </div>
          <div className="h-2 rounded-pill bg-surface-raised">
            <div
              className="h-2 rounded-pill bg-brand"
              style={{ width: `${(b.greenG / max) * 100}%` }}
            />
          </div>
        </li>
      ))}
    </ul>
  );
}

/** One value per roast over time, with the mean as a dashed line. */
function Trend({
  points,
  unit,
  decimals,
}: {
  points: SeriesPoint[];
  unit: string;
  decimals: number;
}) {
  const { t } = useTranslation();
  if (points.length === 0) return <p className="text-muted-foreground">{t("No data yet.")}</p>;
  const values = points.map((p) => p.value);
  const mean = values.reduce((a, b) => a + b, 0) / values.length;
  const lo = Math.min(...values);
  const hi = Math.max(...values);
  const pad = (hi - lo || 1) * 0.15;
  const [y0, y1] = [lo - pad, hi + pad];
  const first = points[0].at;
  const span = points[points.length - 1].at - first || 1;
  const x = (at: number) => (points.length === 1 ? 300 : 12 + ((at - first) / span) * 576);
  const y = (v: number) => 148 - ((v - y0) / (y1 - y0)) * 136;
  const fmt = (v: number) => `${formatNumber(v, decimals)} ${unit}`;
  return (
    <div className="flex flex-col gap-1.5">
      <svg
        role="img"
        aria-label={t("Mean {{value}}", { value: fmt(mean) })}
        viewBox="0 0 600 160"
        className="w-full"
      >
        <line
          x1={0}
          x2={600}
          y1={y(mean)}
          y2={y(mean)}
          stroke="var(--chart-reference)"
          strokeWidth={1}
          strokeDasharray="6 6"
        />
        <polyline
          fill="none"
          stroke="var(--chart-ror)"
          strokeWidth={2}
          points={points.map((p) => `${x(p.at)},${y(p.value)}`).join(" ")}
        />
        {points.map((p) => (
          <circle
            key={`${p.at}-${p.label}`}
            cx={x(p.at)}
            cy={y(p.value)}
            r={4}
            fill="var(--chart-ror)"
          >
            <title>{`${p.label}: ${fmt(p.value)}`}</title>
          </circle>
        ))}
      </svg>
      <div className="flex justify-between tabular text-[13px] text-muted-foreground">
        <span>
          {t("Min")} {fmt(lo)}
        </span>
        <span>
          {t("Mean")} {fmt(mean)}
        </span>
        <span>
          {t("Max")} {fmt(hi)}
        </span>
      </div>
    </div>
  );
}
