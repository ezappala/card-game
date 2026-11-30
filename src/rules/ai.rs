//! A simple greedy opponent.
//!
//! The AI picks one action at a time so the presentation layer can animate
//! each step. Priorities, highest first:
//!
//! 1. Promote the healthiest benched creature when forced to.
//! 2. Evolve (active first), bench basics, attach energy where it unlocks the
//!    most damage, play helpful trainers.
//! 3. Pitch every card it has no other use for (the hand is discarded at
//!    cleanup anyway, so pitching leftovers is free) and buy the most
//!    expensive card it can afford *that fits its deck* (trainers, neutral
//!    creatures, and creatures/energy of elements it already plays).
//! 4. Attack with the hardest-hitting affordable attack, otherwise end turn.

use super::{
    battle::{Action, BattleState, CardUid, PlayerIdx, Slot, opponent_of},
    card::{CardKind, TrainerEffect},
    element::{Element, missing},
};

/// Chooses the next action for whoever must act. Returns `None` if the battle
/// is over.
pub fn choose_action(state: &BattleState) -> Option<Action> {
    let p = state.actor()?;
    let legal = state.legal_actions();
    if legal.is_empty() {
        return None;
    }

    if state.pending.is_some() {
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

    // Before pitching, attack-enabling plays are done. Pitch leftovers, but
    // keep the hand if no purchase would become affordable.
    let pitchable: Vec<Action> = legal
        .iter()
        .copied()
        .filter(|a| matches!(a, Action::Pitch { .. }))
        .collect();
    let coins = state.players[p].coins;
    let potential = coins + pitchable.len() as u32;
    // The priciest card reachable by pitching everything left.
    let elements = deck_elements(state, p);
    let goal = state
        .market
        .row
        .iter()
        .enumerate()
        .filter_map(|(slot, c)| c.map(|c| (c, slot)))
        .filter(|&(c, _)| fits_deck(state, c, &elements))
        .map(|(c, slot)| (state.card(c).def().cost, slot))
        .filter(|(cost, _)| *cost <= potential)
        .max_by_key(|(cost, _)| *cost);
    if let Some((cost, slot)) = goal {
        if coins >= cost {
            return Some(Action::Buy { slot });
        }
        if let Some(first) = pitchable.first() {
            return Some(*first);
        }
    }

    // Retreat a badly damaged active if a healthier benched creature exists.
    if let Some(a) = sensible_retreat(state, p, &legal) {
        return Some(a);
    }

    if let Some(a) = best_attack(state, p, &legal) {
        return Some(a);
    }

    Some(Action::EndTurn)
}

/// Elements of the creatures this player owns anywhere.
fn deck_elements(state: &BattleState, p: PlayerIdx) -> Vec<Element> {
    let me = &state.players[p];
    let mut out: Vec<Element> = me
        .deck
        .iter()
        .chain(&me.hand)
        .chain(&me.discard)
        .chain(&me.played)
        .copied()
        .chain(
            me.slots()
                .into_iter()
                .flat_map(|s| me.slot(s).expect("listed").stack.clone()),
        )
        .filter_map(|c| state.card(c).def().creature().map(|c| c.element))
        .filter(|&e| e != Element::Neutral)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Whether buying `card` is consistent with a deck playing `elements`.
fn fits_deck(state: &BattleState, card: CardUid, elements: &[Element]) -> bool {
    match &state.card(card).def().kind {
        CardKind::Trainer(_) => true,
        CardKind::Energy(e) => elements.contains(e),
        CardKind::Creature(c) => c.element == Element::Neutral || elements.contains(&c.element),
    }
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
            let fills = need
                .iter()
                .any(|&e| e == element || e == super::element::Element::Neutral);
            if !fills {
                return None;
            }
            let score = if target == Slot::Active { 10 } else { 5 } - need.len() as i32;
            Some((score, a))
        })
        .max_by_key(|(s, _)| *s)
        .map(|(_, a)| a)
}

fn useful_trainer(state: &BattleState, p: PlayerIdx, legal: &[Action]) -> Option<Action> {
    legal.iter().copied().find(|a| {
        let Action::PlayTrainer { card, target } = *a else {
            return false;
        };
        let CardKind::Trainer(t) = &state.card(card).def().kind else {
            return false;
        };
        match t.effect {
            TrainerEffect::Heal(_) => target
                .and_then(|s| state.players[p].slot(s))
                .is_some_and(|ip| ip.damage >= 30),
            TrainerEffect::SwitchActive => false,
            TrainerEffect::RecoverEnergy(_) => target == Some(Slot::Active),
            TrainerEffect::Draw(_)
            | TrainerEffect::GainCoins(_)
            | TrainerEffect::CoinsAndDraw(..)
            | TrainerEffect::DiscardOpponentEnergy => true,
        }
    })
}

fn sensible_retreat(state: &BattleState, p: PlayerIdx, legal: &[Action]) -> Option<Action> {
    let active_hp = state.hp_left(p, Slot::Active)?;
    if active_hp > 20 || state.can_afford_attack(p, 0) {
        return None;
    }
    legal
        .iter()
        .copied()
        .filter_map(|a| match a {
            Action::Retreat { bench } => state.hp_left(p, Slot::Bench(bench)).map(|hp| (hp, a)),
            _ => None,
        })
        .filter(|(hp, _)| *hp > active_hp)
        .max_by_key(|(hp, _)| *hp)
        .map(|(_, a)| a)
}

fn best_attack(state: &BattleState, p: PlayerIdx, legal: &[Action]) -> Option<Action> {
    let active = state.players[p].active.as_ref()?;
    let creature = state.card(active.top()).def().creature()?;
    let defender = state.players[opponent_of(p)]
        .active
        .as_ref()
        .and_then(|d| state.card(d.top()).def().creature());
    legal
        .iter()
        .copied()
        .filter_map(|a| match a {
            Action::Attack { index } => {
                let atk = &creature.attacks[index];
                let (dmg, ..) = BattleState::compute_damage(atk.damage, creature.element, defender);
                // Utility attacks (0 damage) still beat passing.
                Some((dmg * 10 + 1, a))
            }
            _ => None,
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, a)| a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::{
        battle::{Combatant, HUMAN, OPPONENT, STARTING_RESOLVE},
        run::{ENCOUNTERS, market_pool, starter_deck},
    };

    /// Prints AI-vs-AI win rates of the starter deck against each encounter.
    /// Run with `cargo test balance_report -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn balance_report() {
        for enc in &ENCOUNTERS {
            let (mut wins, mut turns) = (0, 0);
            let n = 200;
            for seed in 0..n {
                let (mut b, _) = BattleState::new(
                    Combatant {
                        name: "A".into(),
                        deck: starter_deck(),
                        resolve: STARTING_RESOLVE,
                    },
                    Combatant {
                        name: "B".into(),
                        deck: enc.deck.to_vec(),
                        resolve: enc.resolve,
                    },
                    market_pool(),
                    seed,
                );
                let mut steps = 0;
                while let Some(action) = choose_action(&b) {
                    b.apply(action).unwrap();
                    steps += 1;
                    if steps > 3000 {
                        panic!(
                            "stuck: seed {seed} {} turn {} action {action:?}\n{:#?}",
                            enc.name,
                            b.turn,
                            b.log.iter().rev().take(10).collect::<Vec<_>>()
                        );
                    }
                }
                wins += (b.winner == Some(HUMAN)) as u32;
                turns += b.turn;
            }
            println!(
                "{:<16} starter win rate {:>5.1}%  avg turns {:.1}",
                enc.name,
                100.0 * wins as f32 / n as f32,
                turns as f32 / n as f32
            );
        }
    }

    /// Simulates whole runs (deck growth included) with the AI as the player.
    /// Run with `cargo test run_report -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn run_report() {
        use crate::rules::run::RunState;
        let n = 300;
        let mut reached = [0u32; 4];
        let (mut losses_resolve, mut losses_benched) = (0, 0);
        for seed in 0..n {
            let mut run = RunState::new(seed);
            reached[0] += 1;
            while let Some((mut b, _)) = run.start_battle() {
                while let Some(action) = choose_action(&b) {
                    b.apply(action).unwrap();
                }
                if b.winner != Some(HUMAN) {
                    if b.players[HUMAN].resolve == 0 {
                        losses_resolve += 1;
                    } else {
                        losses_benched += 1;
                    }
                    break;
                }
                run.record_victory(&b.players[HUMAN].bought);
                reached[run.floor] += 1;
                // Draft: prefer creatures, then trainers.
                let mut choices = run.reward_choices();
                choices.sort_by_key(|c| c.def().creature().is_none());
                run.deck.push(choices[0]);
            }
        }
        println!(
            "losses: {losses_resolve} by resolve, {losses_benched} by running out of creatures"
        );
        for (i, enc) in ENCOUNTERS.iter().enumerate() {
            println!(
                "beat {:<16} {:>5.1}% of runs",
                enc.name,
                100.0 * reached[i + 1] as f32 / n as f32
            );
        }
    }

    /// Two AIs play full battles to completion without getting stuck.
    #[test]
    fn ai_mirror_matches_terminate() {
        for (i, enc) in ENCOUNTERS.iter().enumerate() {
            for seed in 0..5u64 {
                let (mut b, _) = BattleState::new(
                    Combatant {
                        name: "A".into(),
                        deck: starter_deck(),
                        resolve: STARTING_RESOLVE,
                    },
                    Combatant {
                        name: "B".into(),
                        deck: enc.deck.to_vec(),
                        resolve: enc.resolve,
                    },
                    market_pool(),
                    seed * 31 + i as u64,
                );
                let mut steps = 0;
                while let Some(action) = choose_action(&b) {
                    b.apply(action)
                        .unwrap_or_else(|e| panic!("AI chose illegal {action:?}: {e}"));
                    steps += 1;
                    assert!(steps < 5000, "battle did not terminate");
                }
                assert!(matches!(b.winner, Some(HUMAN | OPPONENT)));
            }
        }
    }
}
