import type * as Contract from "../../lib/contracts/settings";

export const getSettings: Contract.GetSettings = async () => ({
  appearance: { theme: "cyberpunk", terminalFontSize: 13, fileBrowserFontSize: 11, gitFontSize: 11 },
});

export type * from "../../lib/contracts/settings";
