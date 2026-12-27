// The settings workspace reuses the permissions of the modules it configures.
export const settingsAccess: Record<string, string[]> = {
  settings: ["system:setting:list"],
  project: ["system:setting:update"],
  chat: ["system:setting:list"],
  claurst: ["system:setting:update"],
  visibility: ["system:role:assign_data_scopes"],
  connections: ["system:database:list"],
  primary: ["system:database:list"],
  access: ["system:setting:list"],
  cloudflare: ["system:ddns:view", "system:certificate:list"],
  dicts: ["system:dict:list"],
  mobile: [],
};
