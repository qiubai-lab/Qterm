import { expect, it } from "vitest";
import { getVaultStatus, lockVault } from "./credentials";


it("reports no demo vault and rejects vault mutations without native calls", async () => {
  expect(await getVaultStatus()).toEqual({ initialized: false, unlocked: false, legacy: false });
  await expect(lockVault()).rejects.toThrow("演示环境不支持凭证保险库操作");
});
