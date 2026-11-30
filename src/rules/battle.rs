//! The battle state machine: zones, actions, validation and resolution.
//!
//! A battle is fully described by [`BattleState`]. The only way to change it
//! is [`BattleState::apply`], which validates an [`Action`] for the player
//! whose decision it currently is ([`BattleState::actor`]) and returns the
//! [`Event`]s that happened, in order. The presentation layer reads the state
//! to lay cards out and uses the events purely for "juice" (shakes, popups).

use std::fmt;

use rand::{SeedableRng, rngs::StdRng, seq::SliceRandom};

use super::{
    card::{
        AttackEffect, CardId, PITCH_VALUE, RESISTANCE_REDUCTION, Stage, Targeting, TrainerClass,
        TrainerEffect,
    },
    element::{Element, can_pay},
};

/// Index of a player in [`BattleState::players`]. The human is always `0`.
pub type PlayerIdx = usize;

/// The human player's index.
pub const HUMAN: PlayerIdx = 0;
/// The AI opponent's index.
pub const OPPONENT: PlayerIdx = 1;

/// Cards drawn during cleanup at the end of each turn (and at setup).
pub const HAND_SIZE: usize = 5;
/// Maximum number of benched creatures.
pub const BENCH_SIZE: usize = 3;
/// Resolve the human starts each battle with. Reaching zero loses.
/// Opponents' resolve is set per encounter.
pub const STARTING_RESOLVE: u32 = 5;
/// Face-up slots in the shared market row.
pub const MARKET_SIZE: usize = 5;
/// Safety valve: after this many turns the player with more resolve wins.
pub const MAX_TURNS: u32 = 80;

/// The other player.
pub fn opponent_of(p: PlayerIdx) -> PlayerIdx {
    1 - p
}

/// A unique physical card within one battle. Stable for the whole battle, so
/// the presentation layer can map each one to a single entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CardUid(pub u32);

/// A position on a player's side of the board that holds a creature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Slot {
    Active,
    Bench(usize),
}

/// A creature in play, along with everything attached to it.
#[derive(Debug, Clone)]
pub struct InPlay {
    /// Evolution stack, bottom (basic) first. The last card is the creature's
    /// current form.
    pub stack: Vec<CardUid>,
    /// Attached energy cards, in attachment order.
    pub energy: Vec<CardUid>,
    /// Damage taken. Knocked out once `damage >= hp`.
    pub damage: u32,
    /// The turn this creature entered play or last evolved. Creatures can't
    /// evolve on the same turn.
    pub entered_turn: u32,
}

impl InPlay {
    fn new(card: CardUid, turn: u32) -> Self {
        Self {
            stack: vec![card],
            energy: Vec::new(),
            damage: 0,
            entered_turn: turn,
        }
    }

    /// The creature's current (topmost) card.
    pub fn top(&self) -> CardUid {
        *self
            .stack
            .last()
            .expect("an in-play creature always has a card")
    }

    /// Every card that belongs to this creature (stack and energy).
    pub fn all_cards(&self) -> impl Iterator<Item = CardUid> + '_ {
        self.stack.iter().chain(self.energy.iter()).copied()
    }
}

/// Everything one player owns during a battle.
#[derive(Debug, Clone)]
pub struct PlayerState {
    pub name: String,
    /// Draw pile. The *last* element is the top card.
    pub deck: Vec<CardUid>,
    pub hand: Vec<CardUid>,
    pub discard: Vec<CardUid>,
    /// Trainers played and cards pitched this turn. They stay "on the table"
    /// until cleanup so they can't be reshuffled and redrawn mid-turn
    /// (which would allow infinite draw loops in thin decks).
    pub played: Vec<CardUid>,
    pub active: Option<InPlay>,
    pub bench: Vec<InPlay>,
    pub resolve: u32,
    /// Coins available to spend this turn. Reset during cleanup.
    pub coins: u32,
    /// Coins that will be added at the start of this player's next turn.
    pub banked_coins: u32,
    pub energy_attached: bool,
    pub supporter_played: bool,
    pub retreated: bool,
    /// Card designs bought from the market this battle. On victory they join
    /// the run deck.
    pub bought: Vec<CardId>,
}

impl PlayerState {
    fn new(name: String, resolve: u32) -> Self {
        Self {
            name,
            deck: Vec::new(),
            hand: Vec::new(),
            discard: Vec::new(),
            played: Vec::new(),
            active: None,
            bench: Vec::new(),
            resolve,
            coins: 0,
            banked_coins: 0,
            energy_attached: false,
            supporter_played: false,
            retreated: false,
            bought: Vec::new(),
        }
    }

    pub fn slot(&self, slot: Slot) -> Option<&InPlay> {
        match slot {
            Slot::Active => self.active.as_ref(),
            Slot::Bench(i) => self.bench.get(i),
        }
    }

    fn slot_mut(&mut self, slot: Slot) -> Option<&mut InPlay> {
        match slot {
            Slot::Active => self.active.as_mut(),
            Slot::Bench(i) => self.bench.get_mut(i),
        }
    }

    /// All occupied slots, active first.
    pub fn slots(&self) -> Vec<Slot> {
        let mut out = Vec::new();
        if self.active.is_some() {
            out.push(Slot::Active);
        }
        out.extend((0..self.bench.len()).map(Slot::Bench));
        out
    }

    /// Finds the slot holding the creature whose stack or energy includes `card`.
    pub fn slot_of(&self, card: CardUid) -> Option<Slot> {
        self.slots().into_iter().find(|&s| {
            self.slot(s)
                .is_some_and(|ip| ip.all_cards().any(|c| c == card))
        })
    }
}

/// The shared Dominion-style market.
#[derive(Debug, Clone)]
pub struct Market {
    pub row: [Option<CardUid>; MARKET_SIZE],
    /// Refill pile. The last element is the top card.
    pub deck: Vec<CardUid>,
}

/// A decision that must be made before anything else can happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    /// This player's active creature was knocked out and they must promote a
    /// benched creature.
    Promote(PlayerIdx),
}

/// Something the acting player can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Put a basic creature from hand onto the bench.
    PlayBasic {
        card: CardUid,
    },
    /// Evolve a creature in play with a stage-1 card from hand.
    Evolve {
        card: CardUid,
        target: Slot,
    },
    /// Attach an energy card from hand (once per turn).
    AttachEnergy {
        card: CardUid,
        target: Slot,
    },
    /// Play a trainer card from hand.
    PlayTrainer {
        card: CardUid,
        target: Option<Slot>,
    },
    /// Discard a card from hand for [`PITCH_VALUE`] coins.
    Pitch {
        card: CardUid,
    },
    /// Buy the card in a market slot into your discard pile.
    Buy {
        slot: usize,
    },
    /// Swap the active creature with a benched one, discarding energy equal
    /// to the active creature's retreat cost.
    Retreat {
        bench: usize,
    },
    /// Use one of the active creature's attacks. Ends the turn.
    Attack {
        index: usize,
    },
    /// Replace a knocked-out active creature (only while pending).
    Promote {
        bench: usize,
    },
    EndTurn,
}

/// Something that happened while resolving an action.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    TurnStarted {
        player: PlayerIdx,
        turn: u32,
    },
    Drew {
        player: PlayerIdx,
        card: CardUid,
    },
    Shuffled {
        player: PlayerIdx,
    },
    Played {
        player: PlayerIdx,
        card: CardUid,
    },
    Evolved {
        player: PlayerIdx,
        card: CardUid,
    },
    Attached {
        player: PlayerIdx,
        card: CardUid,
        target: CardUid,
    },
    Pitched {
        player: PlayerIdx,
        card: CardUid,
    },
    CoinsGained {
        player: PlayerIdx,
        amount: u32,
    },
    Bought {
        player: PlayerIdx,
        card: CardUid,
    },
    /// `card` became the active creature (retreat, switch or promote).
    NewActive {
        player: PlayerIdx,
        card: CardUid,
    },
    Attacked {
        player: PlayerIdx,
        attacker: CardUid,
        attack: &'static str,
    },
    Damaged {
        card: CardUid,
        amount: u32,
        weak: bool,
        resisted: bool,
    },
    Healed {
        card: CardUid,
        amount: u32,
    },
    EnergyDiscarded {
        card: CardUid,
    },
    KnockedOut {
        player: PlayerIdx,
        card: CardUid,
        resolve_lost: u32,
    },
    GameOver {
        winner: PlayerIdx,
    },
}

/// Why an action was rejected. The message is shown to the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleError(pub &'static str);

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for RuleError {}

type RuleResult<T = ()> = Result<T, RuleError>;

/// A complete battle between [`HUMAN`] and [`OPPONENT`].
#[derive(Debug, Clone)]
pub struct BattleState {
    pub players: [PlayerState; 2],
    pub market: Market,
    /// Global turn counter, starting at 1. The human takes odd turns.
    pub turn: u32,
    /// Whose turn it is.
    pub current: PlayerIdx,
    pub pending: Option<Pending>,
    pub winner: Option<PlayerIdx>,
    /// Card design for each [`CardUid`], indexed by `uid.0`.
    cards: Vec<CardId>,
    rng: StdRng,
    /// Human-readable history.
    pub log: Vec<String>,
}

/// Input describing one side of a battle.
pub struct Combatant {
    pub name: String,
    pub deck: Vec<CardId>,
    pub resolve: u32,
}

impl BattleState {
    /// Sets up a battle. Each player shuffles, reveals cards from the top of
    /// their deck until a basic creature is found and makes it their active
    /// creature (no mulligans), then draws [`HAND_SIZE`] cards.
    pub fn new(
        human: Combatant,
        opponent: Combatant,
        market_pool: Vec<CardId>,
        seed: u64,
    ) -> (Self, Vec<Event>) {
        let mut state = BattleState {
            players: [
                PlayerState::new(human.name.clone(), human.resolve),
                PlayerState::new(opponent.name.clone(), opponent.resolve),
            ],
            market: Market {
                row: [None; MARKET_SIZE],
                deck: Vec::new(),
            },
            turn: 1,
            current: HUMAN,
            pending: None,
            winner: None,
            cards: Vec::new(),
            rng: StdRng::seed_from_u64(seed),
            log: Vec::new(),
        };
        let mut events = Vec::new();

        for (p, combatant) in [human, opponent].into_iter().enumerate() {
            let mut deck: Vec<CardUid> = combatant.deck.iter().map(|&id| state.mint(id)).collect();
            deck.shuffle(&mut state.rng);
            // Guaranteed opener: the first basic creature found (from the top)
            // becomes the active creature.
            if let Some(pos) = deck.iter().rposition(|&c| state.is_basic(c)) {
                let card = deck.remove(pos);
                state.players[p].active = Some(InPlay::new(card, 0));
                events.push(Event::NewActive { player: p, card });
            }
            state.players[p].deck = deck;
        }

        let mut market: Vec<CardUid> = market_pool.iter().map(|&id| state.mint(id)).collect();
        market.shuffle(&mut state.rng);
        state.market.deck = market;
        for slot in 0..MARKET_SIZE {
            state.market.row[slot] = state.market.deck.pop();
        }

        for p in [HUMAN, OPPONENT] {
            state.draw(p, HAND_SIZE, &mut events);
        }
        state.log("The battle begins!".to_string());
        events.push(Event::TurnStarted {
            player: HUMAN,
            turn: 1,
        });
        (state, events)
    }

    fn mint(&mut self, id: CardId) -> CardUid {
        let uid = CardUid(self.cards.len() as u32);
        self.cards.push(id);
        uid
    }

    /// The design of a physical card.
    pub fn card(&self, uid: CardUid) -> CardId {
        self.cards[uid.0 as usize]
    }

    /// Every card uid in this battle.
    pub fn all_cards(&self) -> impl Iterator<Item = CardUid> + use<> {
        (0..self.cards.len() as u32).map(CardUid)
    }

    fn name(&self, uid: CardUid) -> &'static str {
        self.card(uid).def().name
    }

    fn is_basic(&self, uid: CardUid) -> bool {
        self.card(uid)
            .def()
            .creature()
            .is_some_and(|c| c.stage == Stage::Basic)
    }

    fn log(&mut self, line: String) {
        self.log.push(line);
    }

    /// The player who must make the next decision, if the battle isn't over.
    pub fn actor(&self) -> Option<PlayerIdx> {
        if self.winner.is_some() {
            return None;
        }
        match self.pending {
            Some(Pending::Promote(p)) => Some(p),
            None => Some(self.current),
        }
    }

    /// Hit points remaining for the creature in `slot`.
    pub fn hp_left(&self, p: PlayerIdx, slot: Slot) -> Option<u32> {
        let ip = self.players[p].slot(slot)?;
        let hp = self.card(ip.top()).def().creature()?.hp;
        Some(hp.saturating_sub(ip.damage))
    }

    /// The elements of energy attached to the creature in `slot`.
    pub fn energy_elements(&self, p: PlayerIdx, slot: Slot) -> Vec<Element> {
        self.players[p]
            .slot(slot)
            .map(|ip| {
                ip.energy
                    .iter()
                    .filter_map(|&e| self.card(e).def().energy())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Whether the active creature of `p` could pay for attack `index`
    /// (ignores whose turn it is).
    pub fn can_afford_attack(&self, p: PlayerIdx, index: usize) -> bool {
        let Some(active) = &self.players[p].active else {
            return false;
        };
        let Some(c) = self.card(active.top()).def().creature() else {
            return false;
        };
        c.attacks
            .get(index)
            .is_some_and(|a| can_pay(a.cost, &self.energy_elements(p, Slot::Active)))
    }

    /// Every action the current actor may legally take.
    pub fn legal_actions(&self) -> Vec<Action> {
        let Some(p) = self.actor() else {
            return Vec::new();
        };
        let me = &self.players[p];
        let mut candidates = Vec::new();
        if self.pending.is_some() {
            candidates.extend((0..me.bench.len()).map(|bench| Action::Promote { bench }));
        } else {
            let slots = me.slots();
            for &card in &me.hand {
                candidates.push(Action::PlayBasic { card });
                candidates.push(Action::Pitch { card });
                candidates.push(Action::PlayTrainer { card, target: None });
                for &target in &slots {
                    candidates.push(Action::Evolve { card, target });
                    candidates.push(Action::AttachEnergy { card, target });
                    candidates.push(Action::PlayTrainer {
                        card,
                        target: Some(target),
                    });
                }
            }
            candidates.extend((0..MARKET_SIZE).map(|slot| Action::Buy { slot }));
            candidates.extend((0..me.bench.len()).map(|bench| Action::Retreat { bench }));
            candidates.extend((0..2).map(|index| Action::Attack { index }));
            candidates.push(Action::EndTurn);
        }
        candidates
            .into_iter()
            .filter(|&a| self.validate(a).is_ok())
            .collect()
    }

    /// Checks whether the current actor may take `action`.
    pub fn validate(&self, action: Action) -> RuleResult {
        let p = self.actor().ok_or(RuleError("The battle is over."))?;
        let me = &self.players[p];
        let in_hand = |card: CardUid| -> RuleResult {
            if me.hand.contains(&card) {
                Ok(())
            } else {
                Err(RuleError("That card isn't in your hand."))
            }
        };
        let occupied = |slot: Slot| -> RuleResult<&InPlay> {
            me.slot(slot).ok_or(RuleError("There's no creature there."))
        };

        if self.pending.is_some() && !matches!(action, Action::Promote { .. }) {
            return Err(RuleError("Choose a benched creature to become active."));
        }

        match action {
            Action::PlayBasic { card } => {
                in_hand(card)?;
                if !self.is_basic(card) {
                    return Err(RuleError("Only basic creatures can be put on the bench."));
                }
                if me.bench.len() >= BENCH_SIZE {
                    return Err(RuleError("Your bench is full."));
                }
            }
            Action::Evolve { card, target } => {
                in_hand(card)?;
                let Some(Stage::Stage1(from)) = self.card(card).def().creature().map(|c| c.stage)
                else {
                    return Err(RuleError("That isn't an evolution card."));
                };
                let ip = occupied(target)?;
                if self.card(ip.top()) != from {
                    return Err(RuleError("It doesn't evolve from that creature."));
                }
                if ip.entered_turn == self.turn {
                    return Err(RuleError(
                        "Creatures can't evolve the turn they enter play.",
                    ));
                }
            }
            Action::AttachEnergy { card, target } => {
                in_hand(card)?;
                if self.card(card).def().energy().is_none() {
                    return Err(RuleError("That isn't an energy card."));
                }
                if me.energy_attached {
                    return Err(RuleError("You've already attached energy this turn."));
                }
                occupied(target)?;
            }
            Action::PlayTrainer { card, target } => {
                in_hand(card)?;
                let Some(trainer) = self.card(card).def().trainer() else {
                    return Err(RuleError("That isn't a trainer card."));
                };
                if trainer.class == TrainerClass::Supporter && me.supporter_played {
                    return Err(RuleError("You've already played a supporter this turn."));
                }
                let target_ip = match (trainer.targeting, target) {
                    (Targeting::None, None) => None,
                    (Targeting::OwnCreature, Some(slot)) => Some(occupied(slot)?),
                    (Targeting::OwnBench, Some(slot @ Slot::Bench(_))) => Some(occupied(slot)?),
                    (Targeting::None, Some(_)) => {
                        return Err(RuleError("That card doesn't take a target."));
                    }
                    (Targeting::OwnBench, _) => {
                        return Err(RuleError("Drop that on one of your benched creatures."));
                    }
                    (Targeting::OwnCreature, None) => {
                        return Err(RuleError("Drop that on one of your creatures."));
                    }
                };
                match trainer.effect {
                    TrainerEffect::Heal(_) if target_ip.is_some_and(|ip| ip.damage == 0) => {
                        return Err(RuleError("That creature isn't damaged."));
                    }
                    TrainerEffect::DiscardOpponentEnergy
                        if self.players[opponent_of(p)]
                            .active
                            .as_ref()
                            .is_none_or(|a| a.energy.is_empty()) =>
                    {
                        return Err(RuleError("The opponent's active has no energy."));
                    }
                    TrainerEffect::RecoverEnergy(_)
                        if !me
                            .discard
                            .iter()
                            .any(|&c| self.card(c).def().energy().is_some()) =>
                    {
                        return Err(RuleError("There's no energy in your discard pile."));
                    }
                    _ => {}
                }
            }
            Action::Pitch { card } => in_hand(card)?,
            Action::Buy { slot } => {
                let card = self
                    .market
                    .row
                    .get(slot)
                    .copied()
                    .flatten()
                    .ok_or(RuleError("That market slot is empty."))?;
                if me.coins < self.card(card).def().cost {
                    return Err(RuleError("Not enough coins. Pitch cards to earn more."));
                }
            }
            Action::Retreat { bench } => {
                occupied(Slot::Bench(bench))?;
                if me.retreated {
                    return Err(RuleError("You can only retreat once per turn."));
                }
                let active = occupied(Slot::Active)?;
                let retreat = self
                    .card(active.top())
                    .def()
                    .creature()
                    .map_or(0, |c| c.retreat);
                if (active.energy.len() as u32) < retreat {
                    return Err(RuleError("Not enough energy attached to retreat."));
                }
            }
            Action::Attack { index } => {
                if self.turn == 1 {
                    return Err(RuleError("The first player can't attack on turn 1."));
                }
                let active = occupied(Slot::Active)?;
                let c = self
                    .card(active.top())
                    .def()
                    .creature()
                    .ok_or(RuleError("Not a creature."))?;
                if index >= c.attacks.len() {
                    return Err(RuleError("No such attack."));
                }
                if !self.can_afford_attack(p, index) {
                    return Err(RuleError("Not enough energy for that attack."));
                }
            }
            Action::Promote { bench } => {
                if self.pending != Some(Pending::Promote(p)) {
                    return Err(RuleError("Nothing to promote right now."));
                }
                occupied(Slot::Bench(bench))?;
            }
            Action::EndTurn => {}
        }
        Ok(())
    }

    /// Validates and resolves `action` for the current actor.
    pub fn apply(&mut self, action: Action) -> RuleResult<Vec<Event>> {
        self.validate(action)?;
        let p = self.actor().expect("validated");
        let mut ev = Vec::new();

        match action {
            Action::PlayBasic { card } => {
                self.take_from_hand(p, card);
                let turn = self.turn;
                self.players[p].bench.push(InPlay::new(card, turn));
                self.log(format!(
                    "{} benched {}.",
                    self.players[p].name,
                    self.name(card)
                ));
                ev.push(Event::Played { player: p, card });
            }
            Action::Evolve { card, target } => {
                self.take_from_hand(p, card);
                let turn = self.turn;
                let ip = self.players[p].slot_mut(target).expect("validated");
                let from = ip.top();
                ip.stack.push(card);
                ip.entered_turn = turn;
                self.log(format!(
                    "{} evolved {} into {}!",
                    self.players[p].name,
                    self.name(from),
                    self.name(card)
                ));
                ev.push(Event::Evolved { player: p, card });
            }
            Action::AttachEnergy { card, target } => {
                self.take_from_hand(p, card);
                let me = &mut self.players[p];
                me.energy_attached = true;
                let ip = me.slot_mut(target).expect("validated");
                ip.energy.push(card);
                let top = ip.top();
                self.log(format!(
                    "{} attached {} to {}.",
                    self.players[p].name,
                    self.name(card),
                    self.name(top)
                ));
                ev.push(Event::Attached {
                    player: p,
                    card,
                    target: top,
                });
            }
            Action::PlayTrainer { card, target } => {
                self.take_from_hand(p, card);
                let trainer = self.card(card).def().trainer().expect("validated");
                if trainer.class == TrainerClass::Supporter {
                    self.players[p].supporter_played = true;
                }
                self.log(format!(
                    "{} played {}.",
                    self.players[p].name,
                    self.name(card)
                ));
                ev.push(Event::Played { player: p, card });
                self.players[p].played.push(card);
                self.resolve_trainer(p, trainer.effect, target, &mut ev);
            }
            Action::Pitch { card } => {
                self.take_from_hand(p, card);
                let me = &mut self.players[p];
                me.played.push(card);
                me.coins += PITCH_VALUE;
                ev.push(Event::Pitched { player: p, card });
                ev.push(Event::CoinsGained {
                    player: p,
                    amount: PITCH_VALUE,
                });
            }
            Action::Buy { slot } => {
                let card = self.market.row[slot].take().expect("validated");
                let id = self.card(card);
                self.market.row[slot] = self.market.deck.pop();
                let me = &mut self.players[p];
                me.coins -= id.def().cost;
                me.discard.push(card);
                me.bought.push(id);
                self.log(format!(
                    "{} bought {}.",
                    self.players[p].name,
                    id.def().name
                ));
                ev.push(Event::Bought { player: p, card });
            }
            Action::Retreat { bench } => {
                let retreat = {
                    let active = self.players[p].active.as_ref().expect("validated");
                    self.card(active.top())
                        .def()
                        .creature()
                        .map_or(0, |c| c.retreat)
                };
                let me = &mut self.players[p];
                me.retreated = true;
                let active = me.active.as_mut().expect("validated");
                for _ in 0..retreat {
                    let e = active.energy.pop().expect("validated");
                    me.discard.push(e);
                    ev.push(Event::EnergyDiscarded { card: e });
                }
                let card = self.swap_active(p, bench);
                self.log(format!(
                    "{} retreated into {}.",
                    self.players[p].name,
                    self.name(card)
                ));
                ev.push(Event::NewActive { player: p, card });
            }
            Action::Attack { index } => {
                self.resolve_attack(p, index, &mut ev);
                if self.winner.is_none() {
                    self.end_turn(&mut ev);
                }
            }
            Action::Promote { bench } => {
                let me = &mut self.players[p];
                let ip = me.bench.remove(bench);
                let card = ip.top();
                me.active = Some(ip);
                self.pending = None;
                self.log(format!(
                    "{} sent out {}.",
                    self.players[p].name,
                    self.name(card)
                ));
                ev.push(Event::NewActive { player: p, card });
            }
            Action::EndTurn => self.end_turn(&mut ev),
        }
        Ok(ev)
    }

    fn take_from_hand(&mut self, p: PlayerIdx, card: CardUid) {
        let hand = &mut self.players[p].hand;
        let i = hand.iter().position(|&c| c == card).expect("validated");
        hand.remove(i);
    }

    fn swap_active(&mut self, p: PlayerIdx, bench: usize) -> CardUid {
        let me = &mut self.players[p];
        let active = me.active.as_mut().expect("validated");
        std::mem::swap(active, &mut me.bench[bench]);
        active.top()
    }

    fn draw(&mut self, p: PlayerIdx, n: usize, ev: &mut Vec<Event>) {
        for _ in 0..n {
            if self.players[p].deck.is_empty() {
                if self.players[p].discard.is_empty() {
                    return;
                }
                let me = &mut self.players[p];
                me.deck.append(&mut me.discard);
                me.deck.shuffle(&mut self.rng);
                ev.push(Event::Shuffled { player: p });
            }
            let card = self.players[p].deck.pop().expect("deck was refilled");
            self.players[p].hand.push(card);
            ev.push(Event::Drew { player: p, card });
        }
    }

    fn resolve_trainer(
        &mut self,
        p: PlayerIdx,
        effect: TrainerEffect,
        target: Option<Slot>,
        ev: &mut Vec<Event>,
    ) {
        match effect {
            TrainerEffect::Heal(n) => {
                let ip = self.players[p]
                    .slot_mut(target.expect("validated"))
                    .expect("validated");
                let healed = ip.damage.min(n);
                ip.damage -= healed;
                ev.push(Event::Healed {
                    card: ip.top(),
                    amount: healed,
                });
            }
            TrainerEffect::Draw(n) => self.draw(p, n as usize, ev),
            TrainerEffect::GainCoins(n) => {
                self.players[p].coins += n;
                ev.push(Event::CoinsGained {
                    player: p,
                    amount: n,
                });
            }
            TrainerEffect::CoinsAndDraw(c, d) => {
                self.players[p].coins += c;
                ev.push(Event::CoinsGained {
                    player: p,
                    amount: c,
                });
                self.draw(p, d as usize, ev);
            }
            TrainerEffect::SwitchActive => {
                let Some(Slot::Bench(i)) = target else {
                    unreachable!("validated")
                };
                let card = self.swap_active(p, i);
                ev.push(Event::NewActive { player: p, card });
            }
            TrainerEffect::DiscardOpponentEnergy => {
                let opp = &mut self.players[opponent_of(p)];
                let active = opp.active.as_mut().expect("validated");
                let e = active.energy.pop().expect("validated");
                opp.discard.push(e);
                ev.push(Event::EnergyDiscarded { card: e });
            }
            TrainerEffect::RecoverEnergy(n) => {
                let slot = target.expect("validated");
                for _ in 0..n {
                    let Some(i) = self.players[p]
                        .discard
                        .iter()
                        .rposition(|&c| self.card(c).def().energy().is_some())
                    else {
                        break;
                    };
                    let me = &mut self.players[p];
                    let e = me.discard.remove(i);
                    let ip = me.slot_mut(slot).expect("validated");
                    ip.energy.push(e);
                    ev.push(Event::Attached {
                        player: p,
                        card: e,
                        target: ip.top(),
                    });
                }
            }
        }
    }

    /// Damage dealt by `attacker_element` to a defender, before effects.
    pub fn compute_damage(
        base: u32,
        attacker_element: Element,
        defender: Option<&super::card::CreatureDef>,
    ) -> (u32, bool, bool) {
        let Some(def) = defender else {
            return (base, false, false);
        };
        if base == 0 {
            return (0, false, false);
        }
        let mut dmg = base;
        let weak = def.weakness == Some(attacker_element);
        let resisted = def.resistance == Some(attacker_element);
        if weak {
            dmg *= 2;
        }
        if resisted {
            dmg = dmg.saturating_sub(RESISTANCE_REDUCTION);
        }
        (dmg, weak, resisted)
    }

    fn resolve_attack(&mut self, p: PlayerIdx, index: usize, ev: &mut Vec<Event>) {
        let o = opponent_of(p);
        let attacker = self.players[p].active.as_ref().expect("validated").top();
        let creature = self.card(attacker).def().creature().expect("validated");
        let attack = &creature.attacks[index];
        self.log(format!(
            "{}'s {} used {}!",
            self.players[p].name,
            self.name(attacker),
            attack.name
        ));
        ev.push(Event::Attacked {
            player: p,
            attacker,
            attack: attack.name,
        });

        if let Some(def_ip) = self.players[o].active.as_ref() {
            let defender = def_ip.top();
            let (dmg, weak, resisted) = Self::compute_damage(
                attack.damage,
                creature.element,
                self.card(defender).def().creature(),
            );
            if dmg > 0 || attack.damage > 0 {
                self.players[o].active.as_mut().expect("checked").damage += dmg;
                let mut line = format!("{} took {dmg} damage", self.name(defender));
                if weak {
                    line.push_str(" (weakness!)");
                }
                if resisted {
                    line.push_str(" (resisted)");
                }
                line.push('.');
                self.log(line);
                ev.push(Event::Damaged {
                    card: defender,
                    amount: dmg,
                    weak,
                    resisted,
                });
            }
        }

        match attack.effect {
            AttackEffect::None => {}
            AttackEffect::DiscardEnergy(n) => {
                let me = &mut self.players[p];
                let active = me.active.as_mut().expect("validated");
                for _ in 0..n {
                    if let Some(e) = active.energy.pop() {
                        me.discard.push(e);
                        ev.push(Event::EnergyDiscarded { card: e });
                    }
                }
            }
            AttackEffect::HealSelf(n) => {
                let active = self.players[p].active.as_mut().expect("validated");
                let healed = active.damage.min(n);
                active.damage -= healed;
                if healed > 0 {
                    ev.push(Event::Healed {
                        card: attacker,
                        amount: healed,
                    });
                }
            }
            AttackEffect::Draw(n) => self.draw(p, n as usize, ev),
            AttackEffect::GainCoins(n) => {
                self.players[p].banked_coins += n;
                self.log(format!("{} banked {n} coin(s).", self.players[p].name));
            }
            AttackEffect::BenchDamage(n) => {
                for ip in &mut self.players[o].bench {
                    ip.damage += n;
                    ev.push(Event::Damaged {
                        card: ip.top(),
                        amount: n,
                        weak: false,
                        resisted: false,
                    });
                }
            }
        }

        self.check_knockouts(o, ev);
    }

    /// Removes knocked-out creatures belonging to `owner`, charges resolve and
    /// decides the winner / pending promotion.
    fn check_knockouts(&mut self, owner: PlayerIdx, ev: &mut Vec<Event>) {
        let winner = opponent_of(owner);
        let mut active_ko = false;
        for slot in self.players[owner].slots().into_iter().rev() {
            let ip = self.players[owner].slot(slot).expect("listed");
            let def = self.card(ip.top()).def().creature().expect("creature");
            if ip.damage < def.hp {
                continue;
            }
            let value = def.knockout_value();
            let ip = match slot {
                Slot::Active => {
                    active_ko = true;
                    self.players[owner].active.take().expect("listed")
                }
                Slot::Bench(i) => self.players[owner].bench.remove(i),
            };
            let card = ip.top();
            let me = &mut self.players[owner];
            me.discard.extend(ip.all_cards());
            me.resolve = me.resolve.saturating_sub(value);
            self.log(format!(
                "{}'s {} was knocked out! (-{value} resolve)",
                self.players[owner].name,
                self.name(card)
            ));
            ev.push(Event::KnockedOut {
                player: owner,
                card,
                resolve_lost: value,
            });
        }

        let me = &self.players[owner];
        if me.resolve == 0 || (active_ko && me.bench.is_empty()) {
            self.declare_winner(winner, ev);
        } else if active_ko {
            self.pending = Some(Pending::Promote(owner));
        }
    }

    fn declare_winner(&mut self, winner: PlayerIdx, ev: &mut Vec<Event>) {
        self.winner = Some(winner);
        self.pending = None;
        self.log(format!("{} wins the battle!", self.players[winner].name));
        ev.push(Event::GameOver { winner });
    }

    /// Cleanup (discard hand, draw a fresh hand, reset per-turn limits) and
    /// pass the turn.
    fn end_turn(&mut self, ev: &mut Vec<Event>) {
        let p = self.current;
        let me = &mut self.players[p];
        let hand = std::mem::take(&mut me.hand);
        let played = std::mem::take(&mut me.played);
        me.discard.extend(played);
        me.discard.extend(hand);
        me.coins = 0;
        me.energy_attached = false;
        me.supporter_played = false;
        me.retreated = false;
        self.draw(p, HAND_SIZE, ev);

        self.current = opponent_of(p);
        self.turn += 1;
        let next = &mut self.players[self.current];
        next.coins = std::mem::take(&mut next.banked_coins);
        if next.coins > 0 {
            ev.push(Event::CoinsGained {
                player: self.current,
                amount: next.coins,
            });
        }

        if self.turn > MAX_TURNS {
            let [a, b] = &self.players;
            let winner = if a.resolve > b.resolve {
                HUMAN
            } else {
                OPPONENT
            };
            self.log("The battle dragged on too long.".to_string());
            self.declare_winner(winner, ev);
            return;
        }
        ev.push(Event::TurnStarted {
            player: self.current,
            turn: self.turn,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CardId::*;

    fn battle(human: Vec<CardId>, opp: Vec<CardId>) -> BattleState {
        BattleState::new(
            Combatant {
                name: "You".into(),
                deck: human,
                resolve: STARTING_RESOLVE,
            },
            Combatant {
                name: "Foe".into(),
                deck: opp,
                resolve: STARTING_RESOLVE,
            },
            vec![Potion; 8],
            7,
        )
        .0
    }

    fn find_in_hand(b: &BattleState, p: PlayerIdx, id: CardId) -> Option<CardUid> {
        b.players[p].hand.iter().copied().find(|&c| b.card(c) == id)
    }

    #[test]
    fn setup_places_a_basic_active_and_draws_a_hand() {
        let b = battle(
            vec![
                FireEnergy, FireEnergy, Emberkit, FireEnergy, FireEnergy, FireEnergy, Potion,
            ],
            vec![
                WaterEnergy,
                Puddlefin,
                WaterEnergy,
                WaterEnergy,
                WaterEnergy,
                WaterEnergy,
            ],
        );
        for p in [HUMAN, OPPONENT] {
            let active = b.players[p].active.as_ref().expect("active");
            assert!(b.is_basic(active.top()));
            assert_eq!(b.players[p].hand.len(), HAND_SIZE);
        }
        assert!(b.market.row.iter().all(Option::is_some));
        assert_eq!(b.actor(), Some(HUMAN));
    }

    #[test]
    fn only_one_energy_attachment_per_turn() {
        let mut b = battle(
            vec![
                Emberkit, FireEnergy, FireEnergy, FireEnergy, FireEnergy, FireEnergy,
            ],
            vec![Puddlefin; 6],
        );
        let hand = b.players[HUMAN].hand.clone();
        b.apply(Action::AttachEnergy {
            card: hand[0],
            target: Slot::Active,
        })
        .unwrap();
        let err = b
            .apply(Action::AttachEnergy {
                card: hand[1],
                target: Slot::Active,
            })
            .unwrap_err();
        assert_eq!(err.0, "You've already attached energy this turn.");
    }

    #[test]
    fn pitching_funds_purchases_into_discard() {
        let mut b = battle(
            vec![
                Emberkit, FireEnergy, FireEnergy, FireEnergy, FireEnergy, FireEnergy,
            ],
            vec![Puddlefin; 6],
        );
        assert!(b.validate(Action::Buy { slot: 0 }).is_err());
        let hand = b.players[HUMAN].hand.clone();
        b.apply(Action::Pitch { card: hand[0] }).unwrap();
        b.apply(Action::Pitch { card: hand[1] }).unwrap();
        assert_eq!(b.players[HUMAN].coins, 2);
        let bought = b.market.row[0].unwrap();
        b.apply(Action::Buy { slot: 0 }).unwrap();
        assert_eq!(b.players[HUMAN].coins, 0);
        assert_eq!(b.players[HUMAN].discard.last(), Some(&bought));
        assert_eq!(b.players[HUMAN].bought, vec![Potion]);
        assert!(b.market.row[0].is_some(), "market refills");
    }

    #[test]
    fn cleanup_discards_hand_and_draws_five() {
        let mut b = battle(vec![Emberkit; 12], vec![Puddlefin; 12]);
        let old_hand = b.players[HUMAN].hand.clone();
        b.apply(Action::EndTurn).unwrap();
        assert_eq!(b.players[HUMAN].hand.len(), HAND_SIZE);
        assert!(
            old_hand
                .iter()
                .all(|c| b.players[HUMAN].discard.contains(c))
        );
        assert_eq!(b.current, OPPONENT);
        assert_eq!(b.turn, 2);
    }

    #[test]
    fn deck_reshuffles_discard_when_empty() {
        // 6 cards: 1 active, 5 in hand, 0 in deck.
        let mut b = battle(vec![Emberkit; 6], vec![Puddlefin; 12]);
        assert!(b.players[HUMAN].deck.is_empty());
        b.apply(Action::EndTurn).unwrap();
        assert_eq!(b.players[HUMAN].hand.len(), HAND_SIZE);
    }

    #[test]
    fn weakness_doubles_and_resistance_subtracts() {
        let ember = Emberkit.def().creature().unwrap();
        let sprout = Sproutling.def().creature().unwrap();
        assert_eq!(
            BattleState::compute_damage(30, Element::Water, Some(ember)),
            (60, true, false)
        );
        assert_eq!(
            BattleState::compute_damage(30, Element::Water, Some(sprout)),
            (10, false, true)
        );
        assert_eq!(
            BattleState::compute_damage(0, Element::Water, Some(ember)),
            (0, false, false)
        );
    }

    #[test]
    fn first_player_cannot_attack_turn_one() {
        let mut b = battle(
            vec![
                Emberkit, FireEnergy, FireEnergy, FireEnergy, FireEnergy, FireEnergy,
            ],
            vec![Puddlefin; 6],
        );
        let e = b.players[HUMAN].hand[0];
        b.apply(Action::AttachEnergy {
            card: e,
            target: Slot::Active,
        })
        .unwrap();
        assert!(b.validate(Action::Attack { index: 0 }).is_err());
    }

    #[test]
    fn knockout_costs_resolve_and_forces_promotion() {
        let mut b = battle(
            vec![
                Puddlefin,
                WaterEnergy,
                WaterEnergy,
                WaterEnergy,
                WaterEnergy,
                WaterEnergy,
            ],
            vec![
                Emberkit, Emberkit, Emberkit, Emberkit, Emberkit, Emberkit, Emberkit,
            ],
        );
        // Opponent benches a backup, then we pass turns while setting up.
        b.apply(Action::EndTurn).unwrap();
        let backup = find_in_hand(&b, OPPONENT, Emberkit).unwrap();
        b.apply(Action::PlayBasic { card: backup }).unwrap();
        b.apply(Action::EndTurn).unwrap();
        // Pre-damage the opponent's active so one hit finishes it.
        b.players[OPPONENT].active.as_mut().unwrap().damage = 50;
        let e = find_in_hand(&b, HUMAN, WaterEnergy).unwrap();
        b.apply(Action::AttachEnergy {
            card: e,
            target: Slot::Active,
        })
        .unwrap();
        let events = b.apply(Action::Attack { index: 0 }).unwrap();
        assert!(events.iter().any(|e| matches!(
            e,
            Event::Damaged {
                amount: 40,
                weak: true,
                ..
            }
        )));
        assert!(events.iter().any(|e| matches!(
            e,
            Event::KnockedOut {
                player: OPPONENT,
                ..
            }
        )));
        assert_eq!(b.players[OPPONENT].resolve, STARTING_RESOLVE - 1);
        assert_eq!(b.pending, Some(Pending::Promote(OPPONENT)));
        assert_eq!(b.legal_actions(), vec![Action::Promote { bench: 0 }]);
        b.apply(Action::Promote { bench: 0 }).unwrap();
        assert!(b.players[OPPONENT].active.is_some());
        assert_eq!(b.actor(), Some(OPPONENT));
    }

    #[test]
    fn knocking_out_the_last_creature_wins() {
        let mut b = battle(
            vec![
                Puddlefin,
                WaterEnergy,
                WaterEnergy,
                WaterEnergy,
                WaterEnergy,
                WaterEnergy,
            ],
            vec![Emberkit; 6],
        );
        b.apply(Action::EndTurn).unwrap();
        // Opponent's hand is all Emberkit but we don't bench any.
        b.apply(Action::EndTurn).unwrap();
        b.players[OPPONENT].active.as_mut().unwrap().damage = 50;
        let e = find_in_hand(&b, HUMAN, WaterEnergy).unwrap();
        b.apply(Action::AttachEnergy {
            card: e,
            target: Slot::Active,
        })
        .unwrap();
        b.apply(Action::Attack { index: 0 }).unwrap();
        assert_eq!(b.winner, Some(HUMAN));
        assert!(b.legal_actions().is_empty());
    }

    #[test]
    fn evolution_requires_a_turn_in_play() {
        let mut b = battle(
            vec![
                Emberkit, Emberkit, Blazefang, Blazefang, Blazefang, Blazefang, Blazefang,
            ],
            vec![Puddlefin; 6],
        );
        let basic = find_in_hand(&b, HUMAN, Emberkit);
        let evo = find_in_hand(&b, HUMAN, Blazefang).unwrap();
        // The setup active entered on turn 0, so it can evolve now.
        b.apply(Action::Evolve {
            card: evo,
            target: Slot::Active,
        })
        .unwrap();
        if let Some(basic) = basic {
            b.apply(Action::PlayBasic { card: basic }).unwrap();
            let evo2 = find_in_hand(&b, HUMAN, Blazefang).unwrap();
            assert!(
                b.validate(Action::Evolve {
                    card: evo2,
                    target: Slot::Bench(0)
                })
                .is_err()
            );
        }
    }
}
