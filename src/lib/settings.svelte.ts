// Shared settings state for the main window. Pages mutate `store.value` directly;
// App.svelte watches it and auto-saves (debounced) via save_settings.

import { api, errorText, subscribe } from "./api";
import { debounce } from "./debounce";
import type { Settings } from "./types";

export type SaveStatus = "idle" | "saving" | "saved" | "error";

class SettingsStore {
  value = $state<Settings | null>(null);
  status = $state<SaveStatus>("idle");
  error = $state("");
  /** JSON of the last state known to the backend; avoids echo saves. */
  private synced = "";
  private savedTimer: ReturnType<typeof setTimeout> | undefined;

  private saveSoon = debounce((s: Settings) => void this.save(s), 450);

  async load(): Promise<void> {
    const s = await api.getSettings();
    this.synced = JSON.stringify(s);
    this.value = s;
  }

  /** Start listening for changes made elsewhere (tray, onboarding in another window). */
  watchBackend(): () => void {
    return subscribe("settings-changed", (s) => {
      if (this.saveSoon.pending()) return; // local edits win; they are about to be saved
      if (s) {
        this.synced = JSON.stringify(s);
        this.value = s;
      } else {
        void this.load();
      }
    });
  }

  /** Called from an effect with a plain snapshot whenever `value` changes. */
  changed(snapshot: Settings): void {
    if (JSON.stringify(snapshot) === this.synced) return;
    this.status = "saving";
    this.saveSoon(snapshot);
  }

  /** Save immediately (used where the next step depends on it, e.g. finishing onboarding). */
  async flush(): Promise<void> {
    this.saveSoon.cancel();
    if (!this.value) return;
    const snap = $state.snapshot(this.value) as Settings;
    if (JSON.stringify(snap) !== this.synced) await this.save(snap);
  }

  private async save(s: Settings): Promise<void> {
    const json = JSON.stringify(s);
    try {
      await api.saveSettings(s);
      this.synced = json;
      this.status = "saved";
      this.error = "";
      clearTimeout(this.savedTimer);
      this.savedTimer = setTimeout(() => {
        if (this.status === "saved") this.status = "idle";
      }, 1800);
    } catch (e) {
      this.status = "error";
      this.error = errorText(e);
    }
  }
}

export const store = new SettingsStore();
