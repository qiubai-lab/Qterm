let enabled = false;
let showBody = false;
export const getNotificationSettings = async () => enabled;
export const updateNotificationSettings = async (value: boolean) => { enabled = value; };
export const getNotificationBodySettings = async () => showBody;
export const updateNotificationBodySettings = async (value: boolean) => { showBody = value; };
/** Demo notifications remain in the workbench; never request system permission. */
export const sendTerminalNotification: (source: string, body: string) => Promise<void> = async () => undefined;
