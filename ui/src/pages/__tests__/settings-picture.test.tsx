import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { ProfilePicture } from "../settings";
import * as users from "../../lib/api/users";
import * as avatar from "../../lib/avatar";
import { ApiError } from "../../lib/api/client";
import type { User } from "../../lib/api/types";

const { updateUser } = vi.hoisted(() => ({ updateUser: vi.fn() }));

vi.mock("../../lib/api/users", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/api/users")>();
  return { ...actual, setMyAvatar: vi.fn(), removeMyAvatar: vi.fn() };
});
vi.mock("../../lib/avatar", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../../lib/avatar")>();
  return { ...actual, squarePicture: vi.fn() };
});
vi.mock("../../lib/auth/use-auth", () => ({ useAuth: () => ({ updateUser }) }));

const alice = { id: "usr_alice", username: "alice", displayName: "Alice", role: "member" } as User;
const uploaded = "/api/users/usr_alice/avatar?v=0123456789abcdef";

function show(user: User) {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={qc}>
      <ProfilePicture user={user} />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  updateUser.mockReset();
  vi.mocked(users.setMyAvatar).mockReset();
  vi.mocked(users.removeMyAvatar).mockReset();
  vi.mocked(avatar.squarePicture).mockReset();
});

describe("changing my picture", () => {
  it("uploads the picked file squared, and shows the new picture everywhere", async () => {
    const square = new Blob(["png"], { type: "image/png" });
    vi.mocked(avatar.squarePicture).mockResolvedValue(square);
    vi.mocked(users.setMyAvatar).mockResolvedValue({ ...alice, avatarUrl: uploaded });
    show(alice);
    const picked = new File(["photo"], "me.jpg", { type: "image/jpeg" });
    fireEvent.change(screen.getByLabelText("Picture file"), { target: { files: [picked] } });
    await waitFor(() => expect(users.setMyAvatar).toHaveBeenCalledWith(square));
    expect(avatar.squarePicture).toHaveBeenCalledWith(picked);
    await waitFor(() => expect(updateUser).toHaveBeenCalledWith({ ...alice, avatarUrl: uploaded }));
  });

  it("says why a picture is refused", async () => {
    vi.mocked(avatar.squarePicture).mockResolvedValue(new Blob(["x"], { type: "image/png" }));
    vi.mocked(users.setMyAvatar).mockRejectedValue(
      new ApiError({ type: "urn:burst:error:bad-request", title: "Bad Request", status: 400, detail: "the picture is not a PNG, JPEG, GIF or WebP image" }),
    );
    show(alice);
    fireEvent.change(screen.getByLabelText("Picture file"), { target: { files: [new File(["x"], "x.png", { type: "image/png" })] } });
    expect(await screen.findByRole("alert")).toHaveTextContent("not a PNG, JPEG, GIF or WebP image");
    expect(updateUser).not.toHaveBeenCalled();
  });

  it("offers to remove an uploaded picture, and only that", async () => {
    vi.mocked(users.removeMyAvatar).mockResolvedValue({ ...alice, avatarUrl: undefined });
    show({ ...alice, avatarUrl: "https://idp.example/alice.png" });
    expect(screen.queryByRole("button", { name: "Remove picture" })).toBeNull();

    document.body.innerHTML = "";
    show({ ...alice, avatarUrl: uploaded });
    fireEvent.click(screen.getByRole("button", { name: "Remove picture" }));
    await waitFor(() => expect(users.removeMyAvatar).toHaveBeenCalled());
    await waitFor(() => expect(updateUser).toHaveBeenCalledWith({ ...alice, avatarUrl: undefined }));
  });
});
