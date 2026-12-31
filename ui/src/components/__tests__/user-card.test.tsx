import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor, within, act } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { UserCardTrigger } from "../user-card";
import { createDm } from "../../lib/api/channels";
import type { PaginatedResponse, User } from "../../lib/api/types";

let me: User;

vi.mock("../../lib/auth/use-auth", () => ({ useAuth: () => ({ user: me }) }));
vi.mock("../../lib/api/channels", () => ({ createDm: vi.fn() }));
vi.mock("../../lib/api/users", () => ({ listUsers: vi.fn() }));

function person(id: string, extra: Partial<User> = {}): User {
  return {
    id,
    username: id.replace("usr_", ""),
    displayName: id.replace("usr_", "").toUpperCase(),
    role: "member",
    status: "online",
    isBot: false,
    createdAt: "2026-01-01T00:00:00Z",
    ...extra,
  };
}

const LATER = "2099-06-01T15:30:00Z";

function Location() {
  return <p data-testid="location">{useLocation().pathname}</p>;
}

function renderCard(users: User[], userId = "usr_bob") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: Infinity } } });
  client.setQueryData<PaginatedResponse<User>>(["users"], { items: users });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={["/channels/ch_general"]}>
        <Routes>
          <Route
            path="*"
            element={
              <>
                <UserCardTrigger userId={userId} name="fallback">
                  Open card
                </UserCardTrigger>
                <button type="button">Elsewhere</button>
                <Location />
              </>
            }
          />
        </Routes>
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return client;
}

describe("UserCardTrigger", () => {
  beforeEach(() => {
    me = person("usr_alice");
    vi.mocked(createDm).mockReset();
  });

  it("shows who the person is, their status and their do not disturb", () => {
    renderCard([
      me,
      person("usr_bob", {
        displayName: "Bob Builder",
        statusEmoji: "🌴",
        statusText: "On holiday",
        statusExpiresAt: LATER,
        doNotDisturbUntil: LATER,
      }),
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Open card" }));

    const card = screen.getByRole("dialog", { name: "Bob Builder" });
    expect(within(card).getByText("@bob")).toBeTruthy();
    expect(within(card).getByText(/On holiday/).textContent).toMatch(/until/);
    expect(within(card).getByText(/Do not disturb until/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open card" }).getAttribute("aria-expanded")).toBe("true");
  });

  it("opens a direct message with them", async () => {
    vi.mocked(createDm).mockResolvedValue({ id: "ch_dm_bob" } as never);
    renderCard([me, person("usr_bob")]);
    fireEvent.click(screen.getByRole("button", { name: "Open card" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Message" }));

    await waitFor(() => expect(screen.getByTestId("location").textContent).toBe("/channels/ch_dm_bob"));
    expect(createDm).toHaveBeenCalledWith("usr_bob");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("closes on Escape and gives the focus back to what opened it", () => {
    renderCard([me, person("usr_bob")]);
    const trigger = screen.getByRole("button", { name: "Open card" });
    fireEvent.click(trigger);
    expect(document.activeElement).toBe(screen.getByRole("dialog"));

    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });

  it("closes on a click outside it", () => {
    renderCard([me, person("usr_bob")]);
    fireEvent.click(screen.getByRole("button", { name: "Open card" }));
    fireEvent.pointerDown(screen.getByRole("button", { name: "Elsewhere" }));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("follows a status change while open", async () => {
    const client = renderCard([me, person("usr_bob", { statusEmoji: "📅", statusText: "In a meeting" })]);
    fireEvent.click(screen.getByRole("button", { name: "Open card" }));
    expect(within(screen.getByRole("dialog")).getByText(/In a meeting/)).toBeTruthy();

    act(() => {
      client.setQueryData<PaginatedResponse<User>>(["users"], {
        items: [me, person("usr_bob", { statusEmoji: "🍜", statusText: "Lunch" })],
      });
    });
    // The query cache tells its components on a later tick.
    await waitFor(() => expect(within(screen.getByRole("dialog")).getByText(/Lunch/)).toBeTruthy());
    expect(within(screen.getByRole("dialog")).queryByText(/In a meeting/)).toBeNull();
  });

  it("offers my own profile's settings instead of a message", () => {
    renderCard([me, person("usr_bob")], "usr_alice");
    fireEvent.click(screen.getByRole("button", { name: "Open card" }));
    const card = screen.getByRole("dialog");
    expect(within(card).queryByRole("button", { name: "Message" })).toBeNull();
    fireEvent.click(within(card).getByRole("button", { name: "Edit your profile" }));
    expect(screen.getByTestId("location").textContent).toBe("/settings");
  });

  it("offers a guest no message, since a guest cannot start one", () => {
    me = person("usr_alice", { role: "guest" });
    renderCard([me, person("usr_bob")]);
    fireEvent.click(screen.getByRole("button", { name: "Open card" }));
    expect(within(screen.getByRole("dialog")).queryByRole("button", { name: "Message" })).toBeNull();
  });
});
