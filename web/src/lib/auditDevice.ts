export function auditDevice(id: string, device: unknown, canViewDevices: boolean, fallbackTarget?: "device") {
  const plain = { primary: id, note: "", canLink: false };
  if (!canViewDevices) return plain;
  if (device == null) return { ...plain, canLink: fallbackTarget === "device" };
  if (typeof device !== "object") return plain;
  const { target, name, note } = device as { target?: unknown; name?: unknown; note?: unknown };
  if (target !== "address_book" && target !== "device") return plain;
  const label = typeof name === "string" ? name.trim() : "";
  const detail = typeof note === "string" ? note.trim() : "";
  // A historical alias is useful for audit, but is not a current fleet entry.
  return { primary: label || detail || id, note: detail, canLink: target === "device" };
}
