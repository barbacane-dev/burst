import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor, cleanup } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ChannelSettingsDialog } from "../channel-settings";
import * as api from "../../../lib/api/channels";
import type { Channel } from "../../../lib/api/types";

vi.mock("../../../lib/api/channels", () => ({
  setChannelNotify: vi.fn(),
  updateChannel: vi.fn(),
}));

const general: Channel = {
  id: "ch_general",
  kind: "public",
  name: "general",
  topic: "anything goes",
  createdBy: "usr_alice",
  isArchived: false,
  isReadonly: false,
  unreadCount: 0,
  createdAt: "2026-12-30T08:00:00Z",
  updatedAt: "2026-12-30T08:00:00Z",
  notify: "mentions",
};

function show(channel: Channel, canEdit = true) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <ChannelSettingsDialog channel={channel} canEdit={canEdit} onClose={vi.fn()} />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.mocked(api.setChannelNotify).mockReset().mockResolvedValue(undefined);
  vi.mocked(api.updateChannel).mockReset().mockResolvedValue(general);
});

describe("channel settings", () => {
  it("shows the reader's preference and changes it", async () => {
    show(general);
    expect(screen.getByRole("radio", { name: /Mentions only/ })).toBeChecked();
    fireEvent.click(screen.getByRole("radio", { name: /Nothing/ }));
    await waitFor(() => expect(api.setChannelNotify).toHaveBeenCalledWith("ch_general", "nothing"));
    expect(screen.getByRole("radio", { name: /Nothing/ })).toBeChecked();
  });

  it("saves only what changed, and an empty topic clears it", async () => {
    show(general);
    fireEvent.change(screen.getByLabelText("Topic"), { target: { value: "" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(api.updateChannel).toHaveBeenCalledWith("ch_general", { name: undefined, topic: "" }));
    expect(await screen.findByText("Saved")).toBeInTheDocument();
  });

  it("offers the name and topic only to those who may edit, and never for a direct message", () => {
    show(general, false);
    expect(screen.queryByLabelText("Name")).toBeNull();
    cleanup();
    show({ ...general, kind: "dm", name: undefined });
    expect(screen.queryByLabelText("Name")).toBeNull();
    expect(screen.getByRole("radio", { name: /All new messages/ })).toBeInTheDocument();
  });
});
