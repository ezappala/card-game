//! Elemental types and energy-cost matching.

use std::fmt;

/// The elemental type of a creature, an energy card, or an attack cost pip.
///
/// [`Element::Neutral`] doubles as the "colorless" cost: a neutral pip in an
/// attack cost can be paid with energy of any element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Element {
    Fire,
    Water,
    Grass,
    Lightning,
    Earth,
    Neutral,
}

impl Element {
    /// Every element, in display order.
    pub const ALL: [Element; 6] = [
        Element::Fire,
        Element::Water,
        Element::Grass,
        Element::Lightning,
        Element::Earth,
        Element::Neutral,
    ];

    /// Single-letter abbreviation used on cost pips.
    pub fn glyph(self) -> char {
        match self {
            Element::Fire => 'F',
            Element::Water => 'W',
            Element::Grass => 'G',
            Element::Lightning => 'L',
            Element::Earth => 'E',
            Element::Neutral => 'C',
        }
    }

    /// The element this element is strong against (deals double damage to
    /// creatures whose weakness is this element). Purely informational; the
    /// authoritative weakness lives on each creature card.
    pub fn natural_prey(self) -> Option<Element> {
        match self {
            Element::Fire => Some(Element::Grass),
            Element::Water => Some(Element::Fire),
            Element::Grass => Some(Element::Earth),
            Element::Lightning => Some(Element::Water),
            Element::Earth => Some(Element::Lightning),
            Element::Neutral => None,
        }
    }
}

impl fmt::Display for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Element::Fire => "Fire",
            Element::Water => "Water",
            Element::Grass => "Grass",
            Element::Lightning => "Lightning",
            Element::Earth => "Earth",
            Element::Neutral => "Neutral",
        };
        f.write_str(s)
    }
}

/// Returns true if the `attached` energy can pay for `cost`.
///
/// Typed pips must be paid by energy of exactly that element; neutral pips
/// can be paid by any leftover energy.
pub fn can_pay(cost: &[Element], attached: &[Element]) -> bool {
    let mut pool: Vec<Element> = attached.to_vec();
    let mut neutral_needed = 0;
    for &pip in cost {
        if pip == Element::Neutral {
            neutral_needed += 1;
            continue;
        }
        match pool.iter().position(|&e| e == pip) {
            Some(i) => {
                pool.swap_remove(i);
            }
            None => return false,
        }
    }
    pool.len() >= neutral_needed
}

/// How many more energy (and of which element, `Neutral` meaning "any") are
/// needed before `attached` can pay `cost`. Used by the AI to decide where to
/// attach energy.
pub fn missing(cost: &[Element], attached: &[Element]) -> Vec<Element> {
    let mut pool: Vec<Element> = attached.to_vec();
    let mut out = Vec::new();
    let mut neutral_needed = 0;
    for &pip in cost {
        if pip == Element::Neutral {
            neutral_needed += 1;
            continue;
        }
        match pool.iter().position(|&e| e == pip) {
            Some(i) => {
                pool.swap_remove(i);
            }
            None => out.push(pip),
        }
    }
    for _ in pool.len()..neutral_needed {
        out.push(Element::Neutral);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Element::*;

    #[test]
    fn typed_cost_requires_matching_energy() {
        assert!(can_pay(&[Fire], &[Fire]));
        assert!(!can_pay(&[Fire], &[Water]));
        assert!(!can_pay(&[Fire, Fire], &[Fire]));
    }

    #[test]
    fn neutral_cost_accepts_anything() {
        assert!(can_pay(&[Neutral], &[Water]));
        assert!(can_pay(&[Fire, Neutral], &[Water, Fire]));
        assert!(!can_pay(&[Fire, Neutral], &[Fire]));
        assert!(can_pay(&[], &[]));
    }

    #[test]
    fn missing_reports_shortfall() {
        assert_eq!(missing(&[Fire, Neutral], &[]), vec![Fire, Neutral]);
        assert_eq!(missing(&[Fire, Neutral], &[Water]), vec![Fire]);
        assert!(missing(&[Fire, Neutral], &[Fire, Fire]).is_empty());
    }
}
