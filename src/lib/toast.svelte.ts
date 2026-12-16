export interface Toast {
  id: number;
  text: string;
  kind: "info" | "error";
}

class Toasts {
  items = $state<Toast[]>([]);
  private next = 1;

  show(text: string, kind: Toast["kind"] = "info"): void {
    const id = this.next++;
    this.items.push({ id, text, kind });
    setTimeout(() => this.dismiss(id), kind === "error" ? 5000 : 2200);
  }

  dismiss(id: number): void {
    this.items = this.items.filter((t) => t.id !== id);
  }
}

export const toasts = new Toasts();
