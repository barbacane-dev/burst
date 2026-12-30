import { describe, it, expect, vi, beforeEach } from "vitest";
import { cleanup, render, screen, fireEvent, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { MessageBubble } from "../message-bubble";
import * as api from "../../../lib/api/channels";
import type { Message, PaginatedResponse } from "../../../lib/api/types";

vi.mock("../../../lib/api/channels", () => ({
  addReaction: vi.fn(),
  removeReaction: vi.fn(),
  pinMessage: vi.fn(),
  editMessage: vi.fn(),
  deleteMessage: vi.fn(),
}));

const mine: Message = {
  id: "msg_1",
  channelId: "ch_general",
  userId: "usr_bob",
  content: "lunch at noon?",
  replyCount: 0,
  reactions: [],
  attachments: [],
  createdAt: "2026-12-30T12:00:00Z",
};
const theirs: Message = { ...mine, id: "msg_2", userId: "usr_alice", content: "sure" };

function show(message: Message, canDeleteOthers = false) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const initial: PaginatedResponse<Message> = { items: [message] };
  // The bubble shows what the list holds, as the channel page renders it.
  function Bubble() {
    const { data } = useQuery({
      queryKey: ["messages", "ch_general"],
      queryFn: () => Promise.resolve(initial),
      initialData: initial,
      staleTime: Infinity,
    });
    return (
      <MessageBubble
        message={data.items[0]}
        currentUserId="usr_bob"
        channelId="ch_general"
        usersById={new Map([["usr_bob", "Bob"], ["usr_alice", "Alice"]])}
        canDeleteOthers={canDeleteOthers}
      />
    );
  }
  render(
    <QueryClientProvider client={client}>
      <Bubble />
    </QueryClientProvider>,
  );
  return client;
}

beforeEach(() => {
  vi.mocked(api.editMessage).mockReset();
  vi.mocked(api.deleteMessage).mockReset().mockResolvedValue(undefined);
});

describe("editing and deleting a message", () => {
  it("offers edit and delete on one's own message, neither on another's", () => {
    show(mine);
    expect(screen.getByTitle("Edit message")).toBeInTheDocument();
    expect(screen.getByTitle("Delete message")).toBeInTheDocument();
  });

  it("offers a moderator delete, never edit, on another's message", () => {
    show(theirs);
    expect(screen.queryByTitle("Edit message")).toBeNull();
    expect(screen.queryByTitle("Delete message")).toBeNull();
    cleanup();
    show(theirs, true);
    expect(screen.queryByTitle("Edit message")).toBeNull();
    expect(screen.getByTitle("Delete message")).toBeInTheDocument();
  });

  it("saves an edit with Enter and shows it", async () => {
    vi.mocked(api.editMessage).mockResolvedValue({ ...mine, content: "lunch at one?", editedAt: "2026-12-30T12:01:00Z" });
    show(mine);
    fireEvent.click(screen.getByTitle("Edit message"));
    const box = screen.getByLabelText("Edit message");
    expect(box).toHaveValue("lunch at noon?");
    fireEvent.change(box, { target: { value: "lunch at one?" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(api.editMessage).toHaveBeenCalledWith("ch_general", "msg_1", "lunch at one?"));
    expect(await screen.findByText("lunch at one?")).toBeInTheDocument();
    expect(screen.getByText("(edited)")).toBeInTheDocument();
  });

  it("drops an edit with Escape, and sends nothing unchanged", async () => {
    show(mine);
    fireEvent.click(screen.getByTitle("Edit message"));
    fireEvent.keyDown(screen.getByLabelText("Edit message"), { key: "Escape" });
    expect(screen.queryByLabelText("Edit message")).toBeNull();
    fireEvent.click(screen.getByTitle("Edit message"));
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    // A mutation calls the API on a later tick.
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(api.editMessage).not.toHaveBeenCalled();
    expect(screen.queryByLabelText("Edit message")).toBeNull();
  });

  it("deletes only once confirmed", async () => {
    show(mine);
    fireEvent.click(screen.getByTitle("Delete message"));
    const confirm = screen.getByRole("alertdialog", { name: "Delete this message?" });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(confirm).not.toBeInTheDocument();
    expect(api.deleteMessage).not.toHaveBeenCalled();

    fireEvent.click(screen.getByTitle("Delete message"));
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(api.deleteMessage).toHaveBeenCalledWith("ch_general", "msg_1"));
    expect(await screen.findByText("This message was deleted")).toBeInTheDocument();
  });
});
