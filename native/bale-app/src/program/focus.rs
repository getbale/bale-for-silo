//! Which of the window's places has the focus: the pages with everything that is drawn with them, the player, or its controls.
//! Who of the pages has it is the window's own matter ([`crate::window::focus`]).
//!
//! The player keeps it while it is on screen, but for what opens over both.

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Pages,
    /// This player, with nothing on it to choose.
    Player(u64),
    /// Its controls.
    Controls(u64),
}

impl Place {
    fn is_of(self, player: u64) -> bool {
        matches!(self, Self::Player(number) | Self::Controls(number) if number == player)
    }
}

#[derive(Debug)]
struct Player {
    number: u64,
    /// It is laid out, and can take the focus.
    is_there: bool,
    shows_controls: bool,
    lets_controls: bool,
    /// What is to have the focus as soon as it can.
    wants: Option<Place>,
}

/// What follows from a change: the first loses the focus before the second gets it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub from: Option<Place>,
    pub to: Option<Place>,
}

#[derive(Debug, Default)]
pub struct Focus {
    has: Option<Place>,
    /// Who was told last that it has the focus.
    told: Option<Place>,
    player: Option<Player>,
    /// Something is open over everything, and this of the player had the focus before.
    is_layer_open: bool,
    before_layer: Option<Place>,
}

impl Focus {
    pub fn has(&self) -> Option<Place> {
        self.has
    }

    /// Whoever asks passes it on.
    pub fn moved(&mut self) -> Moved {
        if self.has == self.told {
            return Moved::default();
        }
        Moved {
            from: std::mem::replace(&mut self.told, self.has),
            to: self.has,
        }
    }

    /// The pages want it. The player on screen keeps it, unless they want it for what is open over it.
    pub fn pages_take(&mut self) {
        if self.is_layer_open || self.player.is_none() {
            self.has = Some(Place::Pages);
        }
    }

    pub fn player_comes(&mut self, number: u64) {
        self.player = Some(Player {
            number,
            is_there: false,
            shows_controls: false,
            lets_controls: false,
            wants: Some(Place::Player(number)),
        });
    }

    pub fn player_is_there(&mut self) {
        self.change(|player| player.is_there = true);
    }

    /// Something else is on screen from now on. The focus stays until that takes it.
    pub fn player_leaves(&mut self) {
        self.player = None;
    }

    /// It has faded out.
    pub fn player_is_gone(&mut self, number: u64) {
        for place in [&mut self.has, &mut self.before_layer] {
            if place.is_some_and(|place| place.is_of(number)) {
                *place = None;
            }
        }
    }

    pub fn show_controls(&mut self, is_shown: bool) {
        self.change(|player| player.shows_controls = is_shown);
    }

    pub fn let_controls(&mut self, takes_focus: bool) {
        self.change(|player| player.lets_controls = takes_focus);
    }

    pub fn controls_take(&mut self) {
        self.change(|player| player.wants = Some(Place::Controls(player.number)));
    }

    pub fn player_takes(&mut self) {
        self.change(|player| player.wants = Some(Place::Player(player.number)));
    }

    /// What is open over everything is about to have the focus.
    pub fn layer_takes(&mut self) {
        if !self.is_layer_open {
            self.is_layer_open = true;
            self.before_layer = self.has.filter(|had| *had != Place::Pages);
        }
    }

    /// What had the focus before has it again.
    pub fn layer_gives_back(&mut self) {
        if !std::mem::take(&mut self.is_layer_open) {
            return;
        }
        let before = self.before_layer.take();
        self.change(|player| {
            let its = before.filter(|place| place.is_of(player.number));
            let can_have_it = player.shows_controls && player.lets_controls;
            // Its controls may have gone meanwhile.
            let its = its.map(|place| match place {
                Place::Controls(number) if !can_have_it => Place::Player(number),
                place => place,
            });
            player.wants = player.wants.or(its);
        });
    }

    fn change(&mut self, work: impl FnOnce(&mut Player)) {
        let Some(player) = &mut self.player else {
            return;
        };
        work(player);
        let (page, controls) = (Place::Player(player.number), Place::Controls(player.number));
        // Nothing that is hidden keeps it.
        if self.has == Some(controls) && !player.shows_controls {
            self.has = Some(page);
        }
        if self.is_layer_open {
            return;
        }
        match player.wants {
            Some(wanted) if wanted == page && player.is_there => {}
            Some(_) if player.is_there && player.shows_controls && player.lets_controls => {}
            _ => return,
        }
        self.has = player.wants.take();
    }
}
