import { describe, it, expect } from "vitest";
import { render, screen } from "@testing-library/react";
import { Input } from "../input";

describe("Input", () => {
  it("is named by its label without an id from the caller", () => {
    render(
      <>
        <Input label="Name" />
        <Input label="URL" />
      </>,
    );
    expect(screen.getByLabelText("Name")).toBeInstanceOf(HTMLInputElement);
    expect(screen.getByLabelText("URL")).not.toBe(screen.getByLabelText("Name"));
  });

  it("keeps the id the caller gives", () => {
    render(<Input id="channel-name" label="Channel name" />);
    expect(screen.getByLabelText("Channel name")).toHaveAttribute("id", "channel-name");
  });
});
