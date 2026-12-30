import { describe, it, expect } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { Avatar } from "../avatar";

describe("Avatar", () => {
  it("shows the picture, and the initials when it does not load", () => {
    render(<Avatar name="Alice Liddell" src="https://idp.example/alice.png" />);
    const picture = screen.getByRole("img", { name: "Alice Liddell" });
    fireEvent.error(picture);
    expect(screen.queryByRole("img")).toBeNull();
    expect(screen.getByText("AL")).toBeInTheDocument();
  });
});
