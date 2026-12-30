/**
 * Profile pictures: preparing one for upload, and the address an `<img>` loads
 * one from.
 */
import { getAccessToken } from "./api/client";

/** The side of the square the browser sends; Burst keeps 256 pixels. */
export const UPLOAD_SIDE = 512;
/** The largest upload Burst and its gateway accept. */
export const MAX_UPLOAD_BYTES = 1024 * 1024;

/**
 * `file` cropped to its centre square and drawn at `side` pixels: a photo
 * from a phone fits under the upload limit. Keeps transparency for PNG, GIF
 * and WebP; a photo becomes a JPEG.
 */
export async function squarePicture(file: File, side = UPLOAD_SIDE): Promise<Blob> {
  const bitmap = await createImageBitmap(file);
  const source = Math.min(bitmap.width, bitmap.height);
  const canvas = document.createElement("canvas");
  canvas.width = side;
  canvas.height = side;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("This browser cannot prepare the picture.");
  context.drawImage(
    bitmap,
    (bitmap.width - source) / 2,
    (bitmap.height - source) / 2,
    source,
    source,
    0,
    0,
    side,
    side,
  );
  bitmap.close();
  const photo = file.type === "image/jpeg";
  const encode = (type: string, quality?: number) =>
    new Promise<Blob>((resolve, reject) =>
      canvas.toBlob((blob) => (blob ? resolve(blob) : reject(new Error("The picture could not be encoded."))), type, quality),
    );
  const blob = await encode(photo ? "image/jpeg" : "image/png", photo ? 0.9 : undefined);
  return blob.size <= MAX_UPLOAD_BYTES ? blob : encode("image/jpeg", 0.8);
}

/** Whether `url` is a picture uploaded to Burst, which Burst serves. */
export function isUploadedPicture(url: string | undefined | null): boolean {
  return !!url && url.startsWith("/api/users/");
}

/**
 * The address to load `url` from. A picture Burst serves needs the access
 * token, which an `<img>` cannot send as a header.
 */
export function pictureSrc(url: string | undefined | null): string | undefined {
  if (!url) return undefined;
  if (!isUploadedPicture(url)) return url;
  const token = getAccessToken();
  if (!token) return url;
  return `${url}${url.includes("?") ? "&" : "?"}access_token=${encodeURIComponent(token)}`;
}
