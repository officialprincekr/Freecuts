// The user's display name, used for the greeting clip on new projects.
const NAME_KEY = "freecuts-user-name";

export function savedUserName(): string {
  try {
    return localStorage.getItem(NAME_KEY) ?? "";
  } catch {
    return "";
  }
}

export function saveUserName(name: string): void {
  try {
    localStorage.setItem(NAME_KEY, name.trim());
  } catch {
    // Storage is optional.
  }
}
