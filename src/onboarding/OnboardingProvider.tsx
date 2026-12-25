import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { useWorkspace } from "../workspace/WorkspaceProvider";
import { OnboardingContext } from "./OnboardingContext";
import { GuideCard } from "./GuideCard";
import { guideSteps } from "./onboardingState";
import "./onboarding.css";

function canShow() {
  return !document.querySelector('[role="dialog"]:not(.onboarding-card)');
}

export function OnboardingProvider({ children }: { children: ReactNode }) {
  const { hydrated } = useWorkspace();
  const started = useRef(false);
  const [index, setIndex] = useState<number | null>(null);
  const [paused, setPaused] = useState(false);
  const [flashing, setFlashing] = useState(false);
  const start = useCallback(() => {
    started.current = true;
    setFlashing(false); setPaused(false); setIndex(0);
  }, []);
  const finish = useCallback(() => { setIndex(null); setFlashing(true); }, []);
  const skip = useCallback(() => { setIndex(null); }, []);

  useEffect(() => {
    if (!hydrated || started.current) return;
    const timer = window.setInterval(() => {
      if (started.current) { clearInterval(timer); return; }
      if (canShow()) { clearInterval(timer); start(); }
    }, 400);
    return () => clearInterval(timer);
  }, [hydrated, start]);
  useEffect(() => {
    if (index === null) return;
    const update = () => setPaused(!canShow());
    const timer = window.setInterval(update, 200);
    update();
    return () => clearInterval(timer);
  }, [index]);
  useEffect(() => {
    if (!flashing) return;
    const timer = window.setTimeout(() => setFlashing(false), 2400);
    return () => clearTimeout(timer);
  }, [flashing]);

  const last = { id: "restart", title: "随时重新查看", text: "页面底部的“重新引导”按钮会一直保留。点击完成后，可以从那里重新开始。", target: "restart" };
  const steps = [...guideSteps, last];
  const step = index === null ? null : steps[index];
  return <OnboardingContext.Provider value={{ start, flashing }}>
    {children}
    {step && !paused && <GuideCard {...step} index={index!} count={steps.length}
      onNext={() => index === steps.length - 1 ? finish() : setIndex(index! + 1)}
      onBack={() => setIndex(Math.max(0, index! - 1))} onSkip={skip}/>}
  </OnboardingContext.Provider>;
}
