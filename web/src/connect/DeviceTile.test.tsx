import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { DeviceTile } from "./DeviceTile";
import { messages } from "./messages";

const device = { id: "123456789", name: "Studio", platform: "Windows", online: true };

describe("web client device tile", () => {
  it.each(Object.entries(messages))("labels watch mode and directory presence in %s", (_lang, text) => {
    const markup = renderToStaticMarkup(
      <DeviceTile device={device} text={text} watching recent={false} connect={() => {}} />,
    );
    expect(markup).toContain('aria-describedby="mode-hint"');
    expect(markup).toContain(text.watch);
    expect(markup).toContain(text.online);
    expect(markup).toContain("Studio · 123 456 789 · Windows");
  });

  it("never treats a recent device as live and shows its ID when the name is blank", () => {
    const markup = renderToStaticMarkup(
      <DeviceTile device={{ ...device, name: " " }} text={messages.en} recent watching={false} connect={() => {}} />,
    );
    expect(markup).not.toContain("data-online");
    expect(markup).not.toContain('class="presence"');
    expect(markup).not.toContain("mode-hint");
    expect(markup).toContain("<strong>123 456 789</strong>");
  });
});
