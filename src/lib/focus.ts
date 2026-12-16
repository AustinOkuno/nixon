/** Attachment that focuses an element when it appears (`autofocus` is unreliable in SPAs). */
export function focusOnMount(el: HTMLElement): void {
  requestAnimationFrame(() => el.focus());
}
