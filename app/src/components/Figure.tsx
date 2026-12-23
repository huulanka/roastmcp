/** A figure of the digital twin: what it is, its value, and a quiet note. */
export function Figure({ name, value, note }: { name: string; value: string; note: string }) {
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
