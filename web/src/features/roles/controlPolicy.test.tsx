import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, expect, it, vi } from "vitest";
import { routingPolicyMessages } from "../../locales/routingPolicy";
import { ControlFields, ControlReview } from "./ControlFields";
import { ControlSummary } from "./ControlSummary";
import { roleMessages } from "./messages";
import { draftRole, rolePayload } from "./model";
import {
  controlOptions, effectiveControls, emptyControls, supportedControls, validControlRole, validPolicy,
} from "./controlPolicy";

type Locale = keyof typeof roleMessages;
let language: Locale = "zh-CN";
function words() {
  return { ...roleMessages[language], ...routingPolicyMessages[language] } as Record<string, string>;
}
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => words()[key] ?? key }),
}));
afterEach(() => { language = "zh-CN"; });

const supported = [
  "deny_keyboard", "deny_remote_printer", "deny_clipboard", "deny_file", "deny_audio", "deny_camera",
  "deny_terminal", "deny_tunnel", "deny_restart", "deny_recording", "deny_block_input", "deny_remote_modify",
  "deny_privacy_mode",
];
const info = { ...emptyControls("extended"), deny_terminal: true, deny_camera: true };
const role = { guid: "one", name: "Office", note: "", status: 1 as const, info };
const personal = { ...emptyControls("extended"), deny_camera: true, deny_file: true };

it("only edits a complete, known boolean policy for the advertised controls", () => {
  expect(controlOptions.map(([key]) => key)).toEqual(supported);
  expect(supportedControls({ supported })).toBe(true);
  expect(supportedControls({ supported: [...supported.slice(1), "deny_audio"] })).toBe(false);
  expect(validControlRole(role, "legacy")).toBe(false);
  expect(validControlRole({ ...role, status: undefined }, "extended")).toBe(false);
  for (const partial of [null, undefined, emptyControls("legacy"), { ...info, deny_audio: 1 }, { ...info, deny_usb: true }]) {
    expect(validControlRole({ ...role, info: partial }, "extended")).toBe(false);
  }
  const assignment = { ...role, enabled: true };
  const effective = effectiveControls(personal, assignment);
  expect(validPolicy({ personal, role: assignment, effective }, "extended")).toBe(true);
  expect(validPolicy({ personal, role: assignment, effective: personal }, "extended")).toBe(false);
  expect(validPolicy({ personal, role: null, effective: personal }, "extended")).toBe(true);
  expect(validPolicy({ personal, effective: personal }, "extended")).toBe(false);
});

it("submits only edited extensions, keeping all original values for conflict detection", () => {
  const draft = draftRole(role, "extended");
  draft.info = { ...draft.info, deny_terminal: false, deny_audio: true };
  expect(rolePayload("control", draft, "extended", role)).toEqual({
    name: role.name, note: "",
    info: { ...emptyControls("legacy"), deny_terminal: false, deny_audio: true },
    expected_info: info,
  });
  expect(rolePayload("control", draft, "extended", { ...role, info: undefined })).toBeNull();
  expect(rolePayload("control", draft, "legacy", role)).toBeNull();
});

it.each(["zh-CN", "en", "ru"] as const)("shows supported choices, overlap, inactive roles and removed restrictions in %s", (locale) => {
  language = locale;
  const t = words();
  const assignment = { ...role, enabled: true };
  const fields = renderToStaticMarkup(<ControlFields mode="extended" personal value={personal} inherited={info}
    onChange={() => {}} disabled={false} />);
  for (const [, label, section] of controlOptions) {
    expect(fields).toContain(t[label]);
    expect(fields).toContain(t[section]);
  }
  expect(fields).toContain(t.controlInherited);
  expect(fields).toContain("0.2.68");
  const preview = renderToStaticMarkup(<ControlSummary policy={{
    personal, role: assignment, effective: effectiveControls(personal, assignment),
  }} draft={emptyControls("extended")} />);
  expect(preview).toContain(t.controlDenyCamera + " · " + t.controlDenyTerminal);
  const review = renderToStaticMarkup(<ControlReview before={info} value={emptyControls("extended")} enabled={false} />);
  expect(review).toContain(t.controlRemoved);
  expect(review).toContain(t.controlInactive);
  expect(review).toContain(t.controlDenyTerminal);
  const legacy = renderToStaticMarkup(<ControlFields mode="legacy" value={emptyControls("legacy")}
    onChange={() => {}} disabled={false} />);
  expect(legacy).not.toContain(t.controlDenyAudio);
  expect(legacy).toContain(t.controlLegacy);
});
