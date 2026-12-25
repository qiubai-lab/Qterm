import type { VaultStatus } from "../../lib/contracts/credentials";

// The public demo has no credential vault and must never invoke native credential APIs.
export const getVaultStatus = async (): Promise<VaultStatus> => ({
  initialized: false, unlocked: false, legacy: false,
});
export const lockVault = async (): Promise<void> => {
  throw new Error("演示环境不支持凭证保险库操作");
};
