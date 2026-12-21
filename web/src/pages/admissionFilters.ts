export const admissionLabels = {
  pending: "admissionPending",
  approved: "admissionApproved",
  revoked: "admissionRevoked",
} as const;

export type AdmissionStatus = keyof typeof admissionLabels;

export function admissionQuery(params: URLSearchParams, search: string, page: number): {
  device_id: string; page: number; page_size: number; status?: AdmissionStatus;
} {
  const value = params.get("status");
  const status = value === "pending" || value === "approved" || value === "revoked" ? value : undefined;
  return { device_id: search, page, page_size: 20, ...(status && { status }) };
}

// Older servers silently ignore unknown query fields. Never present an
// unfiltered page as a review queue, even if this page happens to match.
export function admissionStatusMatches(
  status: AdmissionStatus | undefined,
  data: { status?: string; list: { status: AdmissionStatus }[] },
) {
  return !status || (data.status === status && data.list.every((row) => row.status === status));
}
