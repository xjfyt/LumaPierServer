import { useTranslation } from "react-i18next";

export type Capacity = {
  database_bytes: number | null;
  threshold_mib: number;
  volumes: {
    kind: string;
    available_bytes: number | null;
    total_bytes: number | null;
    status: "ok" | "low" | "unknown";
  }[];
};

export function capacityStatus(capacity: Capacity) {
  if (capacity.volumes.some((v) => v.status === "low")) return "low";
  if (capacity.database_bytes === null || !capacity.volumes.length ||
      capacity.volumes.some((v) => v.status === "unknown")) return "unknown";
  return "ok";
}

export function StorageCapacity({ capacity }: { capacity: Capacity }) {
  const { t, i18n } = useTranslation();
  const range = capacity.volumes.flatMap((v) => v.available_bytes === null ? [] : [v.available_bytes]);
  const state = capacityStatus(capacity);
  const format = new Intl.NumberFormat(i18n.language, { maximumFractionDigits: 2 });
  function size(value: number | null) {
    if (value === null) return t("capacityUnknown");
    const units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    let index = 0;
    while (value >= 1024 && index < units.length - 1) {
      value /= 1024;
      index++;
    }
    return format.format(value) + " " + units[index];
  }
  return (
    <section className="min-w-0 space-y-4 rounded-lg border border-kumo-line bg-kumo-elevated p-5">
      <h2 className="text-base font-semibold">{t("capacity")}</h2>
      <dl className="grid gap-3 sm:grid-cols-3">
        {[
          ["capacityDb", size(capacity.database_bytes)],
          ["capacityFree", size(range.length ? Math.min(...range) : null)],
          ["capacityThreshold", size(capacity.threshold_mib * 1024 * 1024)],
        ].map(([label, value]) => (
          <div key={label} className="min-w-0 rounded-md bg-kumo-base px-4 py-3">
            <dt className="text-sm text-kumo-subtle">{t(label)}</dt>
            <dd className="mt-1 text-lg font-semibold tabular-nums">{value}</dd>
          </div>
        ))}
      </dl>
      {state !== "ok" && <p role="status" className="text-sm text-kumo-warning">{t(`capacity_${state}`)}</p>}
      <details open={state !== "ok"}>
        <summary className="cursor-pointer text-sm font-medium text-kumo-link">{t("capacityDetails")}</summary>
        <ul className="mt-2 divide-y divide-kumo-line">
          {capacity.volumes.map((v) => (
            <li key={v.kind} className="flex flex-wrap items-center justify-between gap-2 py-2 text-sm">
              <span>{t(`capacity_${v.kind}`)}</span>
              <span className={v.status === "ok" ? "tabular-nums" : "text-kumo-warning tabular-nums"}>
                {v.status === "low" && t("capacityLowLabel") + " · "}
                {v.status === "unknown" ? t("capacityUnknown") :
                  t("capacityUsage", { free: size(v.available_bytes), total: size(v.total_bytes) })}
              </span>
            </li>
          ))}
        </ul>
      </details>
      <p className="text-sm leading-6 text-kumo-subtle">{t("capacityHint")}</p>
    </section>
  );
}
