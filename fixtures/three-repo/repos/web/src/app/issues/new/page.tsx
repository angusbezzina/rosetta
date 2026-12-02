"use client";

import { useState } from "react";
import { api } from "@/lib/api";

export default function NewIssue() {
  const [subject, setSubject] = useState("");
  const [body, setBody] = useState("");
  const [status, setStatus] = useState<string | null>(null);

  async function saveAndSend() {
    const issue = await api.createIssue(subject, body);
    const { queued } = await api.sendIssue(issue.id);
    setStatus(`Queued for ${queued} subscribers`);
  }

  return (
    <form onSubmit={(e) => { e.preventDefault(); void saveAndSend(); }}>
      <input value={subject} onChange={(e) => setSubject(e.target.value)} placeholder="Subject" />
      <textarea value={body} onChange={(e) => setBody(e.target.value)} />
      <button type="submit">Send</button>
      {status && <p>{status}</p>}
    </form>
  );
}
