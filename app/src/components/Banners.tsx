import { useEffect, useRef, useState } from "react";
import { AlertTriangle, CircleAlert, Flame, WifiOff, X } from "lucide-react";
import i18n from "i18next";
import { useTranslation } from "react-i18next";

import { api, ApiError } from "@/api/client.ts";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog.tsx";
import { Button } from "@/components/ui/button.tsx";
import { cn } from "@/lib/utils.ts";
import { beep, gong } from "@/state/audio.ts";
import { applySnapshot, hasToken, useLive } from "@/state/live.ts";
import { setActuator } from "@/state/controls.ts";
import { alarmText } from "@/lib/alarms.ts";
import { dismissToast, toast, useToasts } from "@/state/toasts.ts";

function Bar({
  tone,
  icon,
  children,
  action,
}: {
  tone: "critical" | "warning";
  icon: React.ReactNode;
  children: React.ReactNode;
  action?: React.ReactNode;
}) {
  return (
    <div
      role="alert"
      className={cn(
        "flex min-h-13 items-center gap-3 border-b px-gutter py-2 text-[15px]",
        tone === "critical"
          ? "border-estop/40 bg-estop/12 text-danger-text"
          : "border-border bg-surface text-warning-text",
      )}
    >
      {icon}
      <span className="flex-1">{children}</span>
      {action}
    </div>
  );
}

export function Banners() {
  const { t } = useTranslation();
  const { snapshot, reachable, authError } = useLive();
  const [confirm, setConfirm] = useState(false);
  const safety = snapshot?.safety;
  const machine = snapshot?.machine;
  const burner = safety?.actuators.burner;
  const heaterOn =
    snapshot?.connection === "connected" &&
    snapshot.state === "connected" &&
    !snapshot.preheat &&
    !safety?.emergency_stop &&
    typeof burner === "number" &&
    burner > 0;

  return (
    <>
      {(!reachable || authError) && (
        <Bar tone="critical" icon={<WifiOff className="size-4" />}>
          {authError || !hasToken()
            ? t(
                "Missing or invalid access token. Open the URL printed by the daemon (it ends in #token=…).",
              )
            : t("Daemon not reachable. Retrying… Controls may be stale: stay at the roaster.")}
        </Bar>
      )}
      {safety?.emergency_stop && (
        <Bar
          tone="critical"
          icon={<CircleAlert className="size-5" />}
          action={
            <Button variant="secondary" size="sm" onClick={() => setConfirm(true)}>
              {t("Reset")}
            </Button>
          }
        >
          <span className="text-base font-semibold">{t("Emergency stop active")}</span>
        </Bar>
      )}
      {machine && !safety?.connected && (
        <Bar tone="critical" icon={<WifiOff className="size-4" />}>
          <span className="font-semibold">{t("Link to the roaster lost.")}</span>{" "}
          {/* The profile's tested advice; German when de.ts has the sentence. */}
          {machine.link_lost
            ? t(machine.link_lost)
            : t("Check the Bluetooth connection and stay at the roaster.")}
        </Bar>
      )}
      {safety?.overheat && (
        <Bar tone="critical" icon={<Flame className="size-4" />}>
          {t("Overheat protection active.")}
        </Bar>
      )}
      {heaterOn && (
        <Bar
          tone="warning"
          icon={<Flame className="size-4" />}
          action={
            <Button variant="secondary" size="sm" onClick={() => void setActuator("burner", 0)}>
              {t("Burner to 0")}
            </Button>
          }
        >
          {t(
            "The burner is running at {{p}} % with no roast or preheat. Some machines heat at power-on.",
            {
              p: Math.round(burner ?? 0),
            },
          )}
        </Bar>
      )}
      {machine && !machine.link_loss_tested && (
        <Bar tone="warning" icon={<AlertTriangle className="size-4" />}>
          {t("Link-loss behaviour of this machine is untested — stay at the roaster.")}
        </Bar>
      )}
      <AlertDialog open={confirm} onOpenChange={setConfirm}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>{t("Reset emergency stop?")}</AlertDialogTitle>
            <AlertDialogDescription>
              {t("Only reset when the roaster is in a safe state and you are standing next to it.")}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>{t("Cancel")}</AlertDialogCancel>
            <AlertDialogAction
              onClick={async () => {
                try {
                  applySnapshot(await api.resetEmergencyStop());
                } catch (e) {
                  toast("critical", e instanceof ApiError ? e.message : String(e));
                }
              }}
            >
              {t("Reset")}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  );
}

/** Turns new daemon alarms into toasts (deduplicated by id) and beeps for warnings. */
export function AlarmWatcher() {
  const { snapshot } = useLive();
  const seen = useRef<Set<number> | null>(null);

  useEffect(() => {
    if (!snapshot) return;
    const first = seen.current === null;
    seen.current ??= new Set();
    for (const a of snapshot.alarms) {
      if (seen.current.has(a.id)) continue;
      seen.current.add(a.id);
      const age = Date.now() - Date.parse(a.at);
      if (first && age > 30_000) continue;
      // A heard crack has its own banner on the roast screen, and a gong.
      if (a.kind === "crack_heard" || a.kind === "crack_asked") {
        gong(false);
        continue;
      }
      toast(
        a.severity === "critical" ? "critical" : a.severity === "warning" ? "warning" : "info",
        alarmText(a.message, i18n.t),
      );
      if (a.severity !== "info") beep(a.severity === "critical");
    }
  }, [snapshot]);
  return null;
}

export function Toasts() {
  const toasts = useToasts();
  const tone = {
    info: "bg-muted-foreground",
    success: "bg-ok",
    warning: "bg-warning-text",
    critical: "bg-estop",
  } as const;
  return (
    // Bottom left: over the event marks at most, never over the controls
    // (burner, air, cooling) on the right or the safety banners at the top.
    <div className="pointer-events-none fixed bottom-gutter left-gutter z-50 flex w-[26rem] max-w-[calc(100vw-2rem)] flex-col gap-2">
      {toasts.slice(-3).map((x) => (
        <div
          key={x.id}
          role={x.kind === "critical" || x.kind === "warning" ? "alert" : "status"}
          className="pointer-events-auto flex animate-in items-start gap-3 rounded-xl border border-border-strong bg-popover py-1 pr-1 pl-4 text-[15px] shadow-pop duration-200 fade-in slide-in-from-bottom-2"
        >
          <span
            aria-hidden="true"
            className={cn("mt-4 size-2 shrink-0 rounded-pill", tone[x.kind])}
          />
          <span className="flex-1 py-2.5 leading-snug">{x.text}</span>
          <button
            onClick={() => dismissToast(x.id)}
            aria-label={i18n.t("Dismiss")}
            className="grid size-touch shrink-0 cursor-pointer place-items-center rounded-lg text-muted-foreground hover:text-foreground"
          >
            <X className="size-4" />
          </button>
        </div>
      ))}
    </div>
  );
}
