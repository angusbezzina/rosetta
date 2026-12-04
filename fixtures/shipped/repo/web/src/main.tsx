import { createRoot } from "react-dom/client";

async function findings(): Promise<string[]> {
  return (await fetch("/api/findings")).json();
}

createRoot(document.getElementById("root")!).render(<pre>{String(await findings())}</pre>);
