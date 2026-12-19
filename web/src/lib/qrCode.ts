import type { QRCodeToDataURLOptions } from "qrcode";

// Only load the local encoder when a page has a value to show.
export async function createQrDataUrl(value: string, options: QRCodeToDataURLOptions) {
  const { toDataURL } = await import("qrcode");
  return toDataURL(value, options);
}
