import type { GitObservationTarget } from "../../lib/contracts/gitObservation";
import type { GitSnapshot } from "./git";
export const supportsGitObservation = false;
// The in-memory demo has no remote change feed.
export function subscribeGitObservation(_target: GitObservationTarget, _changed: (read: () => Promise<GitSnapshot>) => void): () => void {
  void _target; void _changed;
  return () => undefined;
}
