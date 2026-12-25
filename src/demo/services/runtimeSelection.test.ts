import { afterEach, expect, it, vi } from "vitest";
import { connectLocalSession, closeLocalSession } from "@qterm/services/localSessions";
import { resetDemoSessions } from "../sessionRegistry";

afterEach(resetDemoSessions);

it("connects only to a simulated terminal without network access", async () => {
  const fetch = vi.spyOn(globalThis, "fetch").mockRejectedValue(new Error("unexpected network request"));
  try {
    const connection = await connectLocalSession(80, 24, vi.fn(), vi.fn(), true);
    expect(connection.sessionId).toMatch(/^demo-session-/);
    await closeLocalSession(connection.sessionId);
    expect(fetch).not.toHaveBeenCalled();
  } finally {
    fetch.mockRestore();
  }
});
