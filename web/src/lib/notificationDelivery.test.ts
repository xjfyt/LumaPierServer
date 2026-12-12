import { expect, it } from "vitest";
import { maskedNotificationHost, summarizeDelivery, validRuleFilter } from "./notificationDelivery";

const delivery = {
  id: 11, subscription_id: 7, status_code: 503, status: "pending", attempt: 1,
  event_type: "device.online", event_id: "evt_00000000-0000-0000-0000-000000000001",
  error: "http", next_retry_at: 1234, delivered_at: 0,
};

it("shows a masked host and excludes old raw errors, destinations and response payloads", () => {
  expect(maskedNotificationHost("https://demo:example@notice.example.test:9876/private?tag=private")).toBe("no….test");
  expect(maskedNotificationHost("not a URL")).toBe("");
  const legacy = { ...delivery, event_id: "private", error: "private", event_type: "private", channel: "private",
    request_body: "private", response_body: "private", url: "private" };
  const view = summarizeDelivery(legacy);
  expect(JSON.stringify(view)).not.toContain("private");
  expect(view.error).toBe("deliveryUnknownError");
});

it("distinguishes retries from initial sends, terminal failures and one-shot tests", () => {
  expect(summarizeDelivery(delivery)).toMatchObject({ status: "deliveryRetry", retryAt: 1234, completed: null });
  expect(summarizeDelivery({ ...delivery, attempt: 0 })).toMatchObject({ status: "deliveryPending", retryAt: null });
  expect(summarizeDelivery({ ...delivery, next_retry_at: null })).toMatchObject({ status: "deliveryPending", retryAt: null });
  expect(summarizeDelivery({ ...delivery, status: "failed" })).toMatchObject({ next: "deliveryStopped", retryAt: null });
  expect(summarizeDelivery({ ...delivery, status: "failed", event_type: "webhook.test" }))
    .toMatchObject({ next: "deliveryTestStopped", retryAt: null });
  expect(summarizeDelivery({ ...delivery, status: "success", delivered_at: 100, error: "" }))
    .toMatchObject({ completed: 100, retryAt: null });
});

it("treats blank as all rules and rejects zero and non-numeric filters", () => {
  expect(["", "1", "715"].every(validRuleFilter)).toBe(true);
  expect(["0", "1.5", "-2", "test", "2147483648"].some(validRuleFilter)).toBe(false);
});
