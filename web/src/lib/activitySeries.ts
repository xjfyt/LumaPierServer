export const activityMetrics = [
  ["sessions", "activitySessions"],
  ["controllers", "activityControllers"],
  ["devices", "activityDevices"],
  ["logins", "activityLogins"],
] as const;
export type Metric = typeof activityMetrics[number][0];
export type DailyActivity = { day: string } & Record<Metric, number>;

// The API supplies audit calendar dates, independent of the browser's time zone.
// A missing date is a gap in the report, not a zero-count day.
export function validActivityDays(days?: DailyActivity[]): days is [DailyActivity, ...DailyActivity[]] {
  if (!Array.isArray(days) || !days.length) return false;
  let previous: number | undefined;
  for (const row of days) {
    if (typeof row?.day !== "string" || !/^\d{4}-\d\d-\d\d$/.test(row.day)) return false;
    const date = Date.parse(row.day + "T00:00:00Z");
    if (!Number.isFinite(date) || new Date(date).toISOString().slice(0, 10) !== row.day ||
        (previous !== undefined && date - previous !== 86_400_000)) return false;
    if (activityMetrics.some(([key]) => !Number.isSafeInteger(row[key]) || row[key] < 0)) return false;
    previous = date;
  }
  return true;
}

export function activitySummary(days: DailyActivity[], metric: Metric) {
  let sum = 0;
  let peak: DailyActivity | undefined;
  for (const row of days) {
    sum += row[metric];
    if (row[metric] > 0 && row[metric] >= (peak?.[metric] ?? 0)) peak = row;
  }
  // Adding daily unique counts would double count returning devices or users.
  return {
    total: metric === "sessions" && Number.isSafeInteger(sum) ? sum : undefined,
    average: days.length ? sum / days.length : 0,
    peak,
  };
}

export function activityScale(max: number) {
  const base = 10 ** Math.max(0, Math.floor(Math.log10(Math.max(1, max / 4))));
  const step = [1, 2, 3, 4, 5, 6, 8, 10].find((step) => step * base * 4 >= max) ?? 10;
  return step * base * 4;
}

// Keep the curve inside each pair of daily observations. Horizontal tangents at
// local extremes ensure that a dip to zero never dips below the baseline.
export function activityLine(values: number[], scale: number) {
  const width = 100 / Math.max(1, values.length);
  const y = (i: number) => 100 - values[i] / scale * 100;
  const slope = (i: number) => {
    if (!i) return y(1) - y(0);
    if (i === values.length - 1) return y(i) - y(i - 1);
    const a = y(i) - y(i - 1);
    const b = y(i + 1) - y(i);
    return a * b > 0 ? 2 * a * b / (a + b) : 0;
  };
  return values.map((_, i) => {
    const x = (i + 0.5) * width;
    if (!i) return `M${x},${y(i)}`;
    return `C${x - width * 2/3},${y(i-1) + slope(i-1)/3} ${x - width/3},${y(i) - slope(i)/3} ${x},${y(i)}`;
  }).join(" ");
}

export function activityCsv(days: DailyActivity[], headers: string[]) {
  if (!validActivityDays(days)) return null;
  const rows = days.map((day) => [day.day, ...activityMetrics.map(([key]) => day[key])].join(","));
  const header = headers.map((name) => '"' + name.replaceAll('"', '""') + '"').join(",");
  return "\uFEFF" + [header, ...rows, ""].join("\r\n");
}
