// Reordering a list of cards by a drag handle or Alt+↑/↓, and moving the focus to a card. The
// order is only how the user likes to see the cards: nothing in the backend depends on it.
//
// Each card element carries `data-card-index`, its handle is a `DragHandle`, and its name field
// carries `data-card-name`.

import { tick } from "svelte";

/** How close to the edge of the scrolled page a drag starts scrolling it, and how fast. */
const EDGE_PX = 48;
const SCROLL_PX_PER_FRAME = 12;

interface Options {
  /** The element holding the cards. */
  list: () => HTMLElement | null;
  count: () => number;
  move: (from: number, to: number) => void;
}

export class CardSort {
  from = $state<number | null>(null);
  over = $state<number | null>(null);
  /** For screen readers, after a move. */
  announcement = $state("");
  #options: Options;
  #pointerY = 0;

  constructor(options: Options) {
    this.#options = options;
  }

  get count(): number {
    return this.#options.count();
  }

  dropBefore = (index: number): boolean => this.from !== null && this.over === index && this.from > index;
  dropAfter = (index: number): boolean => this.from !== null && this.over === index && this.from < index;

  start(event: PointerEvent, index: number): void {
    if (event.button !== 0 || this.count < 2) return;
    event.preventDefault();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    this.#pointerY = event.clientY;
    this.from = index;
    this.over = index;
    requestAnimationFrame(this.#scrollAtEdge);
  }

  drag(event: PointerEvent): void {
    if (this.from === null) return;
    this.#pointerY = event.clientY;
    this.#updateOver();
  }

  end(commit: boolean): void {
    const { from, over } = this;
    this.from = null;
    this.over = null;
    if (commit && from !== null && over !== null && this.#move(from, over)) void this.#reveal(over);
  }

  async keydown(event: KeyboardEvent, index: number): Promise<void> {
    if (event.key === "Escape" && this.from !== null) {
      this.end(false);
      return;
    }
    const delta = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : 0;
    if (!event.altKey || delta === 0) return;
    event.preventDefault();
    const to = index + delta;
    if (!this.#move(index, to)) return;
    const card = await this.#reveal(to);
    card?.querySelector<HTMLElement>(".drag-handle")?.focus({ preventScroll: true });
  }

  /** Brings a card into view with its name selected, ready to be typed over. */
  async focusName(index: number): Promise<void> {
    const card = await this.#reveal(index);
    const name = card?.querySelector<HTMLInputElement>("[data-card-name]");
    name?.focus({ preventScroll: true });
    name?.select();
  }

  /** Scrolls the card into view, once the list shows its new order. */
  async #reveal(index: number): Promise<HTMLElement | null> {
    await tick();
    const card = this.#options.list()?.querySelector<HTMLElement>(`[data-card-index="${index}"]`) ?? null;
    card?.scrollIntoView({ block: "nearest" });
    return card;
  }

  #move(from: number, to: number): boolean {
    if (from === to || to < 0 || to >= this.count) return false;
    this.#options.move(from, to);
    this.announcement = `Moved from position ${from + 1} to ${to + 1}.`;
    return true;
  }

  /** The card whose middle is nearest to the pointer. */
  #updateOver(): void {
    let best = Infinity;
    for (const card of this.#options.list()?.querySelectorAll<HTMLElement>("[data-card-index]") ?? []) {
      const box = card.getBoundingClientRect();
      const distance = Math.abs(this.#pointerY - (box.top + box.height / 2));
      if (distance < best) {
        best = distance;
        this.over = Number(card.dataset.cardIndex);
      }
    }
  }

  // Cards are tall, so the target is often out of view.
  #scrollAtEdge = (): void => {
    if (this.from === null) return;
    const page = this.#options.list()?.closest(".content");
    if (page) {
      const box = page.getBoundingClientRect();
      const step =
        this.#pointerY < box.top + EDGE_PX
          ? -SCROLL_PX_PER_FRAME
          : this.#pointerY > box.bottom - EDGE_PX
            ? SCROLL_PX_PER_FRAME
            : 0;
      if (step !== 0) {
        page.scrollBy(0, step);
        this.#updateOver();
      }
    }
    requestAnimationFrame(this.#scrollAtEdge);
  };
}
