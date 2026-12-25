import type * as Contract from "../../lib/contracts/transfers";
const unavailable = async (): Promise<never> => { throw new Error("演示环境尚未模拟文件上传下载；请使用预置文件体验编辑。"); };
export const selectUploadFile: Contract.SelectUploadFile = unavailable;
export const selectUploadFiles: Contract.SelectUploadFiles = unavailable;
export const selectUploadFolder: Contract.SelectUploadFolder = unavailable;
export const selectDownloadPath: Contract.SelectDownloadPath = unavailable;
export const selectDownloadDirectory: Contract.SelectDownloadDirectory = unavailable;
export const uploadFile: Contract.UploadFile = unavailable;
export const downloadFile: Contract.DownloadFile = unavailable;
export const uploadDroppedEntries: Contract.UploadDroppedEntries = unavailable;
export const uploadSelectedEntries: Contract.UploadSelectedEntries = unavailable;
export const downloadDirectory: Contract.DownloadDirectory = unavailable;
export const cancelTransfer: Contract.CancelTransfer = unavailable;

export type * from "../../lib/contracts/transfers";
