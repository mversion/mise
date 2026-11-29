// The cooking session in progress: which recipe, which step, which round of
// a repeated step, and what's been ticked off. One at a time, kept on this
// device (the synced session comes with the server).

export type CookSession = {
  recipeId: string;
  title: string;
  /** -1 = the "before you start" checklist */
  idx: number;
  /** 1-based round within a repeated step */
  round: number;
  batches: number;
  checked: string[];
  startedAt: number;
  /** "food" or "drink": cooking vs preparing. Missing in older sessions. */
  kind?: string;
};

/** What you're doing with this recipe: "cooking" food, "preparing" a drink. */
export function doing(kind: string | undefined) {
  return kind === 'drink' ? 'preparing' : 'cooking';
}

/** Same, with a capital: "Cooking" / "Preparing". */
export function Doing(kind: string | undefined) {
  const d = doing(kind);
  return d[0].toUpperCase() + d.slice(1);
}

const KEY = 'mise-cook';

function load(): CookSession | null {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? 'null');
  } catch {
    return null;
  }
}

class Cook {
  session = $state<CookSession | null>(load());

  #save() {
    try {
      if (this.session) localStorage.setItem(KEY, JSON.stringify(this.session));
      else localStorage.removeItem(KEY);
    } catch {
      /* not persisted */
    }
  }

  begin(recipeId: string, title: string, batches: number, kind = 'food') {
    if (this.session?.recipeId === recipeId) {
      this.session.batches = batches;
      this.session.kind = kind;
    } else {
      this.session = { recipeId, title, idx: -1, round: 1, batches, checked: [], startedAt: Date.now(), kind };
    }
    this.#save();
  }

  update(patch: Partial<CookSession>) {
    if (!this.session) return;
    this.session = { ...this.session, ...patch };
    this.#save();
  }

  toggle(key: string) {
    if (!this.session) return;
    const c = this.session.checked;
    this.update({ checked: c.includes(key) ? c.filter((k) => k !== key) : [...c, key] });
  }

  end() {
    this.session = null;
    this.#save();
  }
}

export const cook = new Cook();
