//! Static card definitions: every card that exists in the game.
//!
//! To add a card, add a `Variant => STATIC_NAME` line to the `card_ids!` list
//! and define the `static` below it. [`CardId::ALL`] and [`CardId::def`] are
//! generated from that list.

use super::element::Element::{self, *};

/// Declares [`CardId`], [`CardId::ALL`] and [`CardId::def`] from one list.
macro_rules! card_ids {
    ($($id:ident => $def:ident),+ $(,)?) => {
        /// Identifies a card *design*. Many copies of the same design can
        /// exist; each copy in a battle is a separate
        /// [`CardUid`](super::battle::CardUid).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum CardId {
            $($id),+
        }

        impl CardId {
            /// Every card design, in collection order.
            pub const ALL: &'static [CardId] = &[$(CardId::$id),+];

            /// Look up the static definition of this card.
            pub fn def(self) -> &'static CardDef {
                match self {
                    $(CardId::$id => &$def),+
                }
            }
        }
    };
}

card_ids! {
    // Fire
    Emberkit => EMBERKIT,
    Blazefang => BLAZEFANG,
    Infernadon => INFERNADON,
    Cinderpaw => CINDERPAW,
    Pyrrhawk => PYRRHAWK,
    Magmaurus => MAGMAURUS,
    // Water
    Puddlefin => PUDDLEFIN,
    Tidalisk => TIDALISK,
    Leviathorn => LEVIATHORN,
    Shellby => SHELLBY,
    Bastioclam => BASTIOCLAM,
    Frostray => FROSTRAY,
    // Grass
    Sproutling => SPROUTLING,
    Thornwarden => THORNWARDEN,
    Elderoak => ELDEROAK,
    Sporeling => SPORELING,
    Fungaroth => FUNGAROTH,
    Mossback => MOSSBACK,
    // Lightning
    Voltwisp => VOLTWISP,
    Stormcaller => STORMCALLER,
    Tempestral => TEMPESTRAL,
    Sparkit => SPARKIT,
    Ampereel => AMPEREEL,
    Thunderhoof => THUNDERHOOF,
    // Earth
    Pebblet => PEBBLET,
    Cragmaw => CRAGMAW,
    Titanolith => TITANOLITH,
    Molekin => MOLEKIN,
    Talonite => TALONITE,
    Boulderback => BOULDERBACK,
    // Neutral
    Scamperpup => SCAMPERPUP,
    Barkhound => BARKHOUND,
    Hoardling => HOARDLING,
    Wanderwing => WANDERWING,
    Grizzlord => GRIZZLORD,
    // Energy
    FireEnergy => FIRE_ENERGY,
    WaterEnergy => WATER_ENERGY,
    GrassEnergy => GRASS_ENERGY,
    LightningEnergy => LIGHTNING_ENERGY,
    EarthEnergy => EARTH_ENERGY,
    // Items
    Potion => POTION,
    Remedy => REMEDY,
    QuickDraw => QUICK_DRAW,
    Switch => SWITCH,
    Sabotage => SABOTAGE,
    TrailMap => TRAIL_MAP,
    GrowthCharm => GROWTH_CHARM,
    EnergyPouch => ENERGY_POUCH,
    BattleCry => BATTLE_CRY,
    SecondWind => SECOND_WIND,
    // Supporters
    FieldResearcher => FIELD_RESEARCHER,
    FreshStart => FRESH_START,
    TauntingHorn => TAUNTING_HORN,
    EnergyRecycler => ENERGY_RECYCLER,
    FieldMedic => FIELD_MEDIC,
}

impl CardId {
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

    /// A stable identifier for save files: the name, lowercased, letters and
    /// digits only (`"Quick Draw"` -> `"quickdraw"`). Renaming a card breaks
    /// saved decks that use it.
    pub fn key(self) -> String {
        self.def()
            .name
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    }

    /// The card with this [`key`](Self::key), if any.
    pub fn from_key(key: &str) -> Option<CardId> {
        CardId::ALL.iter().copied().find(|id| id.key() == key)
    }
}

/// The printed contents of a card.
#[derive(Debug)]
pub struct CardDef {
    pub name: &'static str,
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

    /// Whether this is a basic creature (can be put into play from hand).
    pub fn is_basic(&self) -> bool {
        self.creature().is_some_and(|c| c.stage == Stage::Basic)
    }
}

#[derive(Debug)]
pub enum CardKind {
    Creature(CreatureDef),
    /// A basic energy card. Decks may hold any number of these.
    Energy(Element),
    Trainer(TrainerDef),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Basic,
    /// Evolves from the named basic creature.
    Stage1(CardId),
    /// Evolves from the named stage-1 creature.
    Stage2(CardId),
}

impl Stage {
    /// The creature this evolves from, if it is an evolution.
    pub fn evolves_from(self) -> Option<CardId> {
        match self {
            Stage::Basic => None,
            Stage::Stage1(from) | Stage::Stage2(from) => Some(from),
        }
    }

    /// 0 for basics, 1 for stage 1, 2 for stage 2.
    pub fn level(self) -> u32 {
        match self {
            Stage::Basic => 0,
            Stage::Stage1(_) => 1,
            Stage::Stage2(_) => 2,
        }
    }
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
    /// Resolve the owner loses when this creature is knocked out: 1 for a
    /// basic, 2 for a stage 1, 3 for a stage 2.
    pub fn knockout_value(&self) -> u32 {
        self.stage.level() + 1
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
    /// Deal this much damage to each of the opponent's benched creatures
    /// (weakness/resistance do not apply to bench damage).
    BenchDamage(u32),
    /// The defending creature becomes poisoned.
    Poison,
    /// The defending creature is stunned: it can't attack next turn.
    Stun,
    /// The attacker takes this much damage too.
    Recoil(u32),
    /// This much more damage for each energy attached to the attacker.
    PerEnergy(u32),
    /// This much more damage if the defender already has damage on it.
    Finisher(u32),
    /// Attach up to this many energy from your discard pile to the attacker.
    Recharge(u32),
    /// Discard this many energy from the defending creature.
    Disrupt(u32),
}

impl AttackEffect {
    /// Full rules text, for tooltips and the log.
    pub fn describe(self) -> Option<String> {
        Some(match self {
            AttackEffect::None => return None,
            AttackEffect::DiscardEnergy(n) => format!("Discard {n} energy from this creature."),
            AttackEffect::HealSelf(n) => format!("Heal {n} damage from this creature."),
            AttackEffect::Draw(n) => format!("Draw {n} card(s)."),
            AttackEffect::BenchDamage(n) => format!("{n} damage to each enemy benched creature."),
            AttackEffect::Poison => "The defending creature is now poisoned.".into(),
            AttackEffect::Stun => "The defending creature can't attack next turn.".into(),
            AttackEffect::Recoil(n) => format!("This creature also takes {n} damage."),
            AttackEffect::PerEnergy(n) => format!("+{n} for each energy on this creature."),
            AttackEffect::Finisher(n) => format!("+{n} if the defender is already damaged."),
            AttackEffect::Recharge(n) => {
                format!("Attach up to {n} energy from your discard to this.")
            }
            AttackEffect::Disrupt(n) => format!("Discard {n} energy from the defender."),
        })
    }

    /// A few words that fit under an attack on the card face.
    pub fn short(self) -> Option<String> {
        Some(match self {
            AttackEffect::None => return None,
            AttackEffect::DiscardEnergy(n) => format!("discard {n} energy"),
            AttackEffect::HealSelf(n) => format!("heal {n}"),
            AttackEffect::Draw(n) => format!("draw {n}"),
            AttackEffect::BenchDamage(n) => format!("{n} to bench"),
            AttackEffect::Poison => "poison".into(),
            AttackEffect::Stun => "stun".into(),
            AttackEffect::Recoil(n) => format!("{n} to self"),
            AttackEffect::PerEnergy(n) => format!("+{n}/energy"),
            AttackEffect::Finisher(n) => format!("+{n} if damaged"),
            AttackEffect::Recharge(n) => format!("recharge {n}"),
            AttackEffect::Disrupt(n) => format!("foe -{n} energy"),
        })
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
    /// One of the opponent's benched creatures.
    OpponentBench,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrainerEffect {
    /// Heal the target.
    Heal(u32),
    /// Remove special conditions from the target and heal it.
    Cure(u32),
    /// Heal each of your creatures.
    HealAll(u32),
    Draw(u32),
    /// Shuffle your hand into your deck, then draw this many.
    Refresh(u32),
    /// Swap the active creature with the targeted bench creature for free.
    SwitchActive,
    /// Swap the opponent's active with the targeted opponent bench creature.
    PullOpponent,
    /// Discard an energy from the opponent's active creature.
    DiscardOpponentEnergy,
    /// Attach up to this many energy from the discard pile to the target.
    RecoverEnergy(u32),
    /// Take the first basic creature from the top of your deck into your
    /// hand, then shuffle.
    SearchBasic,
    /// Take a card from your deck that evolves from the target into your
    /// hand, then shuffle.
    SearchEvolution,
    /// Take up to this many basic energy from your deck into your hand, then
    /// shuffle.
    SearchEnergy(u32),
    /// Your attacks this turn do this much more damage to the opponent's
    /// active creature.
    DamageBoost(u32),
    /// Put the most recently discarded basic creature onto your bench.
    Revive,
}

#[derive(Debug)]
pub struct TrainerDef {
    pub class: TrainerClass,
    pub targeting: Targeting,
    pub effect: TrainerEffect,
    pub text: &'static str,
}

// ---------------------------------------------------------------------------
// Definition helpers
// ---------------------------------------------------------------------------

/// `atk!("Name", [cost pips], damage)` or `atk!("Name", [cost], damage, Effect)`.
macro_rules! atk {
    ($name:literal, [$($pip:ident),*], $dmg:literal) => {
        Attack { name: $name, cost: &[$($pip),*], damage: $dmg, effect: AttackEffect::None }
    };
    ($name:literal, [$($pip:ident),*], $dmg:literal, $($effect:tt)+) => {
        Attack { name: $name, cost: &[$($pip),*], damage: $dmg, effect: AttackEffect::$($effect)+ }
    };
}

/// A creature card definition.
macro_rules! creature {
    (
        $name:literal, $element:ident, hp $hp:literal, $stage:expr,
        weak $weak:expr, resist $resist:expr, retreat $retreat:literal,
        [$($attack:expr),+ $(,)?] $(,)?
    ) => {
        CardDef {
            name: $name,
            kind: CardKind::Creature(CreatureDef {
                element: $element,
                hp: $hp,
                stage: $stage,
                attacks: &[$($attack),+],
                weakness: $weak,
                resistance: $resist,
                retreat: $retreat,
            }),
        }
    };
}

/// A trainer card definition.
macro_rules! trainer {
    ($name:literal, $class:ident, $targeting:ident, $effect:expr, $text:literal $(,)?) => {
        CardDef {
            name: $name,
            kind: CardKind::Trainer(TrainerDef {
                class: TrainerClass::$class,
                targeting: Targeting::$targeting,
                effect: $effect,
                text: $text,
            }),
        }
    };
}

use Stage::{Basic, Stage1, Stage2};

// ---------------------------------------------------------------------------
// Fire: hard hitters that burn through their own energy.
// ---------------------------------------------------------------------------

static EMBERKIT: CardDef = creature!(
    "Emberkit", Fire, hp 60, Basic,
    weak Some(Water), resist None, retreat 1,
    [atk!("Scratch", [Neutral], 10), atk!("Flame Lick", [Fire, Neutral], 30)],
);
static BLAZEFANG: CardDef = creature!(
    "Blazefang", Fire, hp 100, Stage1(CardId::Emberkit),
    weak Some(Water), resist None, retreat 2,
    [
        atk!("Fire Fang", [Fire, Neutral], 50),
        atk!("Inferno Rush", [Fire, Fire, Neutral], 100, DiscardEnergy(2)),
    ],
);
static INFERNADON: CardDef = creature!(
    "Infernadon", Fire, hp 160, Stage2(CardId::Blazefang),
    weak Some(Water), resist None, retreat 3,
    [
        atk!("Heat Wave", [Fire, Neutral, Neutral], 60, BenchDamage(20)),
        atk!("Magma Crash", [Fire, Fire, Neutral, Neutral], 160, DiscardEnergy(2)),
    ],
);
static CINDERPAW: CardDef = creature!(
    "Cinderpaw", Fire, hp 60, Basic,
    weak Some(Water), resist None, retreat 1,
    [atk!("Stoke", [Fire], 10, Recharge(1)), atk!("Flare", [Fire, Fire], 40)],
);
static PYRRHAWK: CardDef = creature!(
    "Pyrrhawk", Fire, hp 90, Stage1(CardId::Cinderpaw),
    weak Some(Water), resist None, retreat 1,
    [
        atk!("Wing Attack", [Neutral, Neutral], 30),
        atk!("Scorching Dive", [Fire, Fire, Neutral], 100, Recoil(20)),
    ],
);
static MAGMAURUS: CardDef = creature!(
    "Magmaurus", Fire, hp 110, Basic,
    weak Some(Water), resist Some(Grass), retreat 3,
    [
        atk!("Body Slam", [Neutral, Neutral, Neutral], 50),
        atk!("Eruption", [Fire, Fire, Neutral, Neutral], 120, DiscardEnergy(2)),
    ],
);

// ---------------------------------------------------------------------------
// Water: sturdy, self-healing, and good at stripping energy.
// ---------------------------------------------------------------------------

static PUDDLEFIN: CardDef = creature!(
    "Puddlefin", Water, hp 60, Basic,
    weak Some(Lightning), resist None, retreat 1,
    [atk!("Splash", [Water], 20), atk!("Rinse", [Water, Neutral], 20, HealSelf(20))],
);
static TIDALISK: CardDef = creature!(
    "Tidalisk", Water, hp 100, Stage1(CardId::Puddlefin),
    weak Some(Lightning), resist None, retreat 2,
    [
        atk!("Riptide", [Water, Neutral], 50),
        atk!("Tsunami", [Water, Water, Neutral], 70, BenchDamage(10)),
    ],
);
static LEVIATHORN: CardDef = creature!(
    "Leviathorn", Water, hp 160, Stage2(CardId::Tidalisk),
    weak Some(Lightning), resist None, retreat 3,
    [
        atk!("Undertow", [Water, Neutral, Neutral], 70, Disrupt(1)),
        atk!("Maelstrom", [Water, Water, Neutral, Neutral], 140),
    ],
);
static SHELLBY: CardDef = creature!(
    "Shellby", Water, hp 70, Basic,
    weak Some(Lightning), resist Some(Fire), retreat 2,
    [atk!("Tackle", [Neutral], 10), atk!("Bubble Beam", [Water, Neutral], 20, Stun)],
);
static BASTIOCLAM: CardDef = creature!(
    "Bastioclam", Water, hp 120, Stage1(CardId::Shellby),
    weak Some(Lightning), resist Some(Fire), retreat 3,
    [
        atk!("Clamp", [Water, Neutral], 40),
        atk!("Pearl Cannon", [Water, Water, Neutral, Neutral], 110),
    ],
);
static FROSTRAY: CardDef = creature!(
    "Frostray", Water, hp 80, Basic,
    weak Some(Lightning), resist None, retreat 1,
    [
        atk!("Chill", [Water, Neutral], 20, Disrupt(1)),
        atk!("Glacier Beam", [Water, Water, Neutral], 60),
    ],
);

// ---------------------------------------------------------------------------
// Grass: poison, healing and big health pools.
// ---------------------------------------------------------------------------

static SPROUTLING: CardDef = creature!(
    "Sproutling", Grass, hp 70, Basic,
    weak Some(Fire), resist Some(Water), retreat 1,
    [atk!("Vine Whip", [Grass], 20), atk!("Absorb", [Grass, Neutral], 20, HealSelf(20))],
);
static THORNWARDEN: CardDef = creature!(
    "Thornwarden", Grass, hp 110, Stage1(CardId::Sproutling),
    weak Some(Fire), resist Some(Water), retreat 2,
    [
        atk!("Bramble", [Grass, Neutral], 40, Draw(1)),
        atk!("Thorn Volley", [Grass, Grass, Neutral], 70, BenchDamage(10)),
    ],
);
static ELDEROAK: CardDef = creature!(
    "Elderoak", Grass, hp 170, Stage2(CardId::Thornwarden),
    weak Some(Fire), resist Some(Water), retreat 4,
    [
        atk!("Root Drain", [Grass, Neutral, Neutral], 70, HealSelf(30)),
        atk!("Ancient Wrath", [Grass, Grass, Neutral, Neutral], 140),
    ],
);
static SPORELING: CardDef = creature!(
    "Sporeling", Grass, hp 50, Basic,
    weak Some(Fire), resist None, retreat 1,
    [atk!("Toxic Spores", [Grass], 10, Poison), atk!("Headbutt", [Grass, Neutral], 30)],
);
static FUNGAROTH: CardDef = creature!(
    "Fungaroth", Grass, hp 100, Stage1(CardId::Sporeling),
    weak Some(Fire), resist None, retreat 2,
    [
        atk!("Venom Cloud", [Grass, Neutral], 30, Poison),
        atk!("Rot Bite", [Grass, Grass, Neutral], 50, Finisher(50)),
    ],
);
static MOSSBACK: CardDef = creature!(
    "Mossback", Grass, hp 100, Basic,
    weak Some(Fire), resist Some(Water), retreat 3,
    [
        atk!("Headbutt", [Neutral, Neutral], 30),
        atk!("Overgrowth", [Grass, Grass, Neutral], 60, HealSelf(30)),
    ],
);

// ---------------------------------------------------------------------------
// Lightning: fast, fragile, stuns and scales with energy.
// ---------------------------------------------------------------------------

static VOLTWISP: CardDef = creature!(
    "Voltwisp", Lightning, hp 50, Basic,
    weak Some(Earth), resist None, retreat 0,
    [atk!("Zap", [Lightning], 20), atk!("Static Jolt", [Lightning, Neutral], 20, Stun)],
);
static STORMCALLER: CardDef = creature!(
    "Stormcaller", Lightning, hp 90, Stage1(CardId::Voltwisp),
    weak Some(Earth), resist None, retreat 1,
    [
        atk!("Chain Bolt", [Lightning, Neutral], 40, BenchDamage(10)),
        atk!("Thunderclap", [Lightning, Lightning, Neutral], 100, DiscardEnergy(1)),
    ],
);
static TEMPESTRAL: CardDef = creature!(
    "Tempestral", Lightning, hp 140, Stage2(CardId::Stormcaller),
    weak Some(Earth), resist None, retreat 2,
    [
        atk!("Static Field", [Lightning, Neutral, Neutral], 50, Stun),
        atk!("Judgment Bolt", [Lightning, Lightning, Neutral, Neutral], 160, DiscardEnergy(2)),
    ],
);
static SPARKIT: CardDef = creature!(
    "Sparkit", Lightning, hp 60, Basic,
    weak Some(Earth), resist None, retreat 1,
    [atk!("Crackle", [Neutral], 10), atk!("Overload", [Lightning, Neutral], 20, PerEnergy(10))],
);
static AMPEREEL: CardDef = creature!(
    "Ampereel", Lightning, hp 100, Stage1(CardId::Sparkit),
    weak Some(Earth), resist None, retreat 1,
    [
        atk!("Tail Whip", [Neutral, Neutral], 30),
        atk!("Voltaic Surge", [Lightning, Lightning, Neutral], 30, PerEnergy(20)),
    ],
);
static THUNDERHOOF: CardDef = creature!(
    "Thunderhoof", Lightning, hp 100, Basic,
    weak Some(Earth), resist None, retreat 2,
    [
        atk!("Stampede", [Lightning, Neutral, Neutral], 60),
        atk!("Thunder Charge", [Lightning, Lightning, Neutral, Neutral], 120, Recoil(30)),
    ],
);

// ---------------------------------------------------------------------------
// Earth: the toughest bodies, slow, and great at finishing hurt targets.
// ---------------------------------------------------------------------------

static PEBBLET: CardDef = creature!(
    "Pebblet", Earth, hp 80, Basic,
    weak Some(Grass), resist Some(Lightning), retreat 2,
    [atk!("Tackle", [Neutral, Neutral], 20), atk!("Rock Throw", [Earth, Neutral], 30)],
);
static CRAGMAW: CardDef = creature!(
    "Cragmaw", Earth, hp 120, Stage1(CardId::Pebblet),
    weak Some(Grass), resist Some(Lightning), retreat 3,
    [
        atk!("Landslide", [Earth, Neutral, Neutral], 70),
        atk!("Crush", [Earth, Earth, Neutral, Neutral], 120),
    ],
);
static TITANOLITH: CardDef = creature!(
    "Titanolith", Earth, hp 180, Stage2(CardId::Cragmaw),
    weak Some(Grass), resist Some(Lightning), retreat 4,
    [
        atk!("Tremor", [Earth, Neutral, Neutral], 60, BenchDamage(20)),
        atk!("Colossal Slam", [Earth, Earth, Neutral, Neutral], 160),
    ],
);
static MOLEKIN: CardDef = creature!(
    "Molekin", Earth, hp 60, Basic,
    weak Some(Grass), resist None, retreat 1,
    [atk!("Dig", [Earth], 20), atk!("Ambush", [Earth, Neutral], 20, Finisher(30))],
);
static TALONITE: CardDef = creature!(
    "Talonite", Earth, hp 100, Stage1(CardId::Molekin),
    weak Some(Grass), resist None, retreat 2,
    [
        atk!("Gouge", [Earth, Neutral], 40),
        atk!("Fissure", [Earth, Earth, Neutral], 60, Finisher(60)),
    ],
);
static BOULDERBACK: CardDef = creature!(
    "Boulderback", Earth, hp 120, Basic,
    weak Some(Grass), resist Some(Lightning), retreat 4,
    [
        atk!("Heavy Tackle", [Neutral, Neutral, Neutral], 50),
        atk!("Rockslide", [Earth, Earth, Neutral, Neutral], 90, BenchDamage(10)),
    ],
);

// ---------------------------------------------------------------------------
// Neutral: fit in any deck, but never hit a weakness.
// ---------------------------------------------------------------------------

static SCAMPERPUP: CardDef = creature!(
    "Scamperpup", Neutral, hp 60, Basic,
    weak Some(Earth), resist None, retreat 1,
    [atk!("Nibble", [Neutral], 20), atk!("Fetch", [Neutral, Neutral], 30, Draw(1))],
);
static BARKHOUND: CardDef = creature!(
    "Barkhound", Neutral, hp 100, Stage1(CardId::Scamperpup),
    weak Some(Earth), resist None, retreat 1,
    [atk!("Bite", [Neutral, Neutral], 50), atk!("Crunch", [Neutral, Neutral, Neutral], 90)],
);
static HOARDLING: CardDef = creature!(
    "Hoardling", Neutral, hp 70, Basic,
    weak Some(Earth), resist None, retreat 2,
    [atk!("Pilfer", [Neutral], 10, Draw(1)), atk!("Bite", [Neutral, Neutral, Neutral], 60)],
);
static WANDERWING: CardDef = creature!(
    "Wanderwing", Neutral, hp 60, Basic,
    weak Some(Lightning), resist Some(Earth), retreat 0,
    [atk!("Scout Ahead", [Neutral], 0, Draw(2)), atk!("Wing Slash", [Neutral, Neutral], 40)],
);
static GRIZZLORD: CardDef = creature!(
    "Grizzlord", Neutral, hp 110, Basic,
    weak Some(Earth), resist None, retreat 3,
    [
        atk!("Maul", [Neutral, Neutral, Neutral], 70),
        atk!("Rampage", [Neutral, Neutral, Neutral, Neutral], 120, Recoil(20)),
    ],
);

// ---------------------------------------------------------------------------
// Energy
// ---------------------------------------------------------------------------

static FIRE_ENERGY: CardDef = CardDef {
    name: "Fire Energy",
    kind: CardKind::Energy(Fire),
};
static WATER_ENERGY: CardDef = CardDef {
    name: "Water Energy",
    kind: CardKind::Energy(Water),
};
static GRASS_ENERGY: CardDef = CardDef {
    name: "Grass Energy",
    kind: CardKind::Energy(Grass),
};
static LIGHTNING_ENERGY: CardDef = CardDef {
    name: "Lightning Energy",
    kind: CardKind::Energy(Lightning),
};
static EARTH_ENERGY: CardDef = CardDef {
    name: "Earth Energy",
    kind: CardKind::Energy(Earth),
};

// ---------------------------------------------------------------------------
// Trainers
// ---------------------------------------------------------------------------

static POTION: CardDef = trainer!(
    "Potion",
    Item,
    OwnCreature,
    TrainerEffect::Heal(30),
    "Heal 30 damage from one of your creatures.",
);
static REMEDY: CardDef = trainer!(
    "Remedy",
    Item,
    OwnCreature,
    TrainerEffect::Cure(20),
    "Cure poison and stun on one of your creatures and heal 20 damage from it.",
);
static QUICK_DRAW: CardDef = trainer!(
    "Quick Draw",
    Item,
    None,
    TrainerEffect::Draw(2),
    "Draw 2 cards.",
);
static SWITCH: CardDef = trainer!(
    "Switch",
    Item,
    OwnBench,
    TrainerEffect::SwitchActive,
    "Swap your active creature with a benched one. No retreat cost.",
);
static SABOTAGE: CardDef = trainer!(
    "Sabotage",
    Item,
    None,
    TrainerEffect::DiscardOpponentEnergy,
    "Discard an energy from your opponent's active creature.",
);
static TRAIL_MAP: CardDef = trainer!(
    "Trail Map",
    Item,
    None,
    TrainerEffect::SearchBasic,
    "Take the first basic creature from the top of your deck into your hand. Shuffle.",
);
static GROWTH_CHARM: CardDef = trainer!(
    "Growth Charm",
    Item,
    OwnCreature,
    TrainerEffect::SearchEvolution,
    "Take a card that evolves from one of your creatures from your deck into your hand. Shuffle.",
);
static ENERGY_POUCH: CardDef = trainer!(
    "Energy Pouch",
    Item,
    None,
    TrainerEffect::SearchEnergy(2),
    "Take the first 2 basic energy from the top of your deck into your hand. Shuffle.",
);
static BATTLE_CRY: CardDef = trainer!(
    "Battle Cry",
    Item,
    None,
    TrainerEffect::DamageBoost(20),
    "This turn, your attacks do 20 more damage to the opponent's active creature.",
);
static SECOND_WIND: CardDef = trainer!(
    "Second Wind",
    Item,
    None,
    TrainerEffect::Revive,
    "Put the basic creature most recently put in your discard pile onto your bench.",
);
static FIELD_RESEARCHER: CardDef = trainer!(
    "Field Researcher",
    Supporter,
    None,
    TrainerEffect::Draw(3),
    "Draw 3 cards.",
);
static FRESH_START: CardDef = trainer!(
    "Fresh Start",
    Supporter,
    None,
    TrainerEffect::Refresh(5),
    "Shuffle your hand into your deck, then draw 5 cards.",
);
static TAUNTING_HORN: CardDef = trainer!(
    "Taunting Horn",
    Supporter,
    OpponentBench,
    TrainerEffect::PullOpponent,
    "Swap your opponent's active creature with one of their benched creatures.",
);
static ENERGY_RECYCLER: CardDef = trainer!(
    "Energy Recycler",
    Supporter,
    OwnCreature,
    TrainerEffect::RecoverEnergy(2),
    "Attach up to 2 energy from your discard pile to one of your creatures.",
);
static FIELD_MEDIC: CardDef = trainer!(
    "Field Medic",
    Supporter,
    None,
    TrainerEffect::HealAll(30),
    "Heal 30 damage from each of your creatures.",
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evolutions_chain_by_stage_and_element() {
        for &id in CardId::ALL {
            let Some(c) = id.def().creature() else {
                continue;
            };
            if let Some(from) = c.stage.evolves_from() {
                let base = from.def().creature().expect("evolves from a creature");
                assert_eq!(base.stage.level() + 1, c.stage.level(), "{id:?}");
                assert_eq!(base.element, c.element, "{id:?}");
            }
            assert!(!c.attacks.is_empty() && c.attacks.len() <= 2, "{id:?}");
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

    #[test]
    fn keys_are_unique_and_roundtrip() {
        let mut keys: Vec<String> = CardId::ALL.iter().map(|id| id.key()).collect();
        for &id in CardId::ALL {
            assert_eq!(CardId::from_key(&id.key()), Some(id));
        }
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), CardId::ALL.len());
    }
}
