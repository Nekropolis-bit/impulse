//! What is known of each game's camera: the ways to it in the game's memory, and how its places lie on the trainer's.

mod fit;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

pub use fit::{Fit, Fitting};

use crate::{
    library::GameId,
    storage::{Paths, Stored},
};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Camera {
    /// As the overlay told them. Another build of the game may end them all: the search finds new ones.
    pub paths: Vec<String>,
    pub fit: Option<Fit>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    games: HashMap<GameId, Camera>,
}

pub struct Cameras(Stored<Kept>);

impl Cameras {
    pub fn load(paths: &Paths) -> Self {
        Self(Stored::load(paths.cameras()))
    }

    pub fn of(&self, game: &GameId) -> Camera {
        self.0.games.get(game).cloned().unwrap_or_default()
    }

    pub fn edit(&mut self, game: &GameId, change: impl FnOnce(&mut Camera)) {
        self.0.edit(|kept| change(kept.games.entry(game.clone()).or_default()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_is_there_the_next_time() {
        let (paths, game) = (crate::storage::temp_paths(), GameId::exe("C:\\game.exe".as_ref()));
        Cameras::load(&paths).edit(&game, |camera| camera.paths = vec!["10,20 game.exe".into()]);
        assert_eq!(Cameras::load(&paths).of(&game).paths, ["10,20 game.exe"]);
    }
}
