// Local development only: an in-browser fake of the Inkwell API (MSW).
// Enabled by NEXT_PUBLIC_API_MOCKING=enabled; never shipped to production.
import { http, HttpResponse } from "msw";

const BASE = process.env.NEXT_PUBLIC_API_URL ?? "http://localhost:8000";

export const handlers = [
  http.get(`${BASE}/v1/issues`, () =>
    HttpResponse.json([{ id: "iss_1", subject: "Hello", body: "First!", status: "draft" }]),
  ),
  http.get(`${BASE}/v1/subscribers/count`, () => HttpResponse.json({ count: 42 })),
  http.post(`${BASE}/v1/issues/:id/send`, () => HttpResponse.json({ queued: 42 })),
];
