import { environmentForeground } from "../../remoteRuntime/desktop/foreground";

const hiddenContent = '[hidden], [inert], [aria-hidden="true"]';

export function notificationWorkbenchAvailable(): boolean {
  if (!environmentForeground()) return false;
  // The host document also contains a hidden, inert stage for each background server.
  const stage = document.querySelector(".workspace-stage > .workspace-stage-content");
  if (stage?.closest(hiddenContent)) return false;
  return !Array.from(document.querySelectorAll('[role="dialog"]')).some(dialog => !dialog.closest(hiddenContent));
}

export function focusedNotificationBlock(): string | null {
  const element = document.activeElement;
  if (!document.hasFocus() || !element || element.closest(hiddenContent)) return null;
  return element.closest<HTMLElement>("[data-layout-block]")?.dataset.layoutBlock ?? null;
}
