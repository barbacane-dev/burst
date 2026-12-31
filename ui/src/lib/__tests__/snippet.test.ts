import { describe, expect, it } from "vitest";
import { snippetParts } from "../snippet";

describe("snippetParts", () => {
  it("sets the marked matches apart from the rest", () => {
    expect(snippetParts("The <mark>deploy</mark> is <mark>ready</mark>")).toEqual([
      { text: "The ", match: false },
      { text: "deploy", match: true },
      { text: " is ", match: false },
      { text: "ready", match: true },
    ]);
  });

  it("decodes the escaped characters once", () => {
    expect(snippetParts("&lt;img src=x&gt; &amp;lt; &quot;a&quot; &#39;b&#39;")).toEqual([
      { text: "<img src=x> &lt; \"a\" 'b'", match: false },
    ]);
  });

  it("keeps any other tag as text", () => {
    expect(snippetParts('<img src=x onerror="alert(1)"><mark>x</mark>')).toEqual([
      { text: '<img src=x onerror="alert(1)">', match: false },
      { text: "x", match: true },
    ]);
  });
});
