import type * as Contract from "../../lib/contracts/profiles";
import { demoProfiles } from "../fixtures";

export const listProfiles: Contract.ListProfiles = async () => structuredClone(demoProfiles);
export const listProfileGroups: Contract.ListProfileGroups = async () => [{ id: "demo-servers", name: "演示服务器" }];

export type * from "../../lib/contracts/profiles";
