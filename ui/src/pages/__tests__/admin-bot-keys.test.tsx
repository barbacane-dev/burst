import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { BotsTab } from "../admin";
import * as bots from "../../lib/api/bots";

vi.mock("../../lib/api/bots", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/api/bots")>();
  return {
    ...actual,
    listBots: vi.fn(),
    createBot: vi.fn(),
    deleteBot: vi.fn(),
    listBotKeys: vi.fn(),
    createBotKey: vi.fn(),
    revokeBotKey: vi.fn(),
  };
});

const auth = vi.hoisted(() => ({ role: "admin" }));
vi.mock("../../lib/auth/use-auth", () => ({
  useAuth: () => ({ user: { id: "usr_root", role: auth.role } }),
}));

const bot = {
  id: "usr_tofu",
  username: "tofu",
  displayName: "OpenTofu",
  role: "admin",
  isBot: true,
  createdAt: "2026-12-01T00:00:00Z",
};

const key = {
  id: "key_1",
  botId: "usr_tofu",
  name: "production",
  prefix: "burst_1a2b3c4d",
  createdAt: "2026-12-01T00:00:00Z",
  lastUsedAt: null,
};

function renderTab() {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <BotsTab />
    </QueryClientProvider>,
  );
}

describe("a bot's API keys", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    auth.role = "admin";
    vi.mocked(bots.listBots).mockResolvedValue({ items: [bot] } as never);
    vi.mocked(bots.listBotKeys).mockResolvedValue({ items: [key] });
  });

  it("are listed by name and prefix, never by the key", async () => {
    renderTab();

    expect(await screen.findByText("production")).toBeTruthy();
    expect(screen.getByText("burst_1a2b3c4d…")).toBeTruthy();
    expect(screen.getByText("never used")).toBeTruthy();
  });

  it("show a newly issued key once, until dismissed", async () => {
    vi.mocked(bots.createBotKey).mockResolvedValue({
      ...key,
      id: "key_2",
      name: "staging",
      secret: "burst_" + "f".repeat(64),
    });
    renderTab();
    await screen.findByText("production");

    fireEvent.change(screen.getByLabelText("Key name"), { target: { value: "staging" } });
    fireEvent.click(screen.getByRole("button", { name: "Issue key" }));

    await waitFor(() =>
      expect(bots.createBotKey).toHaveBeenCalledWith("usr_tofu", { name: "staging" }),
    );
    expect(await screen.findByText("burst_" + "f".repeat(64))).toBeTruthy();
    expect(screen.getByText(/it is not shown again/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(screen.queryByText("burst_" + "f".repeat(64))).toBeNull();
  });

  it("are revoked after confirmation", async () => {
    vi.spyOn(window, "confirm").mockReturnValue(true);
    vi.mocked(bots.revokeBotKey).mockResolvedValue(undefined);
    renderTab();

    fireEvent.click(await screen.findByRole("button", { name: "Revoke production" }));
    await waitFor(() => expect(bots.revokeBotKey).toHaveBeenCalledWith("usr_tofu", "key_1"));
  });

  it("are not offered to an integrator, since a key carries its bot's role", async () => {
    auth.role = "integrator";
    renderTab();

    expect(await screen.findByText("OpenTofu")).toBeTruthy();
    expect(screen.queryByText("API keys")).toBeNull();
    expect(bots.listBotKeys).not.toHaveBeenCalled();
  });
});

describe("creating a bot", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    auth.role = "admin";
    vi.mocked(bots.listBots).mockResolvedValue({ items: [] } as never);
    vi.mocked(bots.createBot).mockResolvedValue(bot as never);
  });

  it("lowercases the username, which the API takes in lowercase only", async () => {
    renderTab();
    fireEvent.click(await screen.findByRole("button", { name: "Create Bot" }));

    const username = screen.getByLabelText("Username") as HTMLInputElement;
    fireEvent.change(username, { target: { value: "CI-Bot" } });
    expect(username.value).toBe("ci-bot");

    fireEvent.change(screen.getByLabelText("Display Name"), { target: { value: "CI Bot" } });
    fireEvent.click(screen.getByRole("button", { name: "Create" }));

    await waitFor(() =>
      expect(bots.createBot).toHaveBeenCalledWith({ username: "ci-bot", displayName: "CI Bot" }),
    );
  });
});
