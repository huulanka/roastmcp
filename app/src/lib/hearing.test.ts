import { describe, expect, it } from "vitest";

import type { AudioStatus, RoastEvent } from "@/api/types.ts";
import {
  firstCrackPops,
  freqPos,
  heardBanner,
  heardVsMarked,
  micLook,
  popsWithin,
} from "@/lib/hearing.ts";

const audio = (patch: Partial<AudioStatus> = {}): AudioStatus => ({
  mode: "mark",
  state: "listening",
  device: "MacBook Pro Microphone",
  rate: 48000,
  error: null,
  crack_20s: 0,
  high_10s: 0,
  crack_db: null,
  high_db: null,
  simulated: false,
  heard: [],
  ...patch,
});
const ev = (kind: RoastEvent["kind"], t: number, origin: RoastEvent["origin"]): RoastEvent => ({
  kind,
  t,
  origin,
  bt: 195,
});

describe("heardBanner", () => {
  const heard = [{ kind: "first_crack_start" as const, t: 460, bt: 195.1, pops: 7 }];

  it("announces a heard and marked first crack, Enter only at first", () => {
    const b = heardBanner(
      { t: 480, events: [ev("first_crack_start", 460, "detector")], audio: audio({ heard }) },
      new Set(),
    );
    expect(b).toMatchObject({ kind: "first_crack_start", state: "marked", enter: true, pops: 7 });
    const later = heardBanner(
      { t: 520, events: [ev("first_crack_start", 460, "detector")], audio: audio({ heard }) },
      new Set(),
    );
    expect(later?.enter).toBe(false);
  });

  it("goes after 90 s, once dismissed, or when a person marked it", () => {
    const events = [ev("first_crack_start", 460, "detector")];
    expect(heardBanner({ t: 560, events, audio: audio({ heard }) }, new Set())).toBeNull();
    const b = heardBanner({ t: 470, events, audio: audio({ heard }) }, new Set());
    expect(heardBanner({ t: 470, events, audio: audio({ heard }) }, new Set([b!.key]))).toBeNull();
    expect(
      heardBanner(
        { t: 470, events: [ev("first_crack_start", 465, "human")], audio: audio({ heard }) },
        new Set(),
      ),
    ).toBeNull();
  });

  it("shows a crack heard in show mode as not marked", () => {
    const b = heardBanner({ t: 470, events: [], audio: audio({ heard, mode: "show" }) }, new Set());
    expect(b?.state).toBe("shown");
  });

  it("asks until it is answered, says when it is early, and shows a yes briefly", () => {
    const asking = audio({ heard, mode: "ask" });
    const first_crack = { bt: 203, low: 195, high: 205, roasts: 3, basis: "lot" as const };
    const b = heardBanner({ t: 470, events: [], audio: asking, first_crack }, new Set());
    expect(b).toMatchObject({ state: "ask", enter: true, early: 203 });
    // Late, it still asks, but Enter has its usual meaning again.
    const late = heardBanner({ t: 700, events: [], audio: asking }, new Set());
    expect(late).toMatchObject({ state: "ask", enter: false, early: null });
    const yes = [ev("first_crack_start", 460, "human")];
    expect(heardBanner({ t: 480, events: yes, audio: asking }, new Set())).toMatchObject({
      state: "confirmed",
      enter: false,
    });
    expect(heardBanner({ t: 560, events: yes, audio: asking }, new Set())).toBeNull();
    // Marked by hand elsewhere, or declined: nothing to ask.
    const own = [ev("first_crack_start", 466, "human")];
    expect(heardBanner({ t: 480, events: own, audio: asking }, new Set())).toBeNull();
    const no = audio({ mode: "ask", heard: [{ ...heard[0], declined: true }] });
    expect(heardBanner({ t: 480, events: [], audio: no }, new Set())).toBeNull();
  });
});

describe("hearing helpers", () => {
  it("counts the pops of a band in a window", () => {
    const pops = [
      { t: 1, band: "crack" as const, db: 5 },
      { t: 15, band: "crack" as const, db: 5 },
      { t: 16, band: "high" as const, db: 5 },
      { t: 20, band: "crack" as const, db: 5 },
    ];
    expect(popsWithin(pops, "crack", 20, 20)).toBe(3);
    expect(popsWithin(pops, "crack", 20, 10)).toBe(2);
    expect(popsWithin(pops, "high", 20, 10)).toBe(1);
  });

  it("tells the pill what to show", () => {
    expect(micLook(undefined, [])).toBe("off");
    expect(micLook(audio({ state: "silent" }), [])).toBe("problem");
    expect(micLook(audio({ state: "idle" }), [])).toBe("idle");
    expect(micLook(audio(), [ev("first_crack_start", 1, "detector")])).toBe("heard");
    expect(micLook(audio(), [ev("first_crack_start", 1, "human")])).toBe("listening");
    const heard = [{ kind: "first_crack_start" as const, t: 1, bt: 190, pops: 5 }];
    expect(micLook(audio({ mode: "ask", heard }), [])).toBe("asking");
    expect(micLook(audio({ mode: "show", heard }), [])).toBe("listening");
  });

  it("fills the bars only with pops that count toward first crack", () => {
    // TZUT-001: at CHARGE the pops of loading the beans filled the bars.
    const charge = audio({ crack_20s: 12, fc_listening: false, fc_pops_20s: 0 });
    expect(firstCrackPops(charge, [])).toBeNull();
    const near = audio({ crack_20s: 6, fc_listening: true, fc_pops_20s: 3 });
    expect(firstCrackPops(near, [])).toBe(3);
    expect(firstCrackPops(near, [ev("first_crack_start", 500, "human")])).toBeNull();
    // An older daemon without the fields: all pops, as before.
    expect(firstCrackPops(audio({ crack_20s: 4 }), [])).toBe(4);
  });

  it("places frequencies on the log axis", () => {
    expect(freqPos(100)).toBe(0);
    expect(freqPos(16000)).toBeCloseTo(1);
    expect(freqPos(1265)).toBeCloseTo(0.5, 2);
  });
});

describe("heardVsMarked", () => {
  it("compares the heard first crack with the mark", () => {
    const sound = {
      pops: [],
      levels: [],
      heard: [{ kind: "first_crack_start" as const, t: 470, bt: 195, pops: 7 }],
    };
    const events = [ev("charge", 10, "human"), ev("first_crack_start", 472, "human")];
    expect(heardVsMarked({ events, sound })).toEqual({
      heardS: 460,
      markedS: 462,
      same: false,
      pops: 7,
    });
    expect(heardVsMarked({ events, sound: null })).toBeNull();
  });
});
