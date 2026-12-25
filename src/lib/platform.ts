export type DesktopPlatform = "macos" | "windows" | "linux";

export function currentDesktopPlatform(): DesktopPlatform {
  if (typeof navigator === "undefined") return "linux";
  const navigatorWithData = navigator as Navigator & { userAgentData?: { platform?: string } };
  const value = `${navigatorWithData.userAgentData?.platform ?? ""} ${navigator.platform ?? ""} ${navigator.userAgent ?? ""}`.toLowerCase();
  if (value.includes("mac")) return "macos";
  if (value.includes("win")) return "windows";
  return "linux";
}
