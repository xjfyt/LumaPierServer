import { MutationObserver, QueryClient } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, it, vi } from "vitest";
import { relayCheckForDraft, RelaySyncNotice } from "./ServerCommandsPage";

vi.mock("../lib/api", () => ({ apiGet: vi.fn(), apiPost: vi.fn(), apiPatch: vi.fn() }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key }),
}));

it("offers retry for a saved pool only when the command failed", () => {
  const show = (status: "sent" | "failed" | "skipped") => renderToStaticMarkup(
    <RelaySyncNotice result={{
      pool: status === "skipped" ? { servers: [], value: "", persisted: false }
        : { servers: ["a:21117"], value: "a:21117", persisted: true },
      response: "", sync_status: status, sync_error: status === "failed" ? "timeout" : null,
    }} onRetry={vi.fn()} />,
  );
  expect(show("failed")).toMatch(/role="alert".*relayPoolSyncFailed.*timeout.*relayPoolRetrySaved/);
  expect(show("sent")).toContain("relayPoolSyncSent");
  expect(show("sent")).not.toContain("relayPoolRetrySaved");
  expect(show("skipped")).toContain("relayPoolCleared");
  expect(show("skipped")).not.toContain("relayPoolRetrySaved");
});

it("hides mismatched results and drops late checks after editing and checking again", async () => {
  const old = [{ server: "a", ok: false, message: "late failure" }];
  const fresh = [{ server: "a", ok: true, message: "reachable" }];
  let finish!: (rows: typeof old) => void;
  const pending = new Promise<typeof old>((resolve) => { finish = resolve; });
  const observer = new MutationObserver<typeof old, Error, string>(new QueryClient(), {
    mutationFn: vi.fn().mockReturnValueOnce(pending).mockResolvedValueOnce(fresh),
  });
  const first = observer.mutate("a");
  observer.reset();
  await observer.mutate("a");
  finish(old);
  await first;
  expect(relayCheckForDraft(" a; ", observer.getCurrentResult())?.data).toEqual(fresh);
  expect(relayCheckForDraft("b", observer.getCurrentResult())).toBeUndefined();
  expect(relayCheckForDraft("b", { variables: "a", error: new Error("late") })).toBeUndefined();
});
