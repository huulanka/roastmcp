import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { api } from "@/api/client.ts";
import type { Snapshot } from "@/api/types.ts";
import { LiveForecast } from "@/components/LiveForecast.tsx";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog.tsx";
import { ActionLog } from "@/components/ActionLog.tsx";
import { CoachCard } from "@/components/CoachCard.tsx";
import { Controls } from "@/components/Controls.tsx";
import {
  CurveLegend,
  PhaseLine,
  RoastScaleBar,
  type PanelView,
  type ScaleMarker,
} from "@/components/Curve.tsx";
import { HeardBannerBar, MicDialog, MicPill } from "@/components/Hearing.tsx";
import { SoundView } from "@/components/SoundView.tsx";
import { SavedDialog, StopDialog } from "@/components/Dialogs.tsx";
import { PlanCard } from "@/components/PlanCard.tsx";
import { StartDialog } from "@/components/StartDialog.tsx";
import { EventSegments, PrimaryButton } from "@/components/EventRow.tsx";
import { PreheatCard } from "@/components/Preheat.tsx";
import { Readouts } from "@/components/Readouts.tsx";
import { RecipeCue } from "@/components/RecipeCue.tsx";
import {
  RoastChart,
  type ChartOverlay,
  type ChartPop,
  type ChartView,
} from "@/components/RoastChart.tsx";
import { BeanMark } from "@/components/TopBar.tsx";
import { Button } from "@/components/ui/button.tsx";
import {
  EVENT_NAME,
  buildChartData,
  rorStart,
  buildMarkers,
  chargeTime,
  developmentBand,
  mergeReference,
} from "@/lib/chartData.ts";
import { heardBanner } from "@/lib/hearing.ts";
import { planPreheat, planProgress } from "@/lib/plan.ts";
import {
  isAiHolder,
  isRecording,
  latestAiNote,
  nextAction,
  rorAlert,
  rorDelta,
} from "@/lib/roast.ts";
import { formatClock, formatNumber } from "@/lib/units.ts";
import {
  attempt,
  clearJustSaved,
  emergencyStop,
  confirmHeard,
  markEvent,
  useJustSaved,
} from "@/state/actions.ts";
import { nudge } from "@/state/controls.ts";
import { applySnapshot, useLive } from "@/state/live.ts";
import { useReferenceCurve } from "@/state/reference.ts";

/** Enter belongs to text fields, dialogs and menus; everywhere else it is the next event. */
function enterIsOurs(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el || !el.closest) return true;
  if (el.isContentEditable) return false;
  if (["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName)) return false;
  if (el.closest("[role=dialog],[role=alertdialog],[data-slot=popover-content],[data-estop]"))
    return false;
  return true;
}

function Disconnected({
  snapshot,
  onConnect,
}: {
  snapshot: Snapshot | null;
  onConnect: () => void;
}) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const connecting = snapshot?.connection === "connecting" || busy;
  const simulator = async () => {
    setBusy(true);
    await attempt(async () => applySnapshot(await api.connect(true)));
    setBusy(false);
  };
  return (
    <div className="grid flex-1 place-items-center p-gutter">
      <div className="flex max-w-md flex-col items-center gap-5 text-center">
        <BeanMark className="size-12" />
        <div className="flex flex-col gap-2">
          <h1 className="text-2xl font-semibold">{t("No roaster connected")}</h1>
          <p className="text-[15px] leading-relaxed text-muted-foreground">
            {snapshot?.connection_error ??
              t("Connect the roaster, or try everything with the built-in simulator.")}
          </p>
        </div>
        <div className="flex flex-wrap justify-center gap-3">
          <Button size="lg" disabled={connecting} onClick={onConnect}>
            {connecting ? t("Connecting…") : t("Connect roaster")}
          </Button>
          <Button
            size="lg"
            variant="secondary"
            disabled={connecting}
            onClick={() => void simulator()}
          >
            {t("Start simulator")}
          </Button>
        </div>
      </div>
    </div>
  );
}

const CHART_VIEW_KEY = "roastmcp.chartView";
const PANEL_KEY = "roastmcp.panel";

function storedPanel(): PanelView {
  try {
    return localStorage.getItem(PANEL_KEY) === "sound" ? "sound" : "curve";
  } catch {
    return "curve";
  }
}

function storedChartView(): ChartView {
  try {
    return localStorage.getItem(CHART_VIEW_KEY) === "follow" ? "follow" : "whole";
  } catch {
    return "whole";
  }
}

export function RoastScreen({ onConnect }: { onConnect: () => void }) {
  const { t } = useTranslation();
  const { snapshot, points, notes, controlLog, pops } = useLive();
  const [panel, setPanel] = useState<PanelView>(storedPanel);
  const changePanel = (v: PanelView) => {
    setPanel(v);
    try {
      localStorage.setItem(PANEL_KEY, v);
    } catch {
      /* private window: not remembered */
    }
  };
  const [micOpen, setMicOpen] = useState(false);
  const [dismissed, setDismissed] = useState<ReadonlySet<string>>(() => new Set());
  const [startOpen, setStartOpen] = useState(false);
  const [stopOpen, setStopOpen] = useState(false);
  const [logOpen, setLogOpen] = useState(false);
  const [chartView, setChartView] = useState<ChartView>(storedChartView);
  const changeChartView = (v: ChartView) => {
    setChartView(v);
    try {
      localStorage.setItem(CHART_VIEW_KEY, v);
    } catch {
      /* private window: not remembered */
    }
  };
  const savedId = useJustSaved();

  const events = snapshot?.events;
  const base = snapshot?.charge_t ?? (events ? chargeTime(events) : null);
  const refStatus = snapshot?.reference ?? null;
  const refCurve = useReferenceCurve(refStatus?.id ?? null);
  const connected = snapshot?.connection === "connected";
  const recording = snapshot ? isRecording(snapshot.state) : false;
  // A profile as the plan brings its recipe; the daemon names the next step
  // and whether it sets it itself (ADR 0017, ADR 0019).
  const nextStep = recording ? (refStatus?.next_step ?? null) : null;

  const live = useMemo(
    () => buildChartData(points, base, rorStart(events ?? [], base)),
    [points, base, events],
  );
  const data = useMemo(
    () =>
      base !== null && refCurve
        ? mergeReference(live, refCurve.points, rorStart(refCurve.events, 0))
        : live,
    [live, base, refCurve],
  );
  const markers = useMemo(
    () => buildMarkers(events ?? [], base, (k) => t(EVENT_NAME[k])),
    [events, base, t],
  );
  const band = useMemo(
    () => developmentBand(events ?? [], base, snapshot?.t ?? null),
    [events, base, snapshot?.t],
  );
  const dRor = useMemo(() => rorDelta(live.x, live.ror), [live]);
  const chartPops = useMemo<ChartPop[]>(
    () => pops.map((p) => ({ x: p.t - (base ?? 0), high: p.band === "high" })),
    [pops, base],
  );
  const banner = snapshot && recording ? heardBanner(snapshot, dismissed) : null;
  const dismissBanner = (key: string) => setDismissed((d) => new Set(d).add(key));
  const note = useMemo(() => latestAiNote(notes), [notes]);

  const projection = snapshot?.projection ?? null;
  // The digital twin's forecast takes the place of the straight line.
  const forecast = (recording && snapshot?.forecast) || null;
  // A milestone the bean temperature has already passed is no longer a target.
  const rawNext = projection?.next ?? null;
  const next =
    rawNext && !(typeof snapshot?.bt === "number" && rawNext.bt < snapshot.bt) ? rawNext : null;
  const nextLabel = next
    ? next.kind === "drop"
      ? next.eta_s !== null && !forecast
        ? t("Drop {{bt}}° ~ in {{eta}}", {
            bt: formatNumber(next.bt, 0),
            eta: formatClock(next.eta_s),
          })
        : t("Drop {{bt}}°", { bt: formatNumber(next.bt, 0) })
      : next.eta_s !== null
        ? t("First crack ~ in {{eta}} at ~{{bt}}°", {
            eta: formatClock(next.eta_s),
            bt: formatNumber(next.bt, 0),
          })
        : t("First crack ~ {{bt}}°", { bt: formatNumber(next.bt, 0) })
    : null;

  // The plan's targets (ADR 0014). Its drop temperature is the drop milestone
  // on the chart, in place of the reference's.
  const plan = recording ? (snapshot?.recording?.plan ?? null) : null;
  const firstCrackT = events?.find((e) => e.kind === "first_crack_start")?.t ?? null;
  const planProg = planProgress(plan, {
    t: snapshot?.t ?? null,
    bt: snapshot?.bt ?? null,
    ror: snapshot?.ror ?? null,
    chargeT: base,
    firstCrackT,
  });
  // One estimate on screen: the forecast's window, not the straight line's.
  const planDrop = planProg.drop && forecast ? { ...planProg.drop, eta_s: null } : planProg.drop;
  const hasPlanDrop = planDrop !== null;
  const showDrop =
    planDrop !== null &&
    planDrop.remaining > 0 &&
    (firstCrackT !== null || !next || next.kind === "drop");
  const dropBt = showDrop ? planDrop.target : null;
  const dropLabel = showDrop
    ? planDrop.eta_s !== null
      ? t("Target drop {{bt}}° ~ in {{eta}}", {
          bt: formatNumber(planDrop.target, 0),
          eta: formatClock(planDrop.eta_s),
        })
      : t("Target drop {{bt}}°", { bt: formatNumber(planDrop.target, 0) })
    : null;

  const overlay = useMemo<ChartOverlay>(() => {
    const t0 = snapshot?.t ?? null;
    const bt = snapshot?.bt ?? null;
    if (!recording || t0 === null || bt === null)
      return { now: null, projected: null, target: null };
    const x = t0 - (base ?? 0);
    const bt60 = base !== null && !forecast ? (projection?.bt_60s ?? null) : null;
    return {
      now: { x, bt },
      projected: bt60 !== null ? { x: x + 60, bt: bt60 } : null,
      target:
        base === null
          ? null
          : dropBt !== null && dropLabel !== null
            ? { bt: dropBt, label: dropLabel }
            : // With a planned drop temperature, the reference's drop is no target.
              next && nextLabel && !(hasPlanDrop && next.kind === "drop")
              ? { bt: next.bt, label: nextLabel }
              : null,
    };
  }, [
    snapshot?.t,
    snapshot?.bt,
    recording,
    base,
    projection?.bt_60s,
    forecast,
    next,
    nextLabel,
    dropBt,
    dropLabel,
    hasPlanDrop,
  ]);

  const refEvents = refCurve?.events ?? refStatus?.events ?? [];
  const refDrop = refEvents.find((e) => e.kind === "drop");
  const refCharge = refEvents.find((e) => e.kind === "charge");
  const fcEv = events?.find((e) => e.kind === "first_crack_start");
  const alert = rorAlert({
    delta: dRor,
    sinceCharge: base !== null && typeof snapshot?.t === "number" ? snapshot.t - base : null,
    firstCrack: base !== null && fcEv ? fcEv.t - base : null,
    roastS: refDrop && refCharge ? refDrop.t - refCharge.t : null,
    dropped: !!events?.some((e) => e.kind === "drop"),
  });
  const scaleRef: ScaleMarker | null =
    typeof refDrop?.bt === "number"
      ? { bt: refDrop.bt, label: t("Reference drop {{bt}}°", { bt: formatNumber(refDrop.bt, 0) }) }
      : null;
  const scaleTarget: ScaleMarker | null =
    next && nextLabel ? { bt: next.bt, label: nextLabel } : null;

  const action = snapshot ? nextAction(snapshot.state, connected, snapshot.events) : null;
  const runPrimary = () => {
    if (!action) return;
    if (action.type === "start") setStartOpen(true);
    else if (action.type === "stop") setStopOpen(true);
    else void markEvent(action.kind);
  };
  // Right after a heard crack, Enter answers "yes" at the time it was heard,
  // or marks it anew (the person's mark wins). The button keeps its meaning.
  const onEnter = () => {
    if (!banner?.enter) runPrimary();
    else void (banner.state === "ask" ? confirmHeard(banner.kind) : markEvent(banner.kind));
  };
  const enterRef = useRef(onEnter);
  useEffect(() => {
    enterRef.current = onEnter;
  });

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void emergencyStop();
        return;
      }
      if (e.ctrlKey || e.metaKey || e.altKey || e.repeat) return;
      if (e.key === "Enter") {
        if (!enterIsOurs(e.target)) return;
        e.preventDefault();
        enterRef.current();
        return;
      }
      const el = e.target as HTMLElement | null;
      if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT"))
        return;
      const map: Record<string, ["burner" | "air", number]> = {
        // Five steps of 1 % each, as Artisan's ±5 % buttons.
        q: ["burner", 5],
        a: ["burner", -5],
        w: ["air", 5],
        s: ["air", -5],
      };
      const hit = map[e.key.toLowerCase()];
      const snap = snapshot;
      if (!hit || !snap?.machine || !snap.safety.connected || snap.safety.emergency_stop) return;
      const spec = snap.machine.actuators.find((x) => x.actuator === hit[0]);
      if (spec) nudge(spec, snap.safety.actuators[hit[0]] ?? 0, hit[1]);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [snapshot]);

  if (!snapshot || (!connected && points.length === 0)) {
    return <Disconnected snapshot={snapshot} onConnect={onConnect} />;
  }

  const preRoast = connected && base === null && snapshot.preheat !== undefined;
  // The plan's CHARGE temperature and air are the preheat's (ADR 0018).
  const preheatPlan = planPreheat(refStatus?.charge_bt, refCurve?.actions);
  // The coach speaks for an AI; without one it would only take room.
  const holder = snapshot.safety.lease_holder;
  const coachShown = note !== null || snapshot.safety.ai_suspended || isAiHolder(holder);
  const controlsOff = !snapshot.safety.connected || snapshot.safety.emergency_stop;
  const chartLabel = t("Roast curve: bean {{bt}} °C at {{time}}, RoR {{ror}} °C/min", {
    bt: formatNumber(snapshot.bt),
    time: formatClock(base !== null && snapshot.t !== null ? snapshot.t - base : snapshot.t),
    ror: formatNumber(snapshot.ror),
  });

  return (
    <main className="flex min-h-0 flex-1 flex-col gap-section overflow-y-auto p-gutter lg:flex-row lg:overflow-hidden">
      <section
        aria-label={t("Curve")}
        className="flex min-h-0 min-w-0 flex-[999_1_40rem] flex-col gap-3.5"
      >
        <CurveLegend
          reference={refStatus ? refStatus.title : null}
          projection={overlay.projected !== null}
          forecast={forecast !== null}
          onClearReference={() =>
            void attempt(async () => applySnapshot(await api.setReference(null)))
          }
          view={chartView}
          onView={changeChartView}
          panel={panel}
          onPanel={changePanel}
          mic={connected ? <MicPill snapshot={snapshot} onOpen={() => setMicOpen(true)} /> : null}
        />
        <div className="flex h-[22rem] min-h-0 flex-col lg:h-auto lg:min-h-44 lg:flex-1">
          {panel === "sound" ? (
            <SoundView snapshot={snapshot} pops={pops} base={base} />
          ) : (
            <RoastChart
              data={data}
              markers={markers}
              band={band}
              overlay={overlay}
              pops={chartPops}
              forecast={forecast?.points}
              minSpanS={720}
              actuators
              view={chartView}
              label={chartLabel}
            />
          )}
        </div>
        {forecast && <LiveForecast forecast={forecast} />}
        {banner && (
          <HeardBannerBar banner={banner} base={base} onDismiss={() => dismissBanner(banner.key)} />
        )}
        {base !== null && (
          <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2">
            <PhaseLine phases={snapshot.phases} />
            {plan && <PlanCard plan={plan} progress={{ ...planProg, drop: planDrop }} />}
          </div>
        )}
        <RoastScaleBar bt={snapshot.bt} target={scaleTarget} reference={scaleRef} />
        <EventSegments snapshot={snapshot} />
        <div className="flex flex-wrap items-center justify-end gap-3">
          {controlLog.length > 0 && (
            <Button variant="ghost" onClick={() => setLogOpen(true)}>
              {t("History")}
            </Button>
          )}
          {recording && action?.type !== "stop" && (
            <Button variant="ghost" onClick={() => setStopOpen(true)}>
              {t("End recording")}
            </Button>
          )}
          <PrimaryButton action={action} onRun={runPrimary} enter={!banner?.enter} />
        </div>
      </section>
      <aside
        aria-label={t("Readings and controls")}
        className="flex min-h-0 flex-[1_1_20rem] flex-col gap-4 lg:max-w-[23rem] lg:overflow-y-auto"
      >
        <Readouts snapshot={snapshot} rorDelta={dRor} alert={alert} />
        <Controls
          machine={snapshot.machine}
          safety={snapshot.safety}
          preheating={!!snapshot.preheat}
          autopilot={snapshot.autopilot?.state === "active"}
          top={
            preRoast ? (
              <PreheatCard
                preheat={snapshot.preheat ?? null}
                bt={snapshot.bt}
                plan={preheatPlan}
                disabled={controlsOff}
              />
            ) : nextStep && base !== null ? (
              <RecipeCue next={nextStep} disabled={controlsOff} />
            ) : null
          }
        />
        {coachShown && <CoachCard snapshot={snapshot} note={note} />}
      </aside>
      <Dialog open={logOpen} onOpenChange={setLogOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t("History")}</DialogTitle>
            <DialogDescription>
              {t("Every change to burner, air and drum: who asked, and what the machine did.")}
            </DialogDescription>
          </DialogHeader>
          <ActionLog entries={controlLog} base={base} machine={snapshot.machine} />
        </DialogContent>
      </Dialog>
      <SavedDialog key={savedId ?? "none"} roastId={savedId} onClose={clearJustSaved} />
      <StartDialog open={startOpen} onOpenChange={setStartOpen} />
      <StopDialog open={stopOpen} onOpenChange={setStopOpen} />
      <MicDialog open={micOpen} onOpenChange={setMicOpen} />
    </main>
  );
}
