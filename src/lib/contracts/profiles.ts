export type AuthPreference = "password" | "privateKey" | "sshAgent" | "manual";

export interface ConnectionProfile {
  id: string;
  name: string;
  host: string;
  port: number;
  username: string;
  authPreference: AuthPreference;
  credentialId?: string | null;
  groupId: string | null;
  jumpProfileIds?: string[];
}

export interface ProfileGroup {
  id: string;
  name: string;
}

export type ListProfiles = () => Promise<ConnectionProfile[]>;
export type ListProfileGroups = () => Promise<ProfileGroup[]>;
