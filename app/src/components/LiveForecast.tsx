import { useTranslation } from "react-i18next";

import type { Forecast } from "@/api/types.ts";
import { Figure } from "@/components/Figure.tsx";
import { dropWindow, inMinutes } from "@/lib/forecast.ts";
import { formatClock, formatNumber } from "@/lib/units.ts";

/** Where the roast is heading, always as a range (ADR 0025). */
export function LiveForecast({ forecast }: { forecast: Forecast }) {
  const { t } = useTranslation();
  const ahead = (min: number) => {
    const p = inMinutes(forecast, min);
    return p ? (
      <Figure
        name={t("In {{n}} minutes", { n: min })}
        value={`${formatNumber(p.bt, 0)} °C`}
        note={`${formatNumber(p.low, 0)}–${formatNumber(p.high, 0)}`}
      />
    ) : null;
  };
  const drop = dropWindow(forecast);
  return (
    <dl
      aria-label={t("Forecast")}
      className="grid shrink-0 grid-cols-2 gap-x-6 gap-y-2 sm:grid-cols-[1fr_1fr_1.6fr]"
    >
      {ahead(2)}
      {ahead(4)}
      {drop && (
        <Figure
          name={t("Drop at {{bt}} °C", { bt: formatNumber(drop.bt, 0) })}
          value={
            drop.from === null
              ? t("not reached")
              : drop.to === null
                ? t("from {{time}} at the earliest", { time: formatClock(drop.from) })
                : `${formatClock(drop.from)}–${formatClock(drop.to)}`
          }
          note={forecast.with_recipe ? t("with this recipe") : t("if nothing changes")}
        />
      )}
    </dl>
  );
}
