import Link from "next/link";
import { api } from "@/lib/api";

export default async function Dashboard() {
  const [issues, subs] = await Promise.all([api.listIssues(), api.subscriberCount()]);
  return (
    <main>
      <h1>Inkwell</h1>
      <p>{subs.count} subscribers</p>
      <Link href="/issues/new">New issue</Link>
      <ul>
        {issues.map((i) => (
          <li key={i.id}>
            {i.subject} <em>{i.status}</em>
          </li>
        ))}
      </ul>
    </main>
  );
}
