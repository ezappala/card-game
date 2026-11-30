//! The battle state machine: zones, actions, validation and resolution.
//!
//! A battle is fully described by [`BattleState`]. The only way to change it
//! is [`BattleState::apply`], which validates an [`Action`] for the player
//! whose decision it currently is ([`BattleState::actor`]) and returns the
//! [`Event`]s that happened, in order. The presentation layer reads the state
//! to lay cards out and uses the events purely for "juice" (shakes, popups).

use std::fmt;

use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};

use super::{
    card::{
        AttackEffect, CardId, CreatureDef, RESISTANCE_REDUCTION, Targeting, TrainerClass,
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

/// Cards in each player's opening hand.
pub const HAND_SIZE: usize = 7;
/// Maximum number of benched creatures.
pub const BENCH_SIZE: usize = 3;
/// Resolve the human starts each battle with. Reaching zero loses.
/// Opponents' resolve is set per encounter.
pub const STARTING_RESOLVE: u32 = 5;
/// Damage a poisoned creature takes at the end of its owner's turn.
pub const POISON_DAMAGE: u32 = 20;
/// Safety valve: after this many turns the player with more resolve wins.
pub const MAX_TURNS: u32 = 80;

/// The other player.
pub fn opponent_of(p: PlayerIdx) -> PlayerIdx {
    1 - p
}

/// "Your" for the human ("You"), otherwise "Name's", for the log.
fn possessive(name: &str) -> String {
    if name == "You" {
        "Your".to_string()
    } else {
        format!("{name}'s")
    }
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

/// A special condition on an active creature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Takes [`POISON_DAMAGE`] at the end of its owner's turn.
    Poisoned,
    /// Can't attack during its owner's next turn.
    Stunned,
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
    pub poisoned: bool,
    pub stunned: bool,
}

impl InPlay {
    fn new(card: CardUid, turn: u32) -> Self {
        Self {
            stack: vec![card],
            energy: Vec::new(),
            damage: 0,
            entered_turn: turn,
            poisoned: false,
            stunned: false,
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

    /// Removes all special conditions.
    fn clear_status(&mut self) {
        self.poisoned = false;
        self.stunned = false;
    }

    /// Active special conditions, for display.
    pub fn statuses(&self) -> Vec<Status> {
        let mut out = Vec::new();
        if self.poisoned {
            out.push(Status::Poisoned);
        }
        if self.stunned {
            out.push(Status::Stunned);
        }
        out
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
    /// Trainers played this turn. They sit on the table until the end of the
    /// turn so both players can see what happened, then go to the discard.
    pub played: Vec<CardUid>,
    pub active: Option<InPlay>,
    pub bench: Vec<InPlay>,
    pub resolve: u32,
    pub energy_attached: bool,
    pub supporter_played: bool,
    pub retreated: bool,
    /// Extra damage to the opponent's active this turn (Battle Cry).
    pub damage_bonus: u32,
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
            energy_attached: false,
            supporter_played: false,
            retreated: false,
            damage_bonus: 0,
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
    /// Evolve a creature in play with an evolution card from hand.
    Evolve {
        card: CardUid,
        target: Slot,
    },
    /// Attach an energy card from hand (once per turn).
    AttachEnergy {
        card: CardUid,
        target: Slot,
    },
    /// Play a trainer card from hand. For [`Targeting::OpponentBench`]
    /// trainers the slot is on the opponent's side.
    PlayTrainer {
        card: CardUid,
        target: Option<Slot>,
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

/// How a battle was decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinReason {
    /// The loser's resolve reached zero.
    Resolve,
    /// The loser's active was knocked out with nothing on the bench.
    NoCreatures,
    /// The loser had to draw from an empty deck.
    DeckOut,
    /// [`MAX_TURNS`] passed.
    TurnLimit,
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
    /// A creature was put into play or a trainer was played.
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
    /// A card was taken from the deck into the hand by a search effect.
    Searched {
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
    StatusApplied {
        card: CardUid,
        status: Status,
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
        reason: WinReason,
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

/// The result of an attack against the current defender, before it happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamagePreview {
    pub damage: u32,
    pub weak: bool,
    pub resisted: bool,
}

/// A complete battle between [`HUMAN`] and [`OPPONENT`].
#[derive(Debug, Clone)]
pub struct BattleState {
    pub players: [PlayerState; 2],
    /// Global turn counter, starting at 1.
    pub turn: u32,
    /// Who took turn 1.
    pub first: PlayerIdx,
    /// Whose turn it is.
    pub current: PlayerIdx,
    /// Decisions to make before play continues, oldest first.
    pub pending: Vec<Pending>,
    pub winner: Option<PlayerIdx>,
    pub win_reason: Option<WinReason>,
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
    /// Sets up a battle with a random first player. See [`Self::with_first`].
    pub fn new(human: Combatant, opponent: Combatant, seed: u64) -> (Self, Vec<Event>) {
        let first = if StdRng::seed_from_u64(seed ^ 0x5eed).random_bool(0.5) {
            HUMAN
        } else {
            OPPONENT
        };
        Self::with_first(human, opponent, seed, first)
    }

    /// Sets up a battle. Each player shuffles, reveals cards from the top of
    /// their deck until a basic creature is found and makes it their active
    /// creature (no mulligans), then draws [`HAND_SIZE`] cards. `first` then
    /// starts turn 1 by drawing a card.
    pub fn with_first(
        human: Combatant,
        opponent: Combatant,
        seed: u64,
        first: PlayerIdx,
    ) -> (Self, Vec<Event>) {
        let mut state = BattleState {
            players: [
                PlayerState::new(human.name.clone(), human.resolve),
                PlayerState::new(opponent.name.clone(), opponent.resolve),
            ],
            turn: 1,
            first,
            current: first,
            pending: Vec::new(),
            winner: None,
            win_reason: None,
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

        for p in [HUMAN, OPPONENT] {
            state.draw(p, HAND_SIZE, &mut events);
        }
        state.log(format!(
            "The battle begins! {} goes first.",
            state.players[first].name
        ));
        state.start_turn(&mut events);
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
        self.card(uid).def().is_basic()
    }

    fn creature(&self, uid: CardUid) -> Option<&'static CreatureDef> {
        self.card(uid).def().creature()
    }

    fn log(&mut self, line: String) {
        self.log.push(line);
    }

    /// The player who must make the next decision, if the battle isn't over.
    pub fn actor(&self) -> Option<PlayerIdx> {
        if self.winner.is_some() {
            return None;
        }
        match self.pending.first() {
            Some(Pending::Promote(p)) => Some(*p),
            None => Some(self.current),
        }
    }

    /// The player who must promote a benched creature right now, if any.
    pub fn promoting(&self) -> Option<PlayerIdx> {
        if self.winner.is_some() {
            return None;
        }
        self.pending.first().map(|Pending::Promote(p)| *p)
    }

    /// Hit points remaining for the creature in `slot`.
    pub fn hp_left(&self, p: PlayerIdx, slot: Slot) -> Option<u32> {
        let ip = self.players[p].slot(slot)?;
        let hp = self.creature(ip.top())?.hp;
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
    /// (ignores whose turn it is and special conditions).
    pub fn can_afford_attack(&self, p: PlayerIdx, index: usize) -> bool {
        let Some(active) = &self.players[p].active else {
            return false;
        };
        let Some(c) = self.creature(active.top()) else {
            return false;
        };
        c.attacks
            .get(index)
            .is_some_and(|a| can_pay(a.cost, &self.energy_elements(p, Slot::Active)))
    }

    /// Damage `base` from an `attacker_element` attack would deal to a
    /// creature, after weakness (x2) and resistance (-20). Returns
    /// `(damage, weak, resisted)`.
    pub fn compute_damage(
        base: u32,
        attacker_element: Element,
        defender: Option<&CreatureDef>,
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

    /// What attack `index` of `p`'s active would do to the opponent's active
    /// right now, including every bonus. Shared by resolution, the AI and the
    /// attack buttons so they always agree.
    pub fn attack_preview(&self, p: PlayerIdx, index: usize) -> Option<DamagePreview> {
        let me = &self.players[p];
        let active = me.active.as_ref()?;
        let creature = self.creature(active.top())?;
        let attack = creature.attacks.get(index)?;
        let defender_ip = self.players[opponent_of(p)].active.as_ref();
        let mut base = attack.damage;
        match attack.effect {
            AttackEffect::PerEnergy(n) => base += n * active.energy.len() as u32,
            AttackEffect::Finisher(n) if defender_ip.is_some_and(|d| d.damage > 0) => base += n,
            _ => {}
        }
        if base > 0 {
            base += me.damage_bonus;
        }
        let defender = defender_ip.and_then(|d| self.creature(d.top()));
        let (damage, weak, resisted) = Self::compute_damage(base, creature.element, defender);
        Some(DamagePreview {
            damage,
            weak,
            resisted,
        })
    }

    /// Every action the current actor may legally take.
    pub fn legal_actions(&self) -> Vec<Action> {
        let Some(p) = self.actor() else {
            return Vec::new();
        };
        let me = &self.players[p];
        let mut candidates = Vec::new();
        if self.promoting().is_some() {
            candidates.extend((0..me.bench.len()).map(|bench| Action::Promote { bench }));
        } else {
            let slots = me.slots();
            let opp_bench = self.players[opponent_of(p)].bench.len();
            for &card in &me.hand {
                candidates.push(Action::PlayBasic { card });
                candidates.push(Action::PlayTrainer { card, target: None });
                for &target in &slots {
                    candidates.push(Action::Evolve { card, target });
                    candidates.push(Action::AttachEnergy { card, target });
                    candidates.push(Action::PlayTrainer {
                        card,
                        target: Some(target),
                    });
                }
                for i in me.bench.len()..opp_bench {
                    candidates.push(Action::PlayTrainer {
                        card,
                        target: Some(Slot::Bench(i)),
                    });
                }
            }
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
        let opp = &self.players[opponent_of(p)];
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

        if self.promoting().is_some() && !matches!(action, Action::Promote { .. }) {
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
                let Some(from) = self.creature(card).and_then(|c| c.stage.evolves_from()) else {
                    return Err(RuleError("That isn't an evolution card."));
                };
                let ip = occupied(target)?;
                if self.card(ip.top()) != from {
                    return Err(RuleError("It doesn't evolve from that creature."));
                }
                if self.turn <= 2 {
                    return Err(RuleError("Nobody can evolve on their first turn."));
                }
                if ip.entered_turn == self.turn {
                    return Err(RuleError(
                        "Creatures can't evolve the turn they enter play or evolve.",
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
                    (Targeting::OpponentBench, Some(slot @ Slot::Bench(_))) => {
                        Some(opp.slot(slot).ok_or(RuleError(
                            "Drop that on one of your opponent's benched creatures.",
                        ))?)
                    }
                    (Targeting::None, Some(_)) => {
                        return Err(RuleError("That card doesn't take a target."));
                    }
                    (Targeting::OwnBench, _) => {
                        return Err(RuleError("Drop that on one of your benched creatures."));
                    }
                    (Targeting::OpponentBench, _) => {
                        return Err(RuleError(
                            "Drop that on one of your opponent's benched creatures.",
                        ));
                    }
                    (Targeting::OwnCreature, None) => {
                        return Err(RuleError("Drop that on one of your creatures."));
                    }
                };
                self.validate_trainer(p, trainer.effect, target_ip)?;
            }
            Action::Retreat { bench } => {
                occupied(Slot::Bench(bench))?;
                if me.retreated {
                    return Err(RuleError("You can only retreat once per turn."));
                }
                let active = occupied(Slot::Active)?;
                let retreat = self.creature(active.top()).map_or(0, |c| c.retreat);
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
                    .creature(active.top())
                    .ok_or(RuleError("Not a creature."))?;
                if index >= c.attacks.len() {
                    return Err(RuleError("No such attack."));
                }
                if active.stunned {
                    return Err(RuleError("Your active creature is stunned this turn."));
                }
                if !self.can_afford_attack(p, index) {
                    return Err(RuleError("Not enough energy for that attack."));
                }
            }
            Action::Promote { bench } => {
                if self.promoting() != Some(p) {
                    return Err(RuleError("Nothing to promote right now."));
                }
                occupied(Slot::Bench(bench))?;
            }
            Action::EndTurn => {}
        }
        Ok(())
    }

    /// Effect-specific trainer checks, so cards that would do nothing can't
    /// be wasted.
    fn validate_trainer(
        &self,
        p: PlayerIdx,
        effect: TrainerEffect,
        target: Option<&InPlay>,
    ) -> RuleResult {
        let me = &self.players[p];
        let deck_has = |pred: &dyn Fn(CardId) -> bool| me.deck.iter().any(|&c| pred(self.card(c)));
        let fail = |msg| Err(RuleError(msg));
        match effect {
            TrainerEffect::Heal(_) if target.is_some_and(|ip| ip.damage == 0) => {
                fail("That creature isn't damaged.")
            }
            TrainerEffect::Cure(_)
                if target.is_some_and(|ip| ip.damage == 0 && ip.statuses().is_empty()) =>
            {
                fail("That creature is healthy.")
            }
            TrainerEffect::HealAll(_)
                if me
                    .slots()
                    .into_iter()
                    .all(|s| me.slot(s).is_none_or(|ip| ip.damage == 0)) =>
            {
                fail("None of your creatures are damaged.")
            }
            TrainerEffect::Draw(_) if me.deck.is_empty() => fail("Your deck is empty."),
            TrainerEffect::DiscardOpponentEnergy
                if self.players[opponent_of(p)]
                    .active
                    .as_ref()
                    .is_none_or(|a| a.energy.is_empty()) =>
            {
                fail("The opponent's active has no energy.")
            }
            TrainerEffect::RecoverEnergy(_)
                if !me
                    .discard
                    .iter()
                    .any(|&c| self.card(c).def().energy().is_some()) =>
            {
                fail("There's no energy in your discard pile.")
            }
            TrainerEffect::SearchBasic if !deck_has(&|id| id.def().is_basic()) => {
                fail("There are no basic creatures left in your deck.")
            }
            TrainerEffect::SearchEvolution => {
                let from = target.map(|ip| self.card(ip.top()));
                if deck_has(&|id| {
                    id.def()
                        .creature()
                        .and_then(|c| c.stage.evolves_from())
                        .is_some_and(|f| Some(f) == from)
                }) {
                    Ok(())
                } else {
                    fail("Nothing in your deck evolves from that creature.")
                }
            }
            TrainerEffect::SearchEnergy(_) if !deck_has(&|id| id.def().energy().is_some()) => {
                fail("There's no energy left in your deck.")
            }
            TrainerEffect::Revive => {
                if me.bench.len() >= BENCH_SIZE {
                    fail("Your bench is full.")
                } else if !me.discard.iter().any(|&c| self.is_basic(c)) {
                    fail("There's no basic creature in your discard pile.")
                } else {
                    Ok(())
                }
            }
            _ => Ok(()),
        }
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
                ip.clear_status();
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
            Action::Retreat { bench } => {
                let retreat = {
                    let active = self.players[p].active.as_ref().expect("validated");
                    self.creature(active.top()).map_or(0, |c| c.retreat)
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
                self.pending.remove(0);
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

    /// Swaps `p`'s active with a benched creature. The creature leaving the
    /// active spot loses its special conditions. Returns the new active.
    fn swap_active(&mut self, p: PlayerIdx, bench: usize) -> CardUid {
        let me = &mut self.players[p];
        let active = me.active.as_mut().expect("validated");
        std::mem::swap(active, &mut me.bench[bench]);
        me.bench[bench].clear_status();
        me.active.as_ref().expect("validated").top()
    }

    /// Draws up to `n` cards. Returns false if the deck ran out first.
    fn draw(&mut self, p: PlayerIdx, n: usize, ev: &mut Vec<Event>) -> bool {
        for _ in 0..n {
            let Some(card) = self.players[p].deck.pop() else {
                return false;
            };
            self.players[p].hand.push(card);
            ev.push(Event::Drew { player: p, card });
        }
        true
    }

    fn shuffle_deck(&mut self, p: PlayerIdx, ev: &mut Vec<Event>) {
        self.players[p].deck.shuffle(&mut self.rng);
        ev.push(Event::Shuffled { player: p });
    }

    /// Moves the topmost deck cards matching `pred` (up to `n`) into the
    /// hand, then shuffles.
    fn search(&mut self, p: PlayerIdx, n: u32, pred: impl Fn(CardId) -> bool, ev: &mut Vec<Event>) {
        for _ in 0..n {
            let Some(i) = self.players[p]
                .deck
                .iter()
                .rposition(|&c| pred(self.card(c)))
            else {
                break;
            };
            let card = self.players[p].deck.remove(i);
            self.players[p].hand.push(card);
            self.log(format!(
                "{} found {}.",
                self.players[p].name,
                self.name(card)
            ));
            ev.push(Event::Searched { player: p, card });
        }
        self.shuffle_deck(p, ev);
    }

    fn heal(&mut self, p: PlayerIdx, slot: Slot, n: u32, ev: &mut Vec<Event>) {
        let ip = self.players[p].slot_mut(slot).expect("validated");
        let healed = ip.damage.min(n);
        ip.damage -= healed;
        if healed > 0 {
            ev.push(Event::Healed {
                card: ip.top(),
                amount: healed,
            });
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
            TrainerEffect::Heal(n) => self.heal(p, target.expect("validated"), n, ev),
            TrainerEffect::Cure(n) => {
                let slot = target.expect("validated");
                self.players[p]
                    .slot_mut(slot)
                    .expect("validated")
                    .clear_status();
                self.heal(p, slot, n, ev);
            }
            TrainerEffect::HealAll(n) => {
                for slot in self.players[p].slots() {
                    self.heal(p, slot, n, ev);
                }
            }
            TrainerEffect::Draw(n) => {
                self.draw(p, n as usize, ev);
            }
            TrainerEffect::Refresh(n) => {
                let me = &mut self.players[p];
                let hand = std::mem::take(&mut me.hand);
                me.deck.extend(hand);
                self.shuffle_deck(p, ev);
                self.draw(p, n as usize, ev);
            }
            TrainerEffect::SwitchActive => {
                let Some(Slot::Bench(i)) = target else {
                    unreachable!("validated")
                };
                let card = self.swap_active(p, i);
                ev.push(Event::NewActive { player: p, card });
            }
            TrainerEffect::PullOpponent => {
                let Some(Slot::Bench(i)) = target else {
                    unreachable!("validated")
                };
                let o = opponent_of(p);
                let card = self.swap_active(o, i);
                self.log(format!(
                    "{} dragged {} into the fight!",
                    self.players[p].name,
                    self.name(card)
                ));
                ev.push(Event::NewActive { player: o, card });
            }
            TrainerEffect::DiscardOpponentEnergy => {
                let opp = &mut self.players[opponent_of(p)];
                let active = opp.active.as_mut().expect("validated");
                let e = active.energy.pop().expect("validated");
                opp.discard.push(e);
                ev.push(Event::EnergyDiscarded { card: e });
            }
            TrainerEffect::RecoverEnergy(n) => {
                self.recover_energy(p, target.expect("validated"), n, ev);
            }
            TrainerEffect::SearchBasic => {
                self.search(p, 1, |id| id.def().is_basic(), ev);
            }
            TrainerEffect::SearchEvolution => {
                let slot = target.expect("validated");
                let from = self.card(self.players[p].slot(slot).expect("validated").top());
                self.search(
                    p,
                    1,
                    |id| id.def().creature().and_then(|c| c.stage.evolves_from()) == Some(from),
                    ev,
                );
            }
            TrainerEffect::SearchEnergy(n) => {
                self.search(p, n, |id| id.def().energy().is_some(), ev);
            }
            TrainerEffect::DamageBoost(n) => {
                self.players[p].damage_bonus += n;
            }
            TrainerEffect::Revive => {
                let me = &self.players[p];
                let i = me
                    .discard
                    .iter()
                    .rposition(|&c| self.is_basic(c))
                    .expect("validated");
                let turn = self.turn;
                let me = &mut self.players[p];
                let card = me.discard.remove(i);
                me.bench.push(InPlay::new(card, turn));
                self.log(format!(
                    "{} returned {} to the bench.",
                    self.players[p].name,
                    self.name(card)
                ));
                ev.push(Event::Played { player: p, card });
            }
        }
    }

    /// Attaches up to `n` energy cards from `p`'s discard pile to `slot`.
    fn recover_energy(&mut self, p: PlayerIdx, slot: Slot, n: u32, ev: &mut Vec<Event>) {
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

    fn discard_energy(&mut self, p: PlayerIdx, n: u32, ev: &mut Vec<Event>) {
        let me = &mut self.players[p];
        let Some(active) = me.active.as_mut() else {
            return;
        };
        for _ in 0..n {
            if let Some(e) = active.energy.pop() {
                me.discard.push(e);
                ev.push(Event::EnergyDiscarded { card: e });
            }
        }
    }

    fn resolve_attack(&mut self, p: PlayerIdx, index: usize, ev: &mut Vec<Event>) {
        let o = opponent_of(p);
        let attacker = self.players[p].active.as_ref().expect("validated").top();
        let creature = self.creature(attacker).expect("validated");
        let attack = &creature.attacks[index];
        let preview = self.attack_preview(p, index).expect("validated");
        self.log(format!(
            "{} {} used {}!",
            possessive(&self.players[p].name),
            self.name(attacker),
            attack.name
        ));
        ev.push(Event::Attacked {
            player: p,
            attacker,
            attack: attack.name,
        });

        if let Some(def_ip) = self.players[o].active.as_mut() {
            let defender = def_ip.top();
            if preview.damage > 0 || attack.damage > 0 {
                def_ip.damage += preview.damage;
                let mut line = format!("{} took {} damage", self.name(defender), preview.damage);
                if preview.weak {
                    line.push_str(" (weakness!)");
                }
                if preview.resisted {
                    line.push_str(" (resisted)");
                }
                line.push('.');
                self.log(line);
                ev.push(Event::Damaged {
                    card: defender,
                    amount: preview.damage,
                    weak: preview.weak,
                    resisted: preview.resisted,
                });
            }
        }

        match attack.effect {
            AttackEffect::None | AttackEffect::PerEnergy(_) | AttackEffect::Finisher(_) => {}
            AttackEffect::DiscardEnergy(n) => self.discard_energy(p, n, ev),
            AttackEffect::Disrupt(n) => self.discard_energy(o, n, ev),
            AttackEffect::HealSelf(n) => self.heal(p, Slot::Active, n, ev),
            AttackEffect::Draw(n) => {
                self.draw(p, n as usize, ev);
            }
            AttackEffect::Recharge(n) => self.recover_energy(p, Slot::Active, n, ev),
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
            AttackEffect::Recoil(n) => {
                let ip = self.players[p].active.as_mut().expect("validated");
                ip.damage += n;
                ev.push(Event::Damaged {
                    card: attacker,
                    amount: n,
                    weak: false,
                    resisted: false,
                });
            }
            AttackEffect::Poison | AttackEffect::Stun => {
                if let Some(ip) = self.players[o].active.as_mut() {
                    let status = if attack.effect == AttackEffect::Poison {
                        ip.poisoned = true;
                        Status::Poisoned
                    } else {
                        ip.stunned = true;
                        Status::Stunned
                    };
                    let card = ip.top();
                    ev.push(Event::StatusApplied { card, status });
                }
            }
        }

        // The defender's knockouts resolve first, so an attacker that knocks
        // itself out with recoil still wins if that ends the game.
        self.check_knockouts(o, ev);
        if self.winner.is_none() {
            self.check_knockouts(p, ev);
        }
    }

    /// Removes knocked-out creatures belonging to `owner`, charges resolve and
    /// decides the winner / pending promotion.
    fn check_knockouts(&mut self, owner: PlayerIdx, ev: &mut Vec<Event>) {
        let mut active_ko = false;
        for slot in self.players[owner].slots().into_iter().rev() {
            let ip = self.players[owner].slot(slot).expect("listed");
            let def = self.creature(ip.top()).expect("creature");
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
                "{} {} was knocked out! (-{value} resolve)",
                possessive(&self.players[owner].name),
                self.name(card)
            ));
            ev.push(Event::KnockedOut {
                player: owner,
                card,
                resolve_lost: value,
            });
        }

        let me = &self.players[owner];
        if me.resolve == 0 {
            self.declare_winner(opponent_of(owner), WinReason::Resolve, ev);
        } else if active_ko && me.bench.is_empty() {
            self.declare_winner(opponent_of(owner), WinReason::NoCreatures, ev);
        } else if active_ko {
            self.pending.push(Pending::Promote(owner));
        }
    }

    fn declare_winner(&mut self, winner: PlayerIdx, reason: WinReason, ev: &mut Vec<Event>) {
        self.winner = Some(winner);
        self.win_reason = Some(reason);
        self.pending.clear();
        self.log(format!("{} wins the battle!", self.players[winner].name));
        ev.push(Event::GameOver { winner, reason });
    }

    /// End of turn: played trainers go to the discard pile, per-turn limits
    /// reset, poison ticks on the current player's active, and the next
    /// player starts their turn.
    fn end_turn(&mut self, ev: &mut Vec<Event>) {
        let p = self.current;
        let me = &mut self.players[p];
        let played = std::mem::take(&mut me.played);
        me.discard.extend(played);
        me.energy_attached = false;
        me.supporter_played = false;
        me.retreated = false;
        me.damage_bonus = 0;
        // A stun lasts through its owner's next turn, which just ended.
        if let Some(active) = me.active.as_mut() {
            active.stunned = false;
            if active.poisoned {
                active.damage += POISON_DAMAGE;
                let card = active.top();
                self.log(format!(
                    "{} took {POISON_DAMAGE} poison damage.",
                    self.name(card)
                ));
                ev.push(Event::Damaged {
                    card,
                    amount: POISON_DAMAGE,
                    weak: false,
                    resisted: false,
                });
                if !self.pending.contains(&Pending::Promote(p)) {
                    self.check_knockouts(p, ev);
                }
                if self.winner.is_some() {
                    return;
                }
            }
        }

        self.current = opponent_of(p);
        self.turn += 1;
        if self.turn > MAX_TURNS {
            let [a, b] = &self.players;
            let winner = if a.resolve > b.resolve {
                HUMAN
            } else {
                OPPONENT
            };
            self.log("The battle dragged on too long.".to_string());
            self.declare_winner(winner, WinReason::TurnLimit, ev);
            return;
        }
        self.start_turn(ev);
    }

    /// The current player draws a card, or loses if their deck is empty.
    fn start_turn(&mut self, ev: &mut Vec<Event>) {
        let p = self.current;
        ev.push(Event::TurnStarted {
            player: p,
            turn: self.turn,
        });
        if !self.draw(p, 1, ev) {
            self.log(format!(
                "{} has no cards left to draw!",
                self.players[p].name
            ));
            self.declare_winner(opponent_of(p), WinReason::DeckOut, ev);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CardId::*;

    fn battle(human: Vec<CardId>, opp: Vec<CardId>) -> BattleState {
        BattleState::with_first(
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
            7,
            HUMAN,
        )
        .0
    }

    fn find_in_hand(b: &BattleState, p: PlayerIdx, id: CardId) -> Option<CardUid> {
        b.players[p].hand.iter().copied().find(|&c| b.card(c) == id)
    }

    /// Ends turns until it's `p`'s turn again.
    fn pass_to(b: &mut BattleState, p: PlayerIdx) {
        b.apply(Action::EndTurn).unwrap();
        while b.current != p {
            b.apply(Action::EndTurn).unwrap();
        }
    }

    #[test]
    fn setup_places_a_basic_active_and_draws_a_hand() {
        let b = battle(
            [vec![Emberkit, Potion, Potion], vec![FireEnergy; 10]].concat(),
            [vec![Puddlefin, Potion], vec![WaterEnergy; 10]].concat(),
        );
        for p in [HUMAN, OPPONENT] {
            let active = b.players[p].active.as_ref().expect("active");
            assert!(b.is_basic(active.top()));
        }
        // The first player also draws for their first turn.
        assert_eq!(b.players[HUMAN].hand.len(), HAND_SIZE + 1);
        assert_eq!(b.players[OPPONENT].hand.len(), HAND_SIZE);
        assert_eq!(b.actor(), Some(HUMAN));
    }

    #[test]
    fn random_first_player_is_deterministic_per_seed() {
        let make = |seed| {
            BattleState::new(
                Combatant {
                    name: "A".into(),
                    deck: vec![Emberkit; 10],
                    resolve: 5,
                },
                Combatant {
                    name: "B".into(),
                    deck: vec![Emberkit; 10],
                    resolve: 5,
                },
                seed,
            )
            .0
            .first
        };
        let firsts: Vec<_> = (0..20).map(make).collect();
        assert_eq!(firsts, (0..20).map(make).collect::<Vec<_>>());
        assert!(firsts.contains(&HUMAN) && firsts.contains(&OPPONENT));
    }

    #[test]
    fn hands_are_kept_and_one_card_is_drawn_per_turn() {
        let mut b = battle(vec![Emberkit; 12], vec![Puddlefin; 12]);
        let human_hand = b.players[HUMAN].hand.clone();
        b.apply(Action::EndTurn).unwrap();
        assert_eq!(b.players[HUMAN].hand, human_hand, "hand kept");
        assert_eq!(b.players[OPPONENT].hand.len(), HAND_SIZE + 1);
        b.apply(Action::EndTurn).unwrap();
        assert_eq!(b.players[HUMAN].hand.len(), human_hand.len() + 1);
        assert_eq!(b.turn, 3);
    }

    #[test]
    fn drawing_from_an_empty_deck_loses() {
        // 1 active, 7 in hand, 1 drawn on turn 1. The deck is then empty.
        let mut b = battle(vec![Emberkit; 1 + HAND_SIZE + 1], vec![Puddlefin; 15]);
        assert!(b.players[HUMAN].deck.is_empty());
        pass_to(&mut b, OPPONENT);
        assert_eq!(b.winner, None);
        b.apply(Action::EndTurn).unwrap();
        assert_eq!(b.winner, Some(OPPONENT));
        assert_eq!(b.win_reason, Some(WinReason::DeckOut));
    }

    #[test]
    fn only_one_energy_attachment_per_turn() {
        let mut b = battle(
            [vec![Emberkit], vec![FireEnergy; 12]].concat(),
            vec![Puddlefin; 12],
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
            [vec![Emberkit], vec![FireEnergy; 12]].concat(),
            vec![Puddlefin; 12],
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
            vec![Puddlefin; 1]
                .into_iter()
                .chain([WaterEnergy; 9])
                .collect(),
            vec![Emberkit; 10],
        );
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
        assert_eq!(b.players[OPPONENT].resolve, STARTING_RESOLVE - 1);
        assert_eq!(b.promoting(), Some(OPPONENT));
        assert_eq!(b.legal_actions(), vec![Action::Promote { bench: 0 }]);
        b.apply(Action::Promote { bench: 0 }).unwrap();
        assert!(b.players[OPPONENT].active.is_some());
        assert_eq!(b.actor(), Some(OPPONENT));
    }

    #[test]
    fn knocking_out_the_last_creature_wins() {
        let mut b = battle(
            vec![Puddlefin; 1]
                .into_iter()
                .chain([WaterEnergy; 9])
                .collect(),
            vec![Emberkit; 10],
        );
        b.apply(Action::EndTurn).unwrap();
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
        assert_eq!(b.win_reason, Some(WinReason::NoCreatures));
        assert!(b.legal_actions().is_empty());
    }

    #[test]
    fn evolution_requires_a_turn_in_play_and_chains_to_stage_two() {
        let mut b = battle(
            [
                vec![
                    Emberkit, Emberkit, Blazefang, Blazefang, Infernadon, Infernadon, Blazefang,
                ],
                vec![FireEnergy; 10],
            ]
            .concat(),
            vec![Puddlefin; 15],
        );
        let evo = find_in_hand(&b, HUMAN, Blazefang).unwrap();
        // Nobody evolves on their first turn.
        assert!(
            b.validate(Action::Evolve {
                card: evo,
                target: Slot::Active
            })
            .is_err()
        );
        pass_to(&mut b, HUMAN);
        // The setup active has been in play since setup, so it can evolve now.
        b.apply(Action::Evolve {
            card: evo,
            target: Slot::Active,
        })
        .unwrap();
        // ...but not twice in one turn.
        let stage2s: Vec<CardUid> = b.players[HUMAN]
            .deck
            .iter()
            .copied()
            .filter(|&c| b.card(c) == Infernadon)
            .collect();
        b.players[HUMAN].deck.retain(|c| !stage2s.contains(c));
        b.players[HUMAN].hand.extend(stage2s);
        let stage2 = find_in_hand(&b, HUMAN, Infernadon).unwrap();
        assert!(
            b.validate(Action::Evolve {
                card: stage2,
                target: Slot::Active
            })
            .is_err()
        );
        pass_to(&mut b, HUMAN);
        b.apply(Action::Evolve {
            card: stage2,
            target: Slot::Active,
        })
        .unwrap();
        let active = b.players[HUMAN].active.as_ref().unwrap();
        assert_eq!(active.stack.len(), 3);
        assert_eq!(
            b.creature(active.top()).unwrap().knockout_value(),
            3,
            "stage 2 is worth 3 resolve"
        );
    }

    #[test]
    fn poison_ticks_at_end_of_owners_turn_and_stun_blocks_one_attack() {
        let mut b = battle(vec![Emberkit; 10], vec![Puddlefin; 10]);
        b.players[HUMAN].active.as_mut().unwrap().poisoned = true;
        b.players[HUMAN].active.as_mut().unwrap().stunned = true;
        b.turn = 3;
        assert!(
            b.validate(Action::Attack { index: 0 })
                .is_err_and(|e| e.0.contains("stunned"))
        );
        b.apply(Action::EndTurn).unwrap();
        let active = b.players[HUMAN].active.as_ref().unwrap();
        assert_eq!(active.damage, POISON_DAMAGE);
        assert!(!active.stunned, "stun wears off after its owner's turn");
        assert!(active.poisoned, "poison stays");
    }

    #[test]
    fn retreating_clears_conditions() {
        let mut b = battle(vec![Voltwisp; 15], vec![Puddlefin; 15]);
        let backup = find_in_hand(&b, HUMAN, Voltwisp).unwrap();
        b.apply(Action::PlayBasic { card: backup }).unwrap();
        b.players[HUMAN].active.as_mut().unwrap().poisoned = true;
        b.apply(Action::Retreat { bench: 0 }).unwrap();
        assert!(!b.players[HUMAN].bench[0].poisoned);
    }

    /// Puts exactly `ids` (one copy each, taken from hand or deck) in `p`'s
    /// hand; everything else they held goes to the deck.
    fn set_hand(b: &mut BattleState, p: PlayerIdx, ids: &[CardId]) {
        let me = &mut b.players[p];
        let mut pool: Vec<CardUid> = me.hand.drain(..).chain(me.deck.drain(..)).collect();
        for &id in ids {
            let i = pool
                .iter()
                .position(|&c| b.cards[c.0 as usize] == id)
                .expect("owned");
            let c = pool.remove(i);
            b.players[p].hand.push(c);
        }
        b.players[p].deck = pool;
    }

    #[test]
    fn search_trainers_find_cards_and_gust_pulls_the_bench() {
        let mut b = battle(
            vec![
                Pebblet,
                TauntingHorn,
                GrowthCharm,
                EarthEnergy,
                EarthEnergy,
                EarthEnergy,
                Cragmaw,
                Potion,
                EarthEnergy,
            ],
            vec![Puddlefin; 10],
        );
        assert_eq!(
            b.card(b.players[HUMAN].active.as_ref().unwrap().top()),
            Pebblet
        );
        set_hand(&mut b, HUMAN, &[GrowthCharm, TauntingHorn]);
        let charm = find_in_hand(&b, HUMAN, GrowthCharm).unwrap();
        let events = b
            .apply(Action::PlayTrainer {
                card: charm,
                target: Some(Slot::Active),
            })
            .unwrap();
        assert!(events.iter().any(|e| matches!(e, Event::Searched { .. })));
        assert!(find_in_hand(&b, HUMAN, Cragmaw).is_some());

        // Taunting Horn needs an opponent bench creature.
        let horn = find_in_hand(&b, HUMAN, TauntingHorn).unwrap();
        let gust = Action::PlayTrainer {
            card: horn,
            target: Some(Slot::Bench(0)),
        };
        assert!(b.validate(gust).is_err());
        let extra = b.players[OPPONENT].hand.remove(0);
        b.players[OPPONENT].bench.push(InPlay::new(extra, 0));
        let old_active = b.players[OPPONENT].active.as_ref().unwrap().top();
        assert!(b.legal_actions().contains(&gust));
        b.apply(gust).unwrap();
        assert_eq!(b.players[OPPONENT].active.as_ref().unwrap().top(), extra);
        assert_eq!(b.players[OPPONENT].bench[0].top(), old_active);
    }

    #[test]
    fn attack_preview_includes_bonuses() {
        let mut b = battle(vec![Sparkit; 10], vec![Pebblet; 10]);
        let active = b.players[HUMAN].active.as_mut().unwrap();
        // Three energy: Overload does 20 + 3 * 10. Pebblet resists Lightning.
        let energy: Vec<CardUid> = b.players[HUMAN].hand.drain(..3).collect();
        active.energy.extend(energy);
        assert_eq!(b.attack_preview(HUMAN, 1).unwrap().damage, 50 - 20);
        b.players[HUMAN].damage_bonus = 20;
        assert_eq!(b.attack_preview(HUMAN, 1).unwrap().damage, 70 - 20);
    }
}
