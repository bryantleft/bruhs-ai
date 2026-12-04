// Keep browser limits in sync with bruhs/apps/api/convex/bugReports.ts.
export const reportLimits = {
  title: 120,
  happened: 4000,
  steps: 4000,
  email: 254,
  version: 64,
  platform: 40,
} as const;

export function reportMetadata(value: string, field: "version" | "platform"): string {
  const text = value.trim();
  return text.length <= reportLimits[field] && /^[a-z0-9 ._+()-]+$/i.test(text) ? text : "";
}
