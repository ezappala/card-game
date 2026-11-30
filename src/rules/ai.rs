//! A simple greedy opponent.
//!
//! The AI picks one action at a time so the presentation layer can animate
//! each step. Priorities, highest first:
//!
//! 1. Promote the healthiest benched creature when forced to.
//! 2. Evolve (active first), bench basics, fetch cards with search trainers.
//! 3. Attach energy where it fills a missing pip (active preferred).
//! 4. Play trainers that help right now (heal, cure, draw while the deck is
//!    healthy, strip energy, pull a weak benched foe into the fight, boost an
//!    attack that's about to happen).
//! 5. Retreat a stunned or nearly dead active.
//! 6. Attack, preferring knockouts (with the mildest drawback), then damage
//!    plus a rough value for side effects; otherwise end the turn.

use super::{
    battle::{Action, BattleState, PlayerIdx, Slot, opponent_of},
    card::{AttackEffect, CardKind, TrainerEffect},
    element::{Element, missing},
};

/// The AI won't play draw effects that would leave fewer cards than this in
/// its deck, so it doesn't deck itself out.
const DECK_RESERVE: usize = 6;

/// Chooses the next action for whoever must act. Returns `None` if the battle
/// is over.
pub fn choose_action(state: &BattleState) -> Option<Action> {
    let p = state.actor()?;
    let legal = state.legal_actions();
    if legal.is_empty() {
        return None;
    }

    if state.promoting().is_some() {
        return legal.into_iter().max_by_key(|a| match *a {
            Action::Promote { bench } => state.hp_left(p, Slot::Bench(bench)).unwrap_or(0),
            _ => 0,
        });
    }

    // Evolve, preferring the active creature.
    if let Some(a) = legal
        .iter()
        .copied()
        .filter(|a| matches!(a, Action::Evolve { .. }))
        .min_by_key(|a| match a {
            Action::Evolve {
                target: Slot::Active,
                ..
            } => 0,
            _ => 1,
        })
    {
        return Some(a);
    }

    if let Some(a) = legal
        .iter()
        .copied()
        .find(|a| matches!(a, Action::PlayBasic { .. }))
    {
        return Some(a);
    }

    if let Some(a) = best_attachment(state, p, &legal) {
        return Some(a);
    }

    if let Some(a) = useful_trainer(state, p, &legal) {
        return Some(a);
    }

    if let Some(a) = sensible_retreat(state, p, &legal) {
        return Some(a);
    }

    if let Some(a) = best_attack(state, p, &legal) {
        return Some(a);
    }

    Some(Action::EndTurn)
}

fn best_attachment(state: &BattleState, p: PlayerIdx, legal: &[Action]) -> Option<Action> {
    // Score: how many missing pips (for the strongest attack) this energy fills,
    // with a bonus for the active creature.
    legal
        .iter()
        .copied()
        .filter_map(|a| {
            let Action::AttachEnergy { card, target } = a else {
                return None;
            };
            let element = state.card(card).def().energy()?;
            let ip = state.players[p].slot(target)?;
            let creature = state.card(ip.top()).def().creature()?;
            let attached = state.energy_elements(p, target);
            let need = creature
                .attacks
                .iter()
                .rev()
                .map(|atk| missing(atk.cost, &attached))
                .find(|m| !m.is_empty())?;
            let fills = need.iter().any(|&e| e == element || e == Element::Neutral);
            if !fills {
                return None;
            }
            let score = if target == Slot::Active { 10 } else { 5 } - need.len() as i32;
            Some((score, a))
        })
        .max_by_key(|(s, _)| *s)
        .map(|(_, a)| a)
}

/// Whether `p` will be able to attack this turn.
fn can_attack(state: &BattleState, p: PlayerIdx) -> bool {
    (0..2).any(|index| state.validate(Action::Attack { index }).is_ok()) && state.actor() == Some(p)
}

/// The most damage `p`'s active can deal right now.
fn best_damage(state: &BattleState, p: PlayerIdx) -> u32 {
    (0..2)
        .filter(|&index| state.validate(Action::Attack { index }).is_ok())
        .filter_map(|index| state.attack_preview(p, index))
        .map(|d| d.damage)
        .max()
        .unwrap_or(0)
}

fn useful_trainer(state: &BattleState, p: PlayerIdx, legal: &[Action]) -> Option<Action> {
    let me = &state.players[p];
    let o = opponent_of(p);
    let deck_ok = |n: u32| me.deck.len() >= DECK_RESERVE + n as usize;
    legal.iter().copied().find(|a| {
        let Action::PlayTrainer { card, target } = *a else {
            return false;
        };
        let CardKind::Trainer(t) = &state.card(card).def().kind else {
            return false;
        };
        let target_ip = target.and_then(|s| me.slot(s));
        match t.effect {
            TrainerEffect::Heal(_) => target_ip.is_some_and(|ip| ip.damage >= 30),
            TrainerEffect::Cure(_) => target_ip.is_some_and(|ip| {
                ip.damage >= 30 || (target == Some(Slot::Active) && !ip.statuses().is_empty())
            }),
            TrainerEffect::HealAll(_) => {
                me.slots()
                    .iter()
                    .filter_map(|&s| me.slot(s))
                    .map(|ip| ip.damage.min(30))
                    .sum::<u32>()
                    >= 50
            }
            TrainerEffect::Draw(n) => deck_ok(n) && me.hand.len() < 7,
            TrainerEffect::Refresh(n) => deck_ok(n) && me.hand.len() <= 2,
            TrainerEffect::SwitchActive => {
                let stuck = me.active.as_ref().is_some_and(|a| a.stunned)
                    || state.hp_left(p, Slot::Active).is_some_and(|hp| hp <= 20);
                stuck
                    && target
                        .and_then(|s| state.hp_left(p, s))
                        .is_some_and(|hp| hp > 30)
            }
            TrainerEffect::PullOpponent => {
                // Drag a benched foe forward if we can knock it out, or at
                // least if it's weaker than the current defender.
                let Some(slot) = target else {
                    return false;
                };
                let (Some(theirs), Some(active)) =
                    (state.hp_left(o, slot), state.hp_left(o, Slot::Active))
                else {
                    return false;
                };
                can_attack(state, p) && theirs < active && best_damage(state, p) >= theirs.min(60)
            }
            TrainerEffect::DiscardOpponentEnergy => true,
            TrainerEffect::RecoverEnergy(_) => target == Some(Slot::Active),
            TrainerEffect::SearchBasic => me.bench.len() < 3,
            TrainerEffect::SearchEvolution => true,
            TrainerEffect::SearchEnergy(n) => {
                deck_ok(n)
                    && !me
                        .hand
                        .iter()
                        .any(|&c| state.card(c).def().energy().is_some())
            }
            TrainerEffect::DamageBoost(_) => can_attack(state, p) && best_damage(state, p) > 0,
            TrainerEffect::Revive => true,
        }
    })
}

fn sensible_retreat(state: &BattleState, p: PlayerIdx, legal: &[Action]) -> Option<Action> {
    let active_hp = state.hp_left(p, Slot::Active)?;
    let stunned = state.players[p].active.as_ref().is_some_and(|a| a.stunned);
    if !stunned && (active_hp > 20 || can_attack(state, p)) {
        return None;
    }
    legal
        .iter()
        .copied()
        .filter_map(|a| match a {
            Action::Retreat { bench } => state.hp_left(p, Slot::Bench(bench)).map(|hp| (hp, a)),
            _ => None,
        })
        .filter(|(hp, _)| stunned || *hp > active_hp)
        .max_by_key(|(hp, _)| *hp)
        .map(|(_, a)| a)
}

fn best_attack(state: &BattleState, p: PlayerIdx, legal: &[Action]) -> Option<Action> {
    let o = opponent_of(p);
    let defender_hp = state.hp_left(o, Slot::Active).unwrap_or(0);
    let me = &state.players[p];
    let active = me.active.as_ref()?;
    let creature = state.card(active.top()).def().creature()?;
    legal
        .iter()
        .copied()
        .filter_map(|a| match a {
            Action::Attack { index } => {
                let dmg = state.attack_preview(p, index)?.damage;
                let ko = dmg >= defender_hp && dmg > 0;
                let value = side_effect_value(state, p, creature.attacks[index].effect, ko);
                // Knockouts first (the cheapest one), then damage plus side
                // effects. Utility attacks still beat passing.
                let score = if ko {
                    10_000 + value
                } else {
                    dmg as i32 + value
                };
                Some((score, a))
            }
            _ => None,
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, a)| a)
}

/// Roughly how many points of damage an attack's side effect is worth.
fn side_effect_value(state: &BattleState, p: PlayerIdx, effect: AttackEffect, ko: bool) -> i32 {
    let o = opponent_of(p);
    let me = &state.players[p];
    let defender = state.players[o].active.as_ref();
    match effect {
        AttackEffect::None | AttackEffect::PerEnergy(_) | AttackEffect::Finisher(_) => 0,
        // Energy is slow to rebuild: each one lost costs about a turn's poke.
        AttackEffect::DiscardEnergy(n) => -25 * n as i32,
        AttackEffect::Recoil(n) => {
            let hp = state.hp_left(p, Slot::Active).unwrap_or(0);
            if n >= hp { -200 } else { -(n as i32) / 2 }
        }
        AttackEffect::HealSelf(n) => me.active.as_ref().map_or(0, |a| a.damage.min(n)) as i32,
        AttackEffect::Draw(n) if me.deck.len() > DECK_RESERVE => 8 * n as i32,
        AttackEffect::Draw(_) => -20,
        AttackEffect::BenchDamage(n) => (n as usize * state.players[o].bench.len()) as i32,
        AttackEffect::Poison if !ko && defender.is_some_and(|d| !d.poisoned) => 25,
        AttackEffect::Stun if !ko && defender.is_some_and(|d| !d.stunned) => 25,
        AttackEffect::Poison | AttackEffect::Stun => 0,
        AttackEffect::Recharge(n) => 15 * n as i32,
        AttackEffect::Disrupt(n) if !ko => {
            20 * n.min(defender.map_or(0, |d| d.energy.len() as u32)) as i32
        }
        AttackEffect::Disrupt(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{
        battle::{Combatant, HUMAN, OPPONENT, STARTING_RESOLVE, WinReason},
        deck::{Deck, PREBUILT},
        run::{ENCOUNTERS, RunState},
    };

    /// Plays one AI-vs-AI battle to completion and returns it.
    fn play(a: &Deck, b: &Deck, b_resolve: u32, seed: u64) -> BattleState {
        let (mut state, _) = BattleState::new(
            Combatant {
                name: "A".into(),
                deck: a.cards.clone(),
                resolve: STARTING_RESOLVE,
            },
            Combatant {
                name: "B".into(),
                deck: b.cards.clone(),
                resolve: b_resolve,
            },
            seed,
        );
        let mut steps = 0;
        while let Some(action) = choose_action(&state) {
            state
                .apply(action)
                .unwrap_or_else(|e| panic!("AI chose illegal {action:?}: {e}"));
            steps += 1;
            assert!(
                steps < 5000,
                "stuck: seed {seed} turn {}\n{:#?}",
                state.turn,
                state.log.iter().rev().take(10).collect::<Vec<_>>()
            );
        }
        state
    }

    /// Prints AI-vs-AI win rates of every prebuilt deck against each
    /// encounter, and the prebuilt decks against each other.
    /// Run with `cargo test balance_report -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn balance_report() {
        let n = 200;
        print!("{:<14}", "deck \\ foe");
        for enc in &ENCOUNTERS {
            print!("{:>14}", &enc.name[..enc.name.len().min(13)]);
        }
        println!("   avg turns");
        for pre in &PREBUILT {
            print!("{:<14}", pre.name);
            let mut turns = 0;
            for enc in &ENCOUNTERS {
                let mut wins = 0;
                for seed in 0..n {
                    let b = play(&pre.deck(), &enc.deck(), enc.resolve, seed);
                    wins += u32::from(b.winner == Some(HUMAN));
                    turns += b.turn;
                }
                print!("{:>13.0}%", 100.0 * wins as f32 / n as f32);
            }
            println!(
                "   {:.1}",
                turns as f32 / (n as usize * ENCOUNTERS.len()) as f32
            );
        }

        println!("\nPrebuilt mirror matrix (row deck's win rate, equal resolve):");
        print!("{:<14}", "");
        for pre in &PREBUILT {
            print!("{:>12}", pre.name);
        }
        println!();
        let mut reasons = [0u32; 4];
        for a in &PREBUILT {
            print!("{:<14}", a.name);
            for b in &PREBUILT {
                let mut wins = 0;
                for seed in 0..n {
                    let s = play(&a.deck(), &b.deck(), STARTING_RESOLVE, seed);
                    wins += u32::from(s.winner == Some(HUMAN));
                    reasons[match s.win_reason {
                        Some(WinReason::Resolve) => 0,
                        Some(WinReason::NoCreatures) => 1,
                        Some(WinReason::DeckOut) => 2,
                        _ => 3,
                    }] += 1;
                }
                print!("{:>11.0}%", 100.0 * wins as f32 / n as f32);
            }
            println!();
        }
        println!(
            "endings: {} resolve, {} no creatures, {} deck out, {} turn limit",
            reasons[0], reasons[1], reasons[2], reasons[3]
        );
    }

    /// Simulates whole gauntlets with each prebuilt deck, with loss reasons.
    /// Run with `cargo test run_report -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn run_report() {
        let n = 300;
        for pre in &PREBUILT {
            let mut reached = [0u32; ENCOUNTERS.len() + 1];
            let mut reasons = [0u32; 4];
            for seed in 0..n {
                let mut run = RunState::new(pre.deck(), seed);
                reached[0] += 1;
                while let Some((mut b, _)) = run.start_battle() {
                    while let Some(action) = choose_action(&b) {
                        b.apply(action).unwrap();
                    }
                    if b.winner != Some(HUMAN) {
                        reasons[match b.win_reason {
                            Some(WinReason::Resolve) => 0,
                            Some(WinReason::NoCreatures) => 1,
                            Some(WinReason::DeckOut) => 2,
                            _ => 3,
                        }] += 1;
                        break;
                    }
                    run.record_victory();
                    reached[run.floor] += 1;
                }
            }
            let pct: Vec<String> = reached[1..]
                .iter()
                .map(|&r| format!("{:>4.0}%", 100.0 * r as f32 / n as f32))
                .collect();
            println!(
                "{:<12} beat floor 1..5: {}   losses: {} resolve, {} no creatures, {} deck out, {} turn limit",
                pre.name,
                pct.join(" "),
                reasons[0],
                reasons[1],
                reasons[2],
                reasons[3]
            );
        }
    }

    /// Two AIs play full battles to completion without getting stuck or
    /// choosing illegal actions, for every prebuilt deck vs every encounter.
    #[test]
    fn ai_battles_terminate() {
        for (i, enc) in ENCOUNTERS.iter().enumerate() {
            for (j, pre) in PREBUILT.iter().enumerate() {
                for seed in 0..3u64 {
                    let b = play(
                        &pre.deck(),
                        &enc.deck(),
                        enc.resolve,
                        seed * 31 + (i * 7 + j) as u64,
                    );
                    assert!(matches!(b.winner, Some(HUMAN | OPPONENT)));
                }
            }
        }
    }

    /// Win rate of the prebuilt decks (pooled) against each encounter at
    /// several resolve values, for tuning encounter difficulty.
    /// Run with `cargo test resolve_sweep -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn resolve_sweep() {
        for enc in &ENCOUNTERS {
            print!("{:<22}", enc.name);
            for resolve in 2..=8 {
                let (mut wins, mut games) = (0, 0);
                for pre in &PREBUILT {
                    for seed in 0..150 {
                        let b = play(&pre.deck(), &enc.deck(), resolve, seed);
                        wins += u32::from(b.winner == Some(HUMAN));
                        games += 1;
                    }
                }
                print!("  r{resolve}:{:>3.0}%", 100.0 * wins as f32 / games as f32);
            }
            println!();
        }
    }
}
