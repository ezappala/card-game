//! Static card definitions: every card that exists in the game.

use super::element::Element::{self, *};

/// Identifies a card *design*. Many copies of the same design can exist; each
/// copy in a battle is a separate [`CardUid`](super::battle::CardUid).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CardId {
    // Creatures
    Emberkit,
    Blazefang,
    Puddlefin,
    Tidalisk,
    Sproutling,
    Thornwarden,
    Voltwisp,
    Stormcaller,
    Pebblet,
    Cragmaw,
    Scamperpup,
    Hoardling,
    // Energy
    FireEnergy,
    WaterEnergy,
    GrassEnergy,
    LightningEnergy,
    EarthEnergy,
    // Trainers
    Potion,
    QuickDraw,
    CoinPurse,
    Switch,
    Sabotage,
    FieldResearcher,
    Merchant,
    EnergyRecycler,
}

impl CardId {
    /// Every card design.
    pub const ALL: [CardId; 25] = [
        CardId::Emberkit,
        CardId::Blazefang,
        CardId::Puddlefin,
        CardId::Tidalisk,
        CardId::Sproutling,
        CardId::Thornwarden,
        CardId::Voltwisp,
        CardId::Stormcaller,
        CardId::Pebblet,
        CardId::Cragmaw,
        CardId::Scamperpup,
        CardId::Hoardling,
        CardId::FireEnergy,
        CardId::WaterEnergy,
        CardId::GrassEnergy,
        CardId::LightningEnergy,
        CardId::EarthEnergy,
        CardId::Potion,
        CardId::QuickDraw,
        CardId::CoinPurse,
        CardId::Switch,
        CardId::Sabotage,
        CardId::FieldResearcher,
        CardId::Merchant,
        CardId::EnergyRecycler,
    ];

    /// The basic energy card for an element (none for `Neutral`).
    pub fn energy_for(element: Element) -> Option<CardId> {
        match element {
            Fire => Some(CardId::FireEnergy),
            Water => Some(CardId::WaterEnergy),
            Grass => Some(CardId::GrassEnergy),
            Lightning => Some(CardId::LightningEnergy),
            Earth => Some(CardId::EarthEnergy),
            Neutral => None,
        }
    }

    /// Look up the static definition of this card.
    pub fn def(self) -> &'static CardDef {
        match self {
            CardId::Emberkit => &EMBERKIT,
            CardId::Blazefang => &BLAZEFANG,
            CardId::Puddlefin => &PUDDLEFIN,
            CardId::Tidalisk => &TIDALISK,
            CardId::Sproutling => &SPROUTLING,
            CardId::Thornwarden => &THORNWARDEN,
            CardId::Voltwisp => &VOLTWISP,
            CardId::Stormcaller => &STORMCALLER,
            CardId::Pebblet => &PEBBLET,
            CardId::Cragmaw => &CRAGMAW,
            CardId::Scamperpup => &SCAMPERPUP,
            CardId::Hoardling => &HOARDLING,
            CardId::FireEnergy => &FIRE_ENERGY,
            CardId::WaterEnergy => &WATER_ENERGY,
            CardId::GrassEnergy => &GRASS_ENERGY,
            CardId::LightningEnergy => &LIGHTNING_ENERGY,
            CardId::EarthEnergy => &EARTH_ENERGY,
            CardId::Potion => &POTION,
            CardId::QuickDraw => &QUICK_DRAW,
            CardId::CoinPurse => &COIN_PURSE,
            CardId::Switch => &SWITCH,
            CardId::Sabotage => &SABOTAGE,
            CardId::FieldResearcher => &FIELD_RESEARCHER,
            CardId::Merchant => &MERCHANT,
            CardId::EnergyRecycler => &ENERGY_RECYCLER,
        }
    }
}

/// The printed contents of a card.
#[derive(Debug)]
pub struct CardDef {
    pub name: &'static str,
    /// Coins needed to buy this card from the market.
    pub cost: u32,
    pub kind: CardKind,
}

impl CardDef {
    /// The element used to color this card's frame.
    pub fn element(&self) -> Element {
        match &self.kind {
            CardKind::Creature(c) => c.element,
            CardKind::Energy(e) => *e,
            CardKind::Trainer(_) => Neutral,
        }
    }

    pub fn creature(&self) -> Option<&CreatureDef> {
        match &self.kind {
            CardKind::Creature(c) => Some(c),
            _ => None,
        }
    }

    pub fn trainer(&self) -> Option<&TrainerDef> {
        match &self.kind {
            CardKind::Trainer(t) => Some(t),
            _ => None,
        }
    }

    pub fn energy(&self) -> Option<Element> {
        match &self.kind {
            CardKind::Energy(e) => Some(*e),
            _ => None,
        }
    }
}

/// How many coins pitching any card from hand yields.
pub const PITCH_VALUE: u32 = 1;

#[derive(Debug)]
pub enum CardKind {
    Creature(CreatureDef),
    Energy(Element),
    Trainer(TrainerDef),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Basic,
    /// Evolves from the named basic creature.
    Stage1(CardId),
}

#[derive(Debug)]
pub struct CreatureDef {
    pub element: Element,
    pub hp: u32,
    pub stage: Stage,
    pub attacks: &'static [Attack],
    /// Attacks from this element deal double damage.
    pub weakness: Option<Element>,
    /// Attacks from this element deal [`RESISTANCE_REDUCTION`] less damage.
    pub resistance: Option<Element>,
    /// Energy that must be discarded to retreat.
    pub retreat: u32,
}

impl CreatureDef {
    /// Resolve the owner loses when this creature is knocked out.
    pub fn knockout_value(&self) -> u32 {
        match self.stage {
            Stage::Basic => 1,
            Stage::Stage1(_) => 2,
        }
    }
}

/// Damage subtracted by resistance.
pub const RESISTANCE_REDUCTION: u32 = 20;

#[derive(Debug)]
pub struct Attack {
    pub name: &'static str,
    pub cost: &'static [Element],
    pub damage: u32,
    pub effect: AttackEffect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackEffect {
    None,
    /// Discard this many energy from the attacker after attacking.
    DiscardEnergy(u32),
    /// Heal this much damage from the attacker.
    HealSelf(u32),
    /// The attacker's owner draws this many cards.
    Draw(u32),
    /// The attacker's owner banks this many coins. Attacking ends the turn,
    /// so banked coins are added at the start of the owner's next turn.
    GainCoins(u32),
    /// Deal this much damage to each of the opponent's benched creatures
    /// (weakness/resistance do not apply to bench damage).
    BenchDamage(u32),
}

impl AttackEffect {
    pub fn describe(self) -> Option<String> {
        match self {
            AttackEffect::None => None,
            AttackEffect::DiscardEnergy(n) => Some(format!("Discard {n} energy from this.")),
            AttackEffect::HealSelf(n) => Some(format!("Heal {n} from this.")),
            AttackEffect::Draw(n) => Some(format!("Draw {n}.")),
            AttackEffect::GainCoins(n) => Some(format!("Bank {n} coin(s) for next turn.")),
            AttackEffect::BenchDamage(n) => Some(format!("{n} to each enemy bench.")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainerClass {
    /// Any number per turn.
    Item,
    /// One per turn.
    Supporter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Targeting {
    /// No target; dropped anywhere on the board.
    None,
    /// One of the player's own creatures in play (active or bench).
    OwnCreature,
    /// One of the player's own benched creatures.
    OwnBench,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainerEffect {
    Heal(u32),
    Draw(u32),
    GainCoins(u32),
    /// Swap the active creature with the targeted bench creature for free.
    SwitchActive,
    /// Discard an energy from the opponent's active creature.
    DiscardOpponentEnergy,
    /// Gain coins and draw cards.
    CoinsAndDraw(u32, u32),
    /// Attach up to this many energy from the discard pile to the target.
    RecoverEnergy(u32),
}

#[derive(Debug)]
pub struct TrainerDef {
    pub class: TrainerClass,
    pub targeting: Targeting,
    pub effect: TrainerEffect,
    pub text: &'static str,
}

// ---------------------------------------------------------------------------
// Creatures
// ---------------------------------------------------------------------------

static EMBERKIT: CardDef = CardDef {
    name: "Emberkit",
    cost: 2,
    kind: CardKind::Creature(CreatureDef {
        element: Fire,
        hp: 60,
        stage: Stage::Basic,
        attacks: &[
            Attack {
                name: "Scratch",
                cost: &[Neutral],
                damage: 10,
                effect: AttackEffect::None,
            },
            Attack {
                name: "Flame Lick",
                cost: &[Fire, Neutral],
                damage: 30,
                effect: AttackEffect::None,
            },
        ],
        weakness: Some(Water),
        resistance: None,
        retreat: 1,
    }),
};

static BLAZEFANG: CardDef = CardDef {
    name: "Blazefang",
    cost: 5,
    kind: CardKind::Creature(CreatureDef {
        element: Fire,
        hp: 110,
        stage: Stage::Stage1(CardId::Emberkit),
        attacks: &[
            Attack {
                name: "Fire Fang",
                cost: &[Fire, Neutral],
                damage: 50,
                effect: AttackEffect::None,
            },
            Attack {
                name: "Inferno Rush",
                cost: &[Fire, Fire, Neutral],
                damage: 110,
                effect: AttackEffect::DiscardEnergy(2),
            },
        ],
        weakness: Some(Water),
        resistance: None,
        retreat: 2,
    }),
};

static PUDDLEFIN: CardDef = CardDef {
    name: "Puddlefin",
    cost: 2,
    kind: CardKind::Creature(CreatureDef {
        element: Water,
        hp: 60,
        stage: Stage::Basic,
        attacks: &[
            Attack {
                name: "Splash",
                cost: &[Water],
                damage: 20,
                effect: AttackEffect::None,
            },
            Attack {
                name: "Rinse",
                cost: &[Water, Neutral],
                damage: 20,
                effect: AttackEffect::HealSelf(20),
            },
        ],
        weakness: Some(Lightning),
        resistance: None,
        retreat: 1,
    }),
};

static TIDALISK: CardDef = CardDef {
    name: "Tidalisk",
    cost: 5,
    kind: CardKind::Creature(CreatureDef {
        element: Water,
        hp: 120,
        stage: Stage::Stage1(CardId::Puddlefin),
        attacks: &[
            Attack {
                name: "Riptide",
                cost: &[Water, Neutral],
                damage: 50,
                effect: AttackEffect::None,
            },
            Attack {
                name: "Tsunami",
                cost: &[Water, Water, Neutral],
                damage: 80,
                effect: AttackEffect::BenchDamage(10),
            },
        ],
        weakness: Some(Lightning),
        resistance: None,
        retreat: 2,
    }),
};

static SPROUTLING: CardDef = CardDef {
    name: "Sproutling",
    cost: 2,
    kind: CardKind::Creature(CreatureDef {
        element: Grass,
        hp: 70,
        stage: Stage::Basic,
        attacks: &[
            Attack {
                name: "Vine Whip",
                cost: &[Grass],
                damage: 20,
                effect: AttackEffect::None,
            },
            Attack {
                name: "Absorb",
                cost: &[Grass, Neutral],
                damage: 20,
                effect: AttackEffect::HealSelf(20),
            },
        ],
        weakness: Some(Fire),
        resistance: Some(Water),
        retreat: 1,
    }),
};

static THORNWARDEN: CardDef = CardDef {
    name: "Thornwarden",
    cost: 5,
    kind: CardKind::Creature(CreatureDef {
        element: Grass,
        hp: 130,
        stage: Stage::Stage1(CardId::Sproutling),
        attacks: &[
            Attack {
                name: "Bramble",
                cost: &[Grass, Neutral],
                damage: 40,
                effect: AttackEffect::Draw(1),
            },
            Attack {
                name: "Thorn Volley",
                cost: &[Grass, Grass, Neutral],
                damage: 70,
                effect: AttackEffect::BenchDamage(10),
            },
        ],
        weakness: Some(Fire),
        resistance: Some(Water),
        retreat: 3,
    }),
};

static VOLTWISP: CardDef = CardDef {
    name: "Voltwisp",
    cost: 2,
    kind: CardKind::Creature(CreatureDef {
        element: Lightning,
        hp: 50,
        stage: Stage::Basic,
        attacks: &[
            Attack {
                name: "Spark Hunt",
                cost: &[Neutral],
                damage: 0,
                effect: AttackEffect::GainCoins(2),
            },
            Attack {
                name: "Static Jolt",
                cost: &[Lightning],
                damage: 30,
                effect: AttackEffect::None,
            },
        ],
        weakness: Some(Earth),
        resistance: None,
        retreat: 0,
    }),
};

static STORMCALLER: CardDef = CardDef {
    name: "Stormcaller",
    cost: 5,
    kind: CardKind::Creature(CreatureDef {
        element: Lightning,
        hp: 100,
        stage: Stage::Stage1(CardId::Voltwisp),
        attacks: &[
            Attack {
                name: "Chain Bolt",
                cost: &[Lightning, Neutral],
                damage: 40,
                effect: AttackEffect::BenchDamage(10),
            },
            Attack {
                name: "Thunderclap",
                cost: &[Lightning, Lightning, Neutral],
                damage: 100,
                effect: AttackEffect::DiscardEnergy(1),
            },
        ],
        weakness: Some(Earth),
        resistance: None,
        retreat: 1,
    }),
};

static PEBBLET: CardDef = CardDef {
    name: "Pebblet",
    cost: 2,
    kind: CardKind::Creature(CreatureDef {
        element: Earth,
        hp: 80,
        stage: Stage::Basic,
        attacks: &[
            Attack {
                name: "Tackle",
                cost: &[Neutral, Neutral],
                damage: 20,
                effect: AttackEffect::None,
            },
            Attack {
                name: "Rock Throw",
                cost: &[Earth, Neutral],
                damage: 30,
                effect: AttackEffect::None,
            },
        ],
        weakness: Some(Grass),
        resistance: Some(Lightning),
        retreat: 2,
    }),
};

static CRAGMAW: CardDef = CardDef {
    name: "Cragmaw",
    cost: 6,
    kind: CardKind::Creature(CreatureDef {
        element: Earth,
        hp: 140,
        stage: Stage::Stage1(CardId::Pebblet),
        attacks: &[
            Attack {
                name: "Landslide",
                cost: &[Earth, Neutral, Neutral],
                damage: 70,
                effect: AttackEffect::None,
            },
            Attack {
                name: "Crush",
                cost: &[Earth, Earth, Neutral, Neutral],
                damage: 130,
                effect: AttackEffect::None,
            },
        ],
        weakness: Some(Grass),
        resistance: Some(Lightning),
        retreat: 3,
    }),
};

static SCAMPERPUP: CardDef = CardDef {
    name: "Scamperpup",
    cost: 2,
    kind: CardKind::Creature(CreatureDef {
        element: Neutral,
        hp: 60,
        stage: Stage::Basic,
        attacks: &[
            Attack {
                name: "Nibble",
                cost: &[Neutral],
                damage: 10,
                effect: AttackEffect::None,
            },
            Attack {
                name: "Fetch",
                cost: &[Neutral, Neutral],
                damage: 20,
                effect: AttackEffect::Draw(1),
            },
        ],
        weakness: Some(Earth),
        resistance: None,
        retreat: 1,
    }),
};

static HOARDLING: CardDef = CardDef {
    name: "Hoardling",
    cost: 3,
    kind: CardKind::Creature(CreatureDef {
        element: Neutral,
        hp: 70,
        stage: Stage::Basic,
        attacks: &[
            Attack {
                name: "Pickpocket",
                cost: &[Neutral],
                damage: 10,
                effect: AttackEffect::GainCoins(1),
            },
            Attack {
                name: "Bite",
                cost: &[Neutral, Neutral, Neutral],
                damage: 50,
                effect: AttackEffect::None,
            },
        ],
        weakness: Some(Earth),
        resistance: None,
        retreat: 2,
    }),
};

// ---------------------------------------------------------------------------
// Energy
// ---------------------------------------------------------------------------

static FIRE_ENERGY: CardDef = CardDef {
    name: "Fire Energy",
    cost: 1,
    kind: CardKind::Energy(Fire),
};
static WATER_ENERGY: CardDef = CardDef {
    name: "Water Energy",
    cost: 1,
    kind: CardKind::Energy(Water),
};
static GRASS_ENERGY: CardDef = CardDef {
    name: "Grass Energy",
    cost: 1,
    kind: CardKind::Energy(Grass),
};
static LIGHTNING_ENERGY: CardDef = CardDef {
    name: "Lightning Energy",
    cost: 1,
    kind: CardKind::Energy(Lightning),
};
static EARTH_ENERGY: CardDef = CardDef {
    name: "Earth Energy",
    cost: 1,
    kind: CardKind::Energy(Earth),
};

// ---------------------------------------------------------------------------
// Trainers
// ---------------------------------------------------------------------------

static POTION: CardDef = CardDef {
    name: "Potion",
    cost: 2,
    kind: CardKind::Trainer(TrainerDef {
        class: TrainerClass::Item,
        targeting: Targeting::OwnCreature,
        effect: TrainerEffect::Heal(30),
        text: "Heal 30 damage from one of your creatures.",
    }),
};

static QUICK_DRAW: CardDef = CardDef {
    name: "Quick Draw",
    cost: 3,
    kind: CardKind::Trainer(TrainerDef {
        class: TrainerClass::Item,
        targeting: Targeting::None,
        effect: TrainerEffect::Draw(2),
        text: "Draw 2 cards.",
    }),
};

static COIN_PURSE: CardDef = CardDef {
    name: "Coin Purse",
    cost: 3,
    kind: CardKind::Trainer(TrainerDef {
        class: TrainerClass::Item,
        targeting: Targeting::None,
        effect: TrainerEffect::GainCoins(2),
        text: "Gain 2 coins.",
    }),
};

static SWITCH: CardDef = CardDef {
    name: "Switch",
    cost: 2,
    kind: CardKind::Trainer(TrainerDef {
        class: TrainerClass::Item,
        targeting: Targeting::OwnBench,
        effect: TrainerEffect::SwitchActive,
        text: "Swap your active creature with a benched one. No retreat cost.",
    }),
};

static SABOTAGE: CardDef = CardDef {
    name: "Sabotage",
    cost: 4,
    kind: CardKind::Trainer(TrainerDef {
        class: TrainerClass::Item,
        targeting: Targeting::None,
        effect: TrainerEffect::DiscardOpponentEnergy,
        text: "Discard an energy from your opponent's active creature.",
    }),
};

static FIELD_RESEARCHER: CardDef = CardDef {
    name: "Field Researcher",
    cost: 4,
    kind: CardKind::Trainer(TrainerDef {
        class: TrainerClass::Supporter,
        targeting: Targeting::None,
        effect: TrainerEffect::Draw(3),
        text: "Draw 3 cards.",
    }),
};

static MERCHANT: CardDef = CardDef {
    name: "Merchant",
    cost: 4,
    kind: CardKind::Trainer(TrainerDef {
        class: TrainerClass::Supporter,
        targeting: Targeting::None,
        effect: TrainerEffect::CoinsAndDraw(3, 1),
        text: "Gain 3 coins and draw 1 card.",
    }),
};

static ENERGY_RECYCLER: CardDef = CardDef {
    name: "Energy Recycler",
    cost: 4,
    kind: CardKind::Trainer(TrainerDef {
        class: TrainerClass::Supporter,
        targeting: Targeting::OwnCreature,
        effect: TrainerEffect::RecoverEnergy(2),
        text: "Attach up to 2 energy from your discard pile to one of your creatures.",
    }),
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stage1_evolves_from_a_basic() {
        for id in CardId::ALL {
            if let Some(c) = id.def().creature()
                && let Stage::Stage1(from) = c.stage
            {
                let base = from.def().creature().expect("evolves from a creature");
                assert_eq!(base.stage, Stage::Basic, "{id:?}");
                assert_eq!(base.element, c.element, "{id:?}");
            }
        }
    }

    #[test]
    fn energy_lookup_roundtrips() {
        for e in Element::ALL {
            if let Some(id) = CardId::energy_for(e) {
                assert_eq!(id.def().energy(), Some(e));
            }
        }
    }
}
