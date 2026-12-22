# How well the digital twin predicts a roast

Background for [ADR 0025](../adr/0025-one-thermal-model-for-simulator-and-twin.md).
Measured 2026-12-22 with `roastmcp twin eval`, which anyone can run on their
own archive. It only reads.

## The data

31 real roasts on one Cubean+, June to December 2026: 23 imported from Artisan
and 8 recorded with RoastMCP. 28 are of 200 g, three of 222 to 227 g. The
roasts are personal logs and are not in the repository.

## The method

Each roast is left out once. The model is fitted to the other 30, corrected
with the other roasts of the same coffee, and then predicts the one left out.
The burner and the air of that roast are taken as known, as when a recipe is
followed.

## The results

**Before the roast**, from the charge temperature and the recipe alone:

| | Half of the roasts | 80 % of the roasts |
|---|---|---|
| Curve from minute 2 on (RMS) | within 1.6 °C | within 2.8 °C |
| Temperature at DROP | within 1.2 °C | within 2.9 °C |

**During the roast**, a new forecast every 15 s from dry end on:

| Ahead | Twin, RMS | Default parameters, RMS | Straight line, RMS |
|---|---|---|---|
| 1 min | 1.0 °C | 2.0 °C | 1.5 °C |
| 2 min | 1.7 °C | 3.7 °C | 4.2 °C |
| 3 min | 2.0 °C | 5.3 °C | 7.9 °C |
| 4 min | 2.1 °C | 7.0 °C | 13.3 °C |

The straight line continues the rise of the last 45 s. The column with the
default parameters was measured with an earlier setting of the filter.

The **time of DROP** (when the forecast reaches the temperature the roast was
dropped at) is within 20 s in 39 % of the forecasts and within about half a
minute in half of them. 39 % of them never reach the temperature: the
curve is nearly flat by then, so a forecast that is a little too low stays below
it.

## What to keep in mind

- The uncertainty settings of the filter were chosen on these same roasts, so
  the figures during the roast are a little too good. The figures before the
  roast do not depend on them.
- One machine, one person, batches of about 200 g. Other weights are
  extrapolation.
- The burner and the air were known. If the person changes the recipe, the
  forecast changes with it.
- First crack is not predicted as an event; it is read off as a temperature.
