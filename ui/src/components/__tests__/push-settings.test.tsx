import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { PushSettings } from "../push-settings";
import * as api from "../../lib/api/push";
import * as push from "../../lib/push";
import { ApiError } from "../../lib/api/client";

vi.mock("../../lib/api/push", () => ({
  getPushKey: vi.fn(),
  listPushDevices: vi.fn(),
  removePushDevice: vi.fn(),
  addPushDevice: vi.fn(),
}));
vi.mock("../../lib/push", () => ({
  pushAvailability: vi.fn(),
  storedSubscriptionId: vi.fn(),
  enablePush: vi.fn(),
  disablePush: vi.fn(),
}));

const KEY = "B".repeat(87);
const REGISTRATION = { scope: "/" } as unknown as ServiceWorkerRegistration;
const PHONE = { id: "psub_phone", device: "Safari on iPhone", createdAt: "2026-12-30T08:00:00Z" };
const LAPTOP = { id: "psub_laptop", device: "Firefox on macOS", createdAt: "2026-12-29T08:00:00Z" };

function show() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <PushSettings />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.mocked(api.getPushKey).mockReset().mockResolvedValue(KEY);
  vi.mocked(api.listPushDevices).mockReset().mockResolvedValue([]);
  vi.mocked(api.removePushDevice).mockReset().mockResolvedValue(undefined);
  vi.mocked(push.pushAvailability).mockReset().mockReturnValue("available");
  vi.mocked(push.storedSubscriptionId).mockReset().mockReturnValue(null);
  vi.mocked(push.enablePush).mockReset();
  vi.mocked(push.disablePush).mockReset().mockResolvedValue(undefined);
  Object.defineProperty(navigator, "serviceWorker", {
    configurable: true,
    value: { getRegistration: vi.fn(async () => REGISTRATION) },
  });
});

afterEach(() => {
  Reflect.deleteProperty(navigator, "serviceWorker");
});

describe("push notification settings", () => {
  it("shows nothing when the instance has push off", async () => {
    vi.mocked(api.getPushKey).mockRejectedValue(
      new ApiError({ type: "urn:burst:error:not-found", title: "Not Found", status: 404 }),
    );
    const { container } = show();
    await waitFor(() => expect(api.getPushKey).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
  });

  it("turns push on for this device with the instance's key, and lists it", async () => {
    vi.mocked(push.enablePush).mockResolvedValue("psub_phone");
    show();
    const turnOn = await screen.findByRole("button", { name: "Turn on" });
    await waitFor(() => expect(turnOn).toBeEnabled());

    vi.mocked(api.listPushDevices).mockResolvedValue([PHONE]);
    fireEvent.click(turnOn);
    await waitFor(() => expect(push.enablePush).toHaveBeenCalledWith(REGISTRATION, KEY));
    expect(await screen.findByText("This device")).toBeInTheDocument();
    expect(screen.getByText("Safari on iPhone")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Turn off" })).toBeInTheDocument();
  });

  it("says why when the browser refuses", async () => {
    vi.mocked(push.enablePush).mockRejectedValue(new DOMException("denied", "NotAllowedError"));
    show();
    const turnOn = await screen.findByRole("button", { name: "Turn on" });
    await waitFor(() => expect(turnOn).toBeEnabled());
    fireEvent.click(turnOn);
    expect(await screen.findByRole("alert")).toHaveTextContent("Notifications were not allowed.");
  });

  it("turns this device off, and removes another without touching this one", async () => {
    vi.mocked(push.storedSubscriptionId).mockReturnValue("psub_phone");
    vi.mocked(api.listPushDevices).mockResolvedValue([PHONE, LAPTOP]);
    show();

    fireEvent.click(await screen.findByRole("button", { name: "Remove Firefox on macOS" }));
    await waitFor(() => expect(api.removePushDevice).toHaveBeenCalledWith("psub_laptop"));
    expect(push.disablePush).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Turn off" }));
    await waitFor(() => expect(push.disablePush).toHaveBeenCalledWith(REGISTRATION));
  });

  it.each([
    ["install-first", "add Burst to your Home Screen"],
    ["blocked", "Notifications are blocked for this site"],
    ["unsupported", "This browser cannot receive push notifications"],
  ] as const)("explains %s instead of offering a switch", async (availability, text) => {
    vi.mocked(push.pushAvailability).mockReturnValue(availability);
    show();
    expect(await screen.findByRole("note")).toHaveTextContent(text);
    expect(screen.queryByRole("button", { name: "Turn on" })).toBeNull();
  });
});
