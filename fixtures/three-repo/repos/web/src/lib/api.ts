const BASE = process.env.NEXT_PUBLIC_API_URL ?? "https://api.inkwell.example";

export type Issue = {
  id: string;
  subject: string;
  body: string;
  status: "draft" | "scheduled" | "sent";
};

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${BASE}${path}`, {
    ...init,
    credentials: "include",
    headers: { "content-type": "application/json", ...(init?.headers ?? {}) },
  });
  if (!res.ok) throw new Error(`API ${res.status} on ${path}`);
  return res.json() as Promise<T>;
}

export const api = {
  listIssues: () => request<Issue[]>("/v1/issues"),
  createIssue: (subject: string, body: string) =>
    request<Issue>("/v1/issues", { method: "POST", body: JSON.stringify({ subject, body }) }),
  sendIssue: (id: string) => request<{ queued: number }>(`/v1/issues/${id}/send`, { method: "POST" }),
  subscriberCount: () => request<{ count: number }>("/v1/subscribers/count"),
};
