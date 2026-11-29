//! Shared recipe models and the rule-based "Structure it" parser.
//!
//! The parser turns pasted free text (OneNote, notes apps, messages) into
//! components with ingredients, steps with timers / temperatures / repeats,
//! and a "before you start" list of equipment and prep. It is deliberately
//! forgiving: anything it can't classify becomes a step the user can fix in
//! the review screen.

pub mod model;
pub mod parse;
pub mod web;

pub use model::{
    FavouriteChange,
    LoginResponse, Recipe, RecipeComponent, RecipeStep, RecipeSummary, ServerConfig, SyncChange, SyncRequest,
    SyncResponse, UserInfo,
};
pub use web::{WebRecipe, recipe_from_html};
pub use parse::{
    Component, Ingredient, Link, ParsedRecipe, Quantity, Repeat, Step, Temperature, Timer,
    parse_ingredient, parse_recipe, parse_step,
};
