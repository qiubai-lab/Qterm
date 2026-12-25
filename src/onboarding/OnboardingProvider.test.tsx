import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { OnboardingProvider } from "./OnboardingProvider";
import { OnboardingRestart } from "./OnboardingRestart";
import { guideSteps } from "./onboardingState";

vi.mock("../app/theme/AppThemeProvider", () => ({ useAppTheme: () => ({ theme: "cyberpunk" }) }));
vi.mock("../workspace/WorkspaceProvider", () => ({ useWorkspace: () => ({ hydrated: true }) }));
beforeEach(() => { localStorage.clear(); vi.useFakeTimers(); });
afterEach(() => { cleanup(); vi.useRealTimers(); localStorage.clear(); });
const tick = (ms = 500) => act(() => { vi.advanceTimersByTime(ms); });
it("introduces tools in rail order and uses the active theme for its portal", () => {
  expect(guideSteps.slice(-3).map(step => step.id)).toEqual(["files", "network", "git"]);
  render(<OnboardingProvider><OnboardingRestart/></OnboardingProvider>); tick();
  expect(screen.getByRole("dialog", { name: "使用引导" })).toHaveAttribute("data-demo-theme", "cyberpunk");
});
function advanceToEnd() {
  fireEvent.click(screen.getByRole("button", { name: "开始引导" }));
  for (let index = 0; index < 6; index++) fireEvent.click(screen.getByRole("button", { name: "下一步" }));
}

it("starts demo on each fresh mount despite old history, but not after skipping in the same page", () => {
  localStorage.setItem("qterm.onboarding.demo.shown", "true");
  const mount = () => render(<OnboardingProvider><OnboardingRestart/></OnboardingProvider>);
  const first = mount(); tick();
  expect(screen.getByText("欢迎使用 Qterm")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "跳过" })); tick(2000);
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "重新引导" }));
  expect(screen.getByText("欢迎使用 Qterm")).toBeInTheDocument();
  first.unmount(); mount(); tick();
  expect(screen.getByText("欢迎使用 Qterm")).toBeInTheDocument();
});

it("waits for other dialogs and pauses when a blocking flow opens", () => {
  const view = render(<OnboardingProvider><div role="dialog">认证</div></OnboardingProvider>);
  tick(); expect(screen.queryByText("欢迎使用 Qterm")).not.toBeInTheDocument();
  view.rerender(<OnboardingProvider><span/></OnboardingProvider>); tick();
  expect(screen.getByText("欢迎使用 Qterm")).toBeInTheDocument();
  view.rerender(<OnboardingProvider><div role="dialog">认证</div></OnboardingProvider>); tick();
  expect(screen.queryByText("欢迎使用 Qterm")).not.toBeInTheDocument();
  view.rerender(<OnboardingProvider><span/></OnboardingProvider>); tick();
  expect(screen.getByText("欢迎使用 Qterm")).toBeInTheDocument();
});

it("completes demo and clears the replay highlight", () => {
  render(<OnboardingProvider><OnboardingRestart/></OnboardingProvider>); tick();
  advanceToEnd();
  fireEvent.click(screen.getByRole("button", { name: "完成" }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "重新引导" })).toHaveClass("onboarding-replay-flash");
  tick(2500);
  expect(screen.getByRole("button", { name: "重新引导" })).not.toHaveClass("onboarding-replay-flash");
});
