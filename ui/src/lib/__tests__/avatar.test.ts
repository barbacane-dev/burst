import { describe, it, expect, afterEach } from "vitest";
import { isUploadedPicture, pictureSrc } from "../avatar";
import { setAccessToken } from "../api/client";

describe("picture addresses", () => {
  afterEach(() => setAccessToken(null));

  it("tells an uploaded picture from an identity provider's", () => {
    expect(isUploadedPicture("/api/users/usr_1/avatar?v=0123456789abcdef")).toBe(true);
    expect(isUploadedPicture("https://idp.example/pictures/alice.png")).toBe(false);
    expect(isUploadedPicture(undefined)).toBe(false);
  });

  it("carries the access token to a picture Burst serves, and to no other", () => {
    setAccessToken("tok en");
    expect(pictureSrc("/api/users/usr_1/avatar?v=0123456789abcdef")).toBe(
      "/api/users/usr_1/avatar?v=0123456789abcdef&access_token=tok%20en",
    );
    expect(pictureSrc("https://idp.example/pictures/alice.png")).toBe("https://idp.example/pictures/alice.png");
    expect(pictureSrc(undefined)).toBeUndefined();
  });
});
