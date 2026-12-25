import type * as Contract from "../../lib/contracts/files";
import { getDemoProject, type DemoFile } from "../demoProject";
import { DEMO_HOME } from "../fixtures";
import { featureTarget, openFeatureSession } from "../featureSessions";

function project(id: string | null) { return getDemoProject(id ? featureTarget(id, "files") : null); }
function document(file: DemoFile): Contract.FileDocument { return { content: file.content, revision: String(file.revision), modifiedAt: null, size: new TextEncoder().encode(file.content).length }; }
function listing(id: string | null, input: string): Contract.DirectoryListing {
  const owner = project(id); const path = owner.resolve(DEMO_HOME, input);
  return { path, entries: owner.list(path).map(entry => ({ ...entry, isSymlink: false, size: entry.isDirectory ? 0 : document(owner.read(entry.path)).size, modifiedAt: null, permissionMode: entry.isDirectory ? 493 : 420 })) };
}
export const listLocalDirectory: Contract.ListLocalDirectory = async path => listing(null, path);
export const listRemoteDirectory: Contract.ListRemoteDirectory = async (id, path) => listing(id, path);
export const listLocalRoots: Contract.ListLocalRoots = async () => [{ name: "演示项目", path: DEMO_HOME }];
export const readTextFile: Contract.ReadTextFile = async (id, path) => document(project(id).read(path));
export const writeTextFile: Contract.WriteTextFile = async (id, path, content, revision) => document(project(id).write(path, content, Number(revision)));
export const connectFileSession: Contract.ConnectFileSession = async (input, event) => openFeatureSession("files", input.profileId, event);
const unavailable = async (): Promise<never> => { throw new Error("此文件操作尚未模拟；可体验文本预览、编辑和保存。"); };
export const readBinaryFile: Contract.ReadBinaryFile = unavailable;
export const copyFile: Contract.CopyFile = unavailable;
export const createEntry: Contract.CreateEntry = unavailable;
export const renameEntry: Contract.RenameEntry = unavailable;
export const deleteEntry: Contract.DeleteEntry = unavailable;

export type * from "../../lib/contracts/files";
