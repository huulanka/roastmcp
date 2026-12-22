import { useEffect, useState } from "react";

import { api, ApiError } from "@/api/client.ts";
import type { Preview, ProfileDetail, ProfileTarget } from "@/api/types.ts";
import { lotOf } from "@/lib/preview.ts";

/** A preview, the one of the version before, or why there is none. */
export interface PreviewState {
  now: Preview | null;
  before: Preview | null;
  problem: string | null;
}

/** Wait for a pause in the typing before asking again, ms. */
const PAUSE_MS = 350;

/**
 * What the recipe is expected to do (ADR 0025). Asks again when the plan
 * changes and keeps the last answer on screen until the new one is there.
 */
export function useRecipePreview(
  detail: ProfileDetail | null,
  target: ProfileTarget | null,
  before: ProfileTarget | null,
): PreviewState {
  const [state, setState] = useState<PreviewState>({ now: null, before: null, problem: null });
  /** undefined until the roasts were read. */
  const [lot, setLot] = useState<string | null | undefined>(undefined);
  const body = target ? JSON.stringify(target) : null;
  const bodyBefore = before ? JSON.stringify(before) : null;
  const batch = detail?.batch_size_g ?? undefined;
  const machine = detail?.machine_id ?? undefined;

  useEffect(() => {
    if (!detail) return;
    let alive = true;
    api
      .roasts()
      .then((r) => alive && setLot(lotOf(detail, r)))
      .catch(() => alive && setLot(null));
    return () => {
      alive = false;
    };
  }, [detail]);

  useEffect(() => {
    if (!body || lot === undefined) return;
    let alive = true;
    const ask = (b: string) =>
      api.previewRecipe({
        target: JSON.parse(b) as ProfileTarget,
        batch_g: batch,
        machine,
        lot_id: lot ?? undefined,
      });
    const timer = setTimeout(() => {
      Promise.all([ask(body), bodyBefore ? ask(bodyBefore) : null])
        .then(([now, old]) => alive && setState({ now, before: old, problem: null }))
        .catch(
          (e) =>
            alive &&
            setState({
              now: null,
              before: null,
              problem: e instanceof ApiError ? e.message : String(e),
            }),
        );
    }, PAUSE_MS);
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [body, bodyBefore, batch, machine, lot]);

  return state;
}
