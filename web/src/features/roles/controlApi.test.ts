import { afterEach, expect, it, vi } from "vitest";
import { apiGet, apiPut } from "../../lib/api";
import { changedControls, checkControlRole, controlMode, saveUserControls, userControls } from "./controlApi";
import { controlOptions, emptyControls } from "./controlPolicy";

vi.mock("../../lib/api", () => ({ apiGet: vi.fn(), apiPut: vi.fn() }));
afterEach(() => vi.resetAllMocks());

const get = vi.mocked(apiGet);
const url = "/api/admin/user/control-role/2";
const capabilities = { supported: controlOptions.map(([key]) => key) };
const unsupported = { isAxiosError: true, response: { status: 404 } };
const personal = { ...emptyControls("extended"), deny_recording: true };
const policy = { personal, role: null, effective: personal };
const signal = new AbortController().signal;

it("falls back only on 404 and keeps the legacy three-control wire format", async () => {
  const old = emptyControls("legacy");
  get.mockRejectedValueOnce(unsupported).mockRejectedValueOnce(unsupported).mockResolvedValueOnce(old);
  const current = await userControls(url, signal);
  expect(current).toEqual({ mode: "legacy", personal: old });
  get.mockRejectedValueOnce(unsupported).mockResolvedValueOnce(old);
  const draft = { ...old, deny_clipboard: true };
  await saveUserControls(url, current, draft);
  expect(apiPut).toHaveBeenCalledWith(url, draft);
});

it("never assumes legacy access if the capability or effective-policy response fails", async () => {
  const unavailable = { isAxiosError: true, response: { status: 503 } };
  get.mockRejectedValueOnce(unavailable);
  await expect(controlMode()).rejects.toBe(unavailable);
  get.mockResolvedValueOnce({ supported: ["deny_file"] });
  await expect(controlMode()).rejects.toThrow("controlInvalid");
  get.mockResolvedValueOnce(capabilities).mockRejectedValueOnce(unsupported);
  await expect(userControls(url, signal)).rejects.toBe(unsupported);
  get.mockResolvedValueOnce(capabilities).mockResolvedValueOnce({ ...policy, personal: emptyControls("legacy") });
  await expect(userControls(url, signal)).rejects.toThrow("controlInvalid");
  expect(apiPut).not.toHaveBeenCalled();
});

it("rechecks role status and membership, then compares the original personal snapshot on write", async () => {
  const role = { guid: "one", name: "Support", note: "", status: 1 as const, info: emptyControls("extended") };
  get.mockResolvedValueOnce({ ...role, status: 0 });
  await expect(checkControlRole(role, "extended")).rejects.toThrow(changedControls);
  const current = { mode: "extended" as const, personal, policy };
  const edit = { ...personal, deny_camera: true };
  get.mockResolvedValueOnce({ ...policy, role: { ...role, enabled: true } });
  await expect(saveUserControls(url, current, edit)).rejects.toThrow(changedControls);
  expect(apiPut).not.toHaveBeenCalled();
  get.mockResolvedValueOnce(policy);
  await saveUserControls(url, current, edit);
  expect(apiPut).toHaveBeenCalledWith(url, { ...emptyControls("legacy"), deny_camera: true, expected_info: personal });
});
