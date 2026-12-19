// Mirrors mise-core's Recipe (crates/mise-core/src/model.rs).

export type Quantity = { min: number; max: number | null };
export type Amount = { qty: Quantity; unit: string };
export type Ingredient = { raw: string; qty: Quantity | null; unit: string | null; item: string; note: string | null; alt?: Amount | null };
export type Timer = { label: string; min_seconds: number; max_seconds: number | null };
export type Temperature = { value: number; unit: string };
export type Repeat = { min: number; max: number | null };
export type Link = { url: string; title: string | null };

export type RecipeStep = {
  text: string;
  section: string | null;
  timers: Timer[];
  temperature: Temperature | null;
  repeat: Repeat | null;
  parallel: boolean;
};

export type RecipeComponent = { name: string; ingredients: Ingredient[] };

export type Recipe = {
  id: string;
  title: string;
  kind: 'food' | 'drink';
  description: string;
  tags: string[];
  makes: string;
  photo: string | null;
  video: Link | null;
  links: Link[];
  equipment: string[];
  prep: string[];
  components: RecipeComponent[];
  steps: RecipeStep[];
  notes: string;
  source: string;
  favourite: boolean;
  owner: string;
  private: boolean;
  created_at: number;
  updated_at: number;
};

export type RecipeSummary = {
  id: string;
  title: string;
  kind: 'food' | 'drink';
  tags: string[];
  photo: string | null;
  total_seconds: number;
  favourite: boolean;
  owner: string;
  private: boolean;
  updated_at: number;
};

export type SearchQuery = {
  text?: string;
  with?: string[];
  without?: string[];
  kind?: '' | 'food' | 'drink';
  favourites?: boolean;
};

export function emptyRecipe(): Recipe {
  return {
    id: '',
    title: '',
    kind: 'food',
    description: '',
    tags: [],
    makes: '',
    photo: null,
    video: null,
    links: [],
    equipment: [],
    prep: [],
    components: [{ name: 'Ingredients', ingredients: [] }],
    steps: [],
    notes: '',
    source: 'Manual',
    favourite: false,
    owner: '',
    private: false,
    created_at: 0,
    updated_at: 0,
  };
}
