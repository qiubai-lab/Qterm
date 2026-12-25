import { createContext, useContext } from "react";

interface OnboardingContextValue {
  flashing: boolean;
  start: () => void;
}
export const OnboardingContext = createContext<OnboardingContextValue | null>(null);
export const useOnboarding = () => useContext(OnboardingContext);
