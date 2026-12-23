//! Card data: facts from data/oracle.json, behaviour from data/cards.json (see docs in README, "Mapping a card").
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

pub type CardId = u16;
/// Keywords, a bit each.
pub type Keys = u64;
pub const LAND: u8 = 1;
pub const CREATURE: u8 = 2;
pub const ARTIFACT: u8 = 4;
pub const ENCHANTMENT: u8 = 8;
pub const INSTANT: u8 = 16;
pub const SORCERY: u8 = 32;
pub const PLANESWALKER: u8 = 64;
pub const PERMANENT: u8 = LAND | CREATURE | ARTIFACT | ENCHANTMENT | PLANESWALKER;

macro_rules! keywords { ($($n:ident $s:literal $i:expr),* $(,)?) => {
    $(pub const $n: Keys = 1 << $i;)*
    pub fn keyword(s: &str) -> Option<Keys> { match s { $($s => Some($n),)* _ => None } }
}}
keywords! {
    FLYING "flying" 0, REACH "reach" 1, HASTE "haste" 2, VIGILANCE "vigilance" 3, TRAMPLE "trample" 4,
    DEATHTOUCH "deathtouch" 5, LIFELINK "lifelink" 6, FIRST "first_strike" 7, DOUBLE "double_strike" 8,
    MENACE "menace" 9, HEXPROOF "hexproof" 10, INDESTRUCTIBLE "indestructible" 11, CANT_BLOCK "cant_block" 12,
    UNBLOCKABLE "unblockable" 13, FLASH "flash" 14, MYRIAD "myriad" 15, DETHRONE "dethrone" 16,
    CHANGELING "changeling" 17, UNCOUNTERABLE "uncounterable" 18, CANT_ATTACK "cant_attack" 19,
    INFECT "infect" 20, DEFENDER "defender" 21,
    CAN_ATTACK "can_attack" 22,
    // 23 to 27: protection
    SHADOW "shadow" 28, MUST_ATTACK "must_attack" 29, THREE_BLOCKERS "three_blockers" 30,
    // blocked only by creatures with flying, or with haste
    BY_FLYERS "by_flyers" 31, BY_HASTE "by_haste" 32,
}
/// How many creatures it takes to block something with these keywords.
pub fn blockers_needed(kw: Keys) -> usize {
    if kw & THREE_BLOCKERS != 0 { 3 } else if kw & MENACE != 0 { 2 } else { 1 }
}

/// Protection from colours is five more keyword bits, in the order of `COLORS`.
pub const PROT: u32 = 23;

/// Subtypes that some filter mentions get a bit (interned while the mapping is parsed).
static SUBS: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn sub_bit(s: &str) -> u128 {
    let mut v = SUBS.lock().unwrap();
    let i = v.iter().position(|x| x == s).unwrap_or_else(|| {
        v.push(s.to_string());
        v.len() - 1
    });
    assert!(i < 128, "more than 128 subtypes in filters");
    1 << i
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Cost {
    pub c: [u8; 5], // W U B R G
    pub g: u8,
    pub x: u8,
    /// hybrid symbols: how many, payable with these colours (one pair per cost)
    pub h: u8,
    pub hm: u8,
    /// Phyrexian symbols, always paid with 2 life each
    pub ph: u8,
}
pub const COLORS: [char; 5] = ['W', 'U', 'B', 'R', 'G'];
impl TryFrom<String> for Cost {
    type Error = String;
    fn try_from(s: String) -> Result<Cost, String> {
        let mut r = Cost::default();
        for t in s.split(['{', '}']).filter(|t| !t.is_empty()) {
            if t == "X" {
                r.x += 1
            } else if let Some(i) = COLORS.iter().position(|c| t.len() == 1 && t.starts_with(*c)) {
                r.c[i] += 1
            } else if t.ends_with("/P") {
                r.ph += 1
            } else if let Some((a, b)) = t.split_once('/') {
                let bit = |x: &str| COLORS.iter().position(|c| x.len() == 1 && x.starts_with(*c)).map(|i| 1u8 << i).ok_or(format!("mana symbol {t} in {s}"));
                let m = bit(a)? | bit(b)?;
                if r.h > 0 && r.hm != m { return Err(format!("two kinds of hybrid mana in {s}")) }
                r.h += 1;
                r.hm = m;
            } else {
                r.g += t.parse::<u8>().map_err(|_| format!("mana symbol {t} in {s}"))?
            }
        }
        Ok(r)
    }
}
impl Cost {
    pub fn mv(&self) -> i32 {
        self.g as i32 + self.h as i32 + self.c.iter().map(|&x| x as i32).sum::<i32>()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Who {
    #[default]
    Any,
    You,
    Opp,
}
#[derive(Clone, Debug, Default)]
pub struct F {
    pub types: u8,
    pub not_types: u8,
    pub sub: u128,
    pub not_sub: u128,
    pub kw: Keys,
    pub not_kw: Keys,
    pub who: Who,
    pub other: bool,
    pub token: Option<bool>,
    pub legendary: Option<bool>,
    pub basic: bool,
    pub tapped: Option<bool>,
    pub attacking: bool,
    /// untapped and not summoning sick
    pub ready: bool,
    pub commander: bool,
    pub tribe: bool,
    pub counters: bool,
    pub colors: u8,
    pub not_colors: u8,
    pub colorless: bool,
    pub pow: (i32, i32),
    pub tough: (i32, i32),
    pub mv: (i32, i32),
}
/// "dragon you other nontoken", "creature power>=4", alternatives with " | ".
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(try_from = "String")]
pub struct Filter(pub Vec<F>);
impl TryFrom<String> for Filter {
    type Error = String;
    fn try_from(s: String) -> Result<Filter, String> {
        s.split('|').map(parse_f).collect::<Result<_, _>>().map(Filter)
    }
}
fn type_bit(s: &str) -> Option<u8> {
    Some(match s {
        "land" => LAND, "creature" => CREATURE, "artifact" => ARTIFACT, "enchantment" => ENCHANTMENT,
        "instant" => INSTANT, "sorcery" => SORCERY, "planeswalker" => PLANESWALKER, _ => return None,
    })
}
fn color_bit(s: &str) -> Option<u8> {
    ["white", "blue", "black", "red", "green"].iter().position(|c| *c == s).map(|i| 1 << i)
}
fn parse_f(s: &str) -> Result<F, String> {
    let mut f = F { pow: (-99, 99), tough: (-99, 99), mv: (-99, 99), ..F::default() };
    for t in s.split_whitespace() {
        let non = t.strip_prefix("non");
        if let Some(b) = type_bit(t) { f.types |= b; continue }
        if let Some(b) = keyword(t) { f.kw |= b; continue }
        if let Some(b) = color_bit(t) { f.colors |= b; continue }
        if let Some(b) = non.and_then(color_bit) { f.not_colors |= b; continue }
        if let Some(b) = non.and_then(type_bit) { f.not_types |= b; continue }
        if let Some(b) = non.and_then(keyword) { f.not_kw |= b; continue }
        match t {
            "any" | "permanent" => {}
            "you" => f.who = Who::You,
            "opp" => f.who = Who::Opp,
            "other" => f.other = true,
            "token" => f.token = Some(true),
            "nontoken" => f.token = Some(false),
            "legendary" => f.legendary = Some(true),
            "nonlegendary" => f.legendary = Some(false),
            "tapped" => f.tapped = Some(true),
            "untapped" => f.tapped = Some(false),
            "attacking" => f.attacking = true,
            "basic" => f.basic = true,
            "ready" => f.ready = true,
            "commander" => f.commander = true,
            "tribe" => f.tribe = true,
            "counters" => f.counters = true,
            "colorless" => f.colorless = true,
            _ => {
                let cmp = |k: &str| -> Option<Result<(i32, i32), String>> {
                    let r = t.strip_prefix(k)?;
                    let n = |x: &str| x.parse::<i32>().map_err(|_| format!("number in {t}"));
                    Some(if let Some(x) = r.strip_prefix(">=") { n(x).map(|n| (n, 99)) }
                         else if let Some(x) = r.strip_prefix("<=") { n(x).map(|n| (-99, n)) }
                         else { Err(format!("comparison {t}")) })
                };
                if let Some(r) = cmp("power") { f.pow = r?; continue }
                if let Some(r) = cmp("toughness") { f.tough = r?; continue }
                if let Some(r) = cmp("mv") { f.mv = r?; continue }
                // subtypes are capitalised, so a misspelt word is an error and not a silent subtype
                if let Some(x) = t.strip_prefix("non-") { f.not_sub |= sub_bit(x); continue }
                if t.chars().next().unwrap().is_uppercase() { f.sub |= sub_bit(t); continue }
                return Err(format!("unknown filter word '{t}' in '{s}'"));
            }
        }
    }
    Ok(f)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "serde_json::Value")]
pub enum Num {
    Lit(i32),
    X,
    Count(Filter),
    GyCount(Filter),
    MaxPower,
    ItPower,
    ItTough,
    SrcPower,
    OppTappedLands,
    Life,
    Hand,
    AttackPower,
    Half(Box<Num>),
    Neg(Box<Num>),
    /// creatures that died this turn
    Died,
    /// total power of the matching permanents
    SumPower(Filter),
    /// cards you drew this turn
    Drawn,
    /// creatures you attacked with this turn
    Attackers,
    /// the mana value of what the effect is about (what was sacrificed for it)
    ItMv,
    /// mana symbols of this colour in the costs of your permanents
    Devotion(u8),
}
impl Default for Num {
    fn default() -> Self {
        Num::Lit(1)
    }
}
fn parse_num(s: &str) -> Result<Num, String> {
    let s = s.trim();
    if let Ok(n) = s.parse() { return Ok(Num::Lit(n)) }
    if let Some(r) = s.strip_prefix("half ") { return Ok(Num::Half(Box::new(parse_num(r)?))) }
    if let Some(r) = s.strip_prefix("neg ") { return Ok(Num::Neg(Box::new(parse_num(r)?))) }
    if let Some(r) = s.strip_prefix("power#") { return Ok(Num::SumPower(r.to_string().try_into()?)) }
    if let Some(r) = s.strip_prefix("devotion ") { return Ok(Num::Devotion(COLORS.iter().position(|c| r == c.to_string()).ok_or(format!("colour in '{s}'"))? as u8)) }
    if let Some(r) = s.strip_prefix("gy#") { return Ok(Num::GyCount(r.to_string().try_into()?)) }
    if let Some(r) = s.strip_prefix('#') { return Ok(Num::Count(r.to_string().try_into()?)) }
    Ok(match s {
        "x" => Num::X, "died" => Num::Died, "maxpower" => Num::MaxPower, "it.power" => Num::ItPower, "it.toughness" => Num::ItTough,
        "src.power" => Num::SrcPower, "opp_tapped_lands" => Num::OppTappedLands, "life" => Num::Life,
        "drawn" => Num::Drawn, "attackers" => Num::Attackers, "it.mv" => Num::ItMv, "hand" => Num::Hand, "attack_power" => Num::AttackPower,
        _ => return Err(format!("unknown number '{s}'")),
    })
}
impl TryFrom<serde_json::Value> for Num {
    type Error = String;
    fn try_from(v: serde_json::Value) -> Result<Num, String> {
        match v {
            serde_json::Value::Number(n) => Ok(Num::Lit(n.as_i64().ok_or("integer")? as i32)),
            serde_json::Value::String(s) => parse_num(&s),
            _ => Err("number or string expected".into()),
        }
    }
}

/// "#Dragon you >= 3", "life >= 47", or a named state.
#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "String")]
pub enum Cond {
    Ge(Num, i32),
    Le(Num, i32),
    Monarch,
    Commander,
    Celebration,
    Behold(Filter),
    MostLife,
    FirstAttack,
    OppDamaged(i32),
    /// Hedron Alignment: a card with this name in exile, hand, graveyard and on the battlefield
    AllZones,
    /// the spell (`it`) shares its name with a card in your graveyard
    NameInGy,
    /// this Equipment or Aura is on something
    Attached,
    /// what the effect is about (what was discarded for it) matches
    It(Filter),
    /// "... & ..."
    Both(Box<Cond>, Box<Cond>),
}
impl TryFrom<String> for Cond {
    type Error = String;
    fn try_from(s: String) -> Result<Cond, String> {
        let int = |x: &str| x.trim().parse::<i32>().map_err(|_| format!("number in '{s}'"));
        if let Some((a, b)) = s.split_once(" & ") { return Ok(Cond::Both(Box::new(a.to_string().try_into()?), Box::new(b.to_string().try_into()?))) }
        if let Some(r) = s.strip_prefix("behold ") { return Ok(Cond::Behold(r.to_string().try_into()?)) }
        if let Some(r) = s.strip_prefix("it ") { return Ok(Cond::It(r.to_string().try_into()?)) }
        if let Some(r) = s.strip_prefix("opp_damaged ") { return Ok(Cond::OppDamaged(int(r)?)) }
        if let Some((l, r)) = s.split_once(" >= ") { return Ok(Cond::Ge(parse_num(l)?, int(r)?)) }
        if let Some((l, r)) = s.split_once(" <= ") { return Ok(Cond::Le(parse_num(l)?, int(r)?)) }
        Ok(match s.as_str() {
            "monarch" => Cond::Monarch, "commander" => Cond::Commander, "celebration" => Cond::Celebration,
            "most_life" => Cond::MostLife, "first_attack" => Cond::FirstAttack,
            "all_zones" => Cond::AllZones, "name_in_gy" => Cond::NameInGy, "attached" => Cond::Attached,
            _ => return Err(format!("unknown condition '{s}'")),
        })
    }
}

/// What an effect applies to. A bare filter is a target that the pilot picks.
#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "String")]
pub enum Sel {
    AnyTarget,
    Src,
    It,
    Opps,
    Players,
    You,
    ThatPlayer,
    Each(Filter),
    Target(Filter),
    /// a creature the attacked player controls
    Defending(Filter),
}
impl Default for Sel {
    fn default() -> Self {
        Sel::Src
    }
}
impl TryFrom<String> for Sel {
    type Error = String;
    fn try_from(s: String) -> Result<Sel, String> {
        if let Some(r) = s.strip_prefix("each ") { return Ok(Sel::Each(r.to_string().try_into()?)) }
        if let Some(r) = s.strip_prefix("defending ") { return Ok(Sel::Defending(r.to_string().try_into()?)) }
        Ok(match s.as_str() {
            "any_target" => Sel::AnyTarget, "self" => Sel::Src, "it" => Sel::It, "opps" => Sel::Opps,
            "players" => Sel::Players, "you" => Sel::You, "that_player" => Sel::ThatPlayer,
            _ => Sel::Target(s.try_into()?),
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Kw(pub Keys);
impl<'de> Deserialize<'de> for Kw {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let mut k = 0;
        for w in s.split_whitespace() {
            k |= keyword(w).ok_or_else(|| serde::de::Error::custom(format!("unknown keyword '{w}'")))?;
        }
        Ok(Kw(k))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    Destroy,
    Exile,
    Bounce,
    /// Chaos Warp: shuffled in, then the top card enters if it is a permanent
    Warp,
    /// into the library, second from the top
    Tuck,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Until {
    Eot,
    NextTurn,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Fx {
    /// `theirs`: an opponent chooses the target
    Damage { n: Num, to: Sel, #[serde(default)] theirs: bool },
    /// `max_t`: only what has at most this toughness
    Remove { how: How, to: Sel, max_t: Option<Num>, #[serde(default)] no_regen: bool },
    Draw { #[serde(default)] n: Num, #[serde(default = "you")] who: Sel },
    /// discard up to `discard`, then draw `draw` (only if a card was discarded)
    Rummage { discard: i32, draw: i32 },
    /// discard any number, draw that many
    Wheel,
    /// `attach`: the source, an Equipment, goes onto it
    Token { name: String, #[serde(default)] n: Num, #[serde(default)] tapped: bool, #[serde(default)] attach: bool },
    Counters { #[serde(default)] n: Num, #[serde(default)] to: Sel },
    /// a charge / gold / page counter on the source
    Charge { #[serde(default)] n: Num },
    Pump { #[serde(default = "zero")] p: Num, #[serde(default = "zero")] t: Num, #[serde(default)] kw: Kw,
           #[serde(default)] to: Sel },
    /// the source becomes this until end of turn (base P/T optional)
    Become { pt: Option<[i32; 2]>, sub: String, #[serde(default)] kw: Kw },
    Life { n: Num, #[serde(default = "you")] who: Sel },
    /// exile the top n cards, playable `until`; `burn`: damage to each opponent per card left at the end step
    Impulse { #[serde(default)] n: Num, until: Until, #[serde(default)] burn: i32 },
    /// untap attackers, another combat after this one
    ExtraCombat,
    /// look at the top n, up to `take` matching cards to hand, `gy` of the others to the graveyard, the rest to the bottom
    Dig { n: i32, f: Filter, #[serde(default)] gy: i32, #[serde(default = "one")] take: i32 },
    /// a card from your graveyard to hand (`other`: not the source itself; `random`: nobody chooses)
    Regrow { f: Filter, #[serde(default)] other: bool, #[serde(default)] random: bool },
    RegrowSelf,
    Monarch,
    /// exile until a nonland card: cast it free if its mana value <= max, else to hand; `discover`: only stop at
    /// mana value <= max, and make tapped Treasures for the difference
    FreeCast { max: i32, #[serde(default)] discover: bool },
    AddMana { n: Num, c: char },
    /// a creature card from hand onto the battlefield, tapped and attacking the same player
    CheatAttacking { f: Filter },
    Hideaway { n: i32 },
    PlayHidden,
    /// Chandra's Ignition
    Ignite,
    /// pay any amount of red, that much damage to any target
    PayRedDamage,
    Choose { of: Vec<Vec<Fx>> },
    /// `tax`: unless its controller pays X; `exile`: the countered spell is exiled
    Counter { f: Filter, #[serde(default)] tax: bool, #[serde(default)] exile: bool,
              /// only what costs at most this
              max: Option<Num> },
    /// this many extra land drops this turn
    LandDrop { #[serde(default)] n: i32 },
    /// a creature of yours and an opponent's deal damage equal to their power to each other
    Fight { #[serde(default)] p: i32, #[serde(default)] t: i32 },
    /// a matching card from the library onto the battlefield, or to hand
    Fetch { #[serde(default)] f: Filter, #[serde(default)] tapped: bool, #[serde(default)] hand: bool,
            /// a card with the name of the source
            #[serde(default)] same: bool },
    /// exile n of your permanents and return them
    Blink { n: usize, f: Filter },
    /// the target doesn't untap the next time it would
    Stun { to: Sel },
    /// these players' graveyards are exiled
    ExileGy { who: Sel },
    /// the best card of an opponent's graveyard is exiled
    ExileCard,
    /// an opponent puts a card from hand on top of their library
    TopDeck,
    /// the target and what is on it leave the game until the source leaves the battlefield (phasing)
    Phase { f: Filter },
    /// each opponent sacrifices a creature (`greatest`: one with the greatest power)
    Edict { #[serde(default)] greatest: bool },
    SacSelf,
    When { #[serde(rename = "if")] cond: Cond, #[serde(default)] then: Vec<Fx>, #[serde(default, rename = "else")] other: Vec<Fx> },
    /// tap it (`stun`: it also misses its next untap)
    Tap { to: Sel, #[serde(default)] stun: bool },
    Untap { to: Sel },
    /// a die with this many sides: up to `le`, then ...
    Roll { sides: i32, le: Num, then: Vec<Fx> },
    /// put cards from hand on top of the library
    PutBack { n: i32 },
    /// look at the top n, put them back in any order or shuffle
    Ponder { n: i32 },
    /// each opponent discards a card; for each who can't, you draw one
    OppDiscard,
    /// sacrifice one of these if you like, then ...
    SacThen { f: Filter, then: Vec<Fx> },
    /// exile a matching card from your graveyard, then ...
    ExileThen { f: Filter, then: Vec<Fx> },
    /// your graveyard into your library
    ShuffleGy,
    Energy { n: i32 },
    /// the source, an Equipment, goes onto it
    Attach { to: Sel },
    /// protection from the colour that matters most
    Protect { to: Sel },
    /// you take the initiative
    Initiative,
    /// it attacks on its controller's next turn if it can
    Goad { to: Sel },
    /// Throne of the Dead Three: a creature from the top ten onto the battlefield with three +1/+1 counters
    Throne,
    /// this card from the graveyard into exile (a cost) or into the library
    ExileSelf,
    ShuffleSelf,
    /// control of the target until end of turn; it untaps
    Steal { to: Sel, #[serde(default)] kw: Kw },
    Mill { n: Num, #[serde(default = "you")] who: Sel },
    /// an opponent discards the matching card you choose
    Strip { f: Filter },
    Discard { n: i32 },
    /// discard a matching card, then do this
    DiscardThen { f: Filter, then: Vec<Fx> },
    /// your next instant or sorcery this turn is copied
    Linger,
    /// the top card enters tapped if it is a land
    TopLand,
    /// a creature that deals combat damage to this planeswalker before your next turn is destroyed
    Guard,
    /// that player loses the game
    Lose,
    /// three +1/+1 counters on a land of yours, which becomes a 0/0 creature with haste
    Awaken,
    /// look at the top n; the unwanted ones go to the bottom, or with `gy` to the graveyard
    Scry { n: i32, #[serde(default)] gy: bool },
    /// the n best matching cards of your graveyard onto the battlefield
    Reanimate { n: i32, f: Filter },
    /// this card from the graveyard onto the battlefield, tapped
    ReturnSelf,
    /// no more combat damage this turn
    Fog,
    Win,
    /// -1/-1 counters
    Wither { #[serde(default)] n: Num, #[serde(default)] to: Sel },
    /// a regeneration shield on the source
    Regen,
    /// poison counters for you
    Poison { n: i32 },
    /// return a land you control to hand (bounce lands)
    BounceLand,
    /// the source becomes its other face
    Transform,
    /// until end of turn, when you gain life each opponent loses that much
    GainDrain,
    /// Jace: the first spell each opponent casts each turn is countered
    Emblem,
}
fn one() -> i32 {
    1
}
fn you() -> Sel {
    Sel::You
}
fn zero() -> Num {
    Num::Lit(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ev {
    Enter,
    EnterSelf,
    Die,
    DieSelf,
    Attack,
    AttackSelf,
    /// this creature dealt combat damage to a player
    HitSelf,
    /// one or more matching creatures dealt combat damage to one player
    HitAny,
    Cast,
    Upkeep,
    /// the creature this Equipment is on attacks
    AttackEquipped,
    /// a spell was copied
    Copy,
    Targeted,
    TargetedSelf,
    /// a player was dealt noncombat damage (`it.ctrl` is that player)
    Burned,
    /// you were dealt damage (`x`)
    Hurt,
    /// you cycled or discarded a card
    Discard,
    /// you put -1/-1 counters on a creature (`x` of them)
    Wither,
    GainLife,
    /// this left the battlefield, for whichever zone
    LeaveSelf,
    /// this went from the battlefield to the graveyard, creature or not
    GraveSelf,
    /// the end step of any player
    EndStep,
    /// you drew your third card this turn
    DrawThird,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    #[default]
    Battlefield,
    Graveyard,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trig {
    pub on: Ev,
    #[serde(default)]
    pub f: Filter,
    #[serde(rename = "if")]
    pub cond: Option<Cond>,
    pub pay: Option<Cost>,
    #[serde(default)]
    pub zone: Zone,
    #[serde(rename = "do")]
    pub fx: Vec<Fx>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Act {
    pub cost: Cost,
    pub tap: bool,
    pub sac: bool,
    pub life: i32,
    pub charge: i32,
    /// planeswalkers: loyalty change, once per turn, on your own main phase
    pub loyalty: Option<i32>,
    /// also sacrifice one of these
    pub sac_other: Option<Filter>,
    pub zone: Zone,
    /// only on your own main phase
    pub sorcery: bool,
    /// also worth using after blocks
    pub in_combat: bool,
    /// also discard one of these
    pub discard_f: Option<Filter>,
    #[serde(rename = "if")]
    pub cond: Option<Cond>,
    /// only worth using after blocks (firebreathing)
    pub combat: bool,
    /// the pilot also considers using it several times at once
    pub repeat: bool,
    /// also return one of these to hand
    pub bounce: Option<Filter>,
    /// only once each turn
    pub once: bool,
    /// the source is exiled
    pub exile: bool,
    /// the pilot judges it together with the attack that follows
    pub strike: bool,
    #[serde(rename = "do")]
    pub fx: Vec<Fx>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ManaAb {
    pub n: i32,
    /// "R", "C", "any", or several ("BG": either; with `both`: one of each)
    pub c: String,
    pub only: Option<Filter>,
    #[serde(rename = "if")]
    pub cond: Option<Cond>,
    pub sac: bool,
    pub both: bool,
    /// produces this much, in any combination of its colours
    pub count: Option<Num>,
    /// removes a -1/-1 counter
    pub uncounter: bool,
    /// a matching spell paid with this enters with haste
    pub haste: Option<Filter>,
    /// a filter: "{1}: add one mana", so it changes the colour of a mana and adds none
    pub filter: bool,
    /// ... without tapping, once each turn
    pub untapped: bool,
    /// ... without tapping, any number of times, for this much mana each (Energy Refractor)
    pub often: i32,
}
/// Paying life instead of the mana cost, under a condition.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LifeCost {
    pub n: i32,
    #[serde(rename = "if")]
    pub cond: Cond,
}
/// Another way to cast a card: an alternative or additional cost, another zone, another effect.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Alt {
    /// for the page: "with kicker"
    pub name: String,
    pub cost: Cost,
    pub sac: Option<Filter>,
    /// how many of them (0 counts as 1)
    pub sac_n: usize,
    /// tap one of these
    pub tap: Option<Filter>,
    /// exile this many other cards from the graveyard (escape)
    pub exile_gy: usize,
    /// exile cards with this total mana value from the graveyard
    pub evidence: i32,
    #[serde(rename = "if")]
    pub cond: Option<Cond>,
    /// from the graveyard instead of the hand
    pub zone: Zone,
    /// exiled afterwards (flashback)
    pub exiled: bool,
    /// kicked: X is 2 for its enter trigger
    pub kicked: bool,
    /// paid now, cast for nothing on a later turn
    pub plot: bool,
    /// this instead of what the card does (an Omen: a sorcery, shuffled into the library afterwards)
    pub spell: Option<Vec<Fx>>,
    pub shuffle: bool,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Static {
    /// None: the card itself
    pub f: Option<Filter>,
    pub p: i32,
    pub t: i32,
    /// p and t this many times
    pub n: Option<Num>,
    pub kw: Kw,
    pub base: Option<[i32; 2]>,
    pub sub: String,
    #[serde(rename = "if")]
    pub cond: Option<Cond>,
    pub zone: Zone,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FNum {
    pub f: Filter,
    pub n: i32,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Equip {
    #[serde(default)]
    pub cost: Cost,
    #[serde(default)]
    pub p: i32,
    #[serde(default)]
    pub t: i32,
    #[serde(default)]
    pub kw: Kw,
    /// also costs this much energy
    #[serde(default)]
    pub energy: i32,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Aura {
    /// what it can enchant (as far as the pilot is concerned)
    pub on: Filter,
    #[serde(default)]
    pub p: i32,
    #[serde(default)]
    pub t: i32,
    #[serde(default)]
    pub kw: Kw,
    /// p and t this many times
    pub n: Option<Num>,
    /// protection from a colour chosen as it enters
    #[serde(default)]
    pub protect: bool,
    /// the creature loses its abilities (here: keywords) and has this base power and toughness
    pub base: Option<[i32; 2]>,
}

/// One entry of data/cards.json.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Rules {
    /// what differs from the real card; empty: exact as far as the engine's rules go
    pub note: String,
    /// the card does nothing here
    pub blank: bool,
    pub kw: Kw,
    pub spell: Vec<Fx>,
    pub trig: Vec<Trig>,
    pub act: Vec<Act>,
    pub mana: Vec<ManaAb>,
    pub stat: Vec<Static>,
    /// matching spells you cast cost less
    pub less: Option<FNum>,
    /// this spell costs that much less
    pub less_self: Option<Num>,
    /// matching permanents enter with extra +1/+1 counters
    pub enter_with: Option<FNum>,
    /// +1/+1 counters this enters with
    pub counters: Option<Num>,
    pub tapped: bool,
    /// enters tapped if this holds
    pub tapped_if: Option<Cond>,
    /// power and toughness are each equal to this
    pub cda: Option<Num>,
    /// power alone is equal to this
    pub cda_p: Option<Num>,
    /// castable from the graveyard for this, then exiled
    pub flashback: Option<Cost>,
    /// ... minus the power of a creature you tap
    pub harmonize: bool,
    /// "copy target instant or sorcery spell": a piece of the copy loop (README, "Combos")
    pub copier: bool,
    /// copied for each spell cast before it this turn
    pub storm: bool,
    /// "copy your next instant or sorcery spell this turn"
    pub linger: bool,
    /// with this many charge counters it copies every instant and sorcery you cast
    pub copies_at: i32,
    /// the Aura untaps its creature for this
    pub untaps: Option<Cost>,
    pub buyback: Option<Cost>,
    /// extra cost to also awaken a land when it counters something
    pub awaken: Option<Cost>,
    /// your creatures deal combat damage equal to their toughness
    pub toughness_dmg: bool,
    /// a spell only cast after blocks (combat tricks)
    pub combat: bool,
    /// additional cost: sacrifice one of these
    pub sac_cost: Option<Filter>,
    /// how many of them (0 counts as 1)
    pub sac_n: usize,
    pub aura: Option<Aura>,
    /// sacrificed at the end step
    pub fleeting: bool,
    /// the other face
    pub back: Option<String>,
    pub delve: bool,
    /// what this blocks doesn't untap in its controller's next untap step
    pub freezes: bool,
    /// goes to the bottom of the library after resolving
    pub to_bottom: bool,
    /// the pilot wants copies of this in as many zones as possible
    pub all_zones: bool,
    /// the pilot's value of having it in hand (default 2)
    pub hand: Option<f32>,
    pub discard_cost: i32,
    pub equip: Option<Equip>,
    pub cycle: Option<Cost>,
    /// cycling finds one of these instead of drawing (swampcycling)
    pub landcycle: Option<Filter>,
    pub life_cost: Option<LifeCost>,
    pub alt: Vec<Alt>,
    /// put onto the battlefield attacking in place of an unblocked attacker, for this
    pub ninjutsu: Option<Cost>,
    /// ... and that is casting it (sneak)
    pub sneak: bool,
    /// castable for this when it is discarded
    pub madness: Option<Cost>,
    /// castable as an Aura that gives its counters as power and toughness, and its keywords
    pub bestow: Option<Cost>,
    /// whoever targets it from the other side pays this much or can't
    pub ward: i32,
    /// the pilot judges it together with the attack that follows
    pub strike: bool,
    /// the pilot waits for the second main phase if it can attack
    pub late: bool,
    /// the pilot's value of having it in the graveyard
    pub in_gy: f32,
    /// counterspells aimed at this cost that much more
    pub counter_tax: i32,
    /// one of a set of lands that are worth more together (the Urza lands)
    pub set: bool,
    pub chapters: Vec<Vec<Fx>>,
    /// matching spells may be cast from the top of the library (and gain haste)
    pub cast_top: Option<Filter>,
    pub keep_red: bool,
    pub copy_eot: bool,
    /// the pilot's value of having it on the battlefield, on top of its P/T and mana (default: from its abilities)
    pub value: Option<f32>,
}

pub struct Card {
    pub name: String,
    pub text: String,
    pub cost: Cost,
    pub mv: i32,
    pub types: u8,
    pub subs: u128,
    pub colors: u8,
    pub legendary: bool,
    pub basic: bool,
    pub token: bool,
    pub p: i32,
    pub t: i32,
    pub loyalty: i32,
    pub kw: Keys,
    pub r: Rules,
    pub trig_mask: u32,
    pub gy: bool,
    pub back: CardId,
    pub engine: f32,
    /// its part in the Altar loop: OUTLET, RETURNS, FINDS, PAYS
    pub role: u8,
}
pub const OUTLET: u8 = 1;
pub const RETURNS: u8 = 2;
pub const FINDS: u8 = 4;
pub const PAYS: u8 = 8;
pub const STORM: u8 = 16;
impl Card {
    /// The mana for sacrificing a creature to this, if that is all it costs.
    pub fn altar_mana(&self) -> i32 {
        self.r.act.iter().filter(|a| a.sac_other.as_ref().map_or(false, |f| f.0.iter().any(|f| f.types == CREATURE)) && !a.tap && !a.sac && a.cost.mv() == 0)
            .filter_map(|a| if let [Fx::AddMana { n: Num::Lit(n), .. }] = a.fx[..] { Some(n) } else { None }).max().unwrap_or(0)
    }
    /// An artifact creature that returns another artifact to hand when it dies.
    pub fn returns_artifact(&self) -> bool {
        self.types & (CREATURE | ARTIFACT) == CREATURE | ARTIFACT && self.r.trig.iter().any(|t| t.on == Ev::DieSelf && matches!(&t.fx[..], [Fx::Regrow { f, .. }] if f.0.iter().any(|f| f.types == ARTIFACT)))
    }
    /// It drains the opponents for every artifact that enters.
    pub fn drains(&self) -> bool {
        self.r.trig.iter().any(|t| t.on == Ev::Enter && t.f.0.iter().any(|f| f.types == ARTIFACT) && t.fx.iter().any(|x| matches!(x, Fx::Life { n: Num::Lit(n), who: Sel::Opps } if *n < 0)))
    }
    /// It makes creatures from counters that it gets for artifact spells: the ability.
    pub fn foundry(&self) -> Option<&Act> {
        if !self.r.trig.iter().any(|t| t.on == Ev::Cast && matches!(t.fx[..], [Fx::Charge { .. }]) && t.f.0.iter().any(|f| f.types == ARTIFACT)) { return None }
        self.r.act.iter().find(|a| a.charge > 0 && !a.tap && a.cost.mv() == 0 && matches!(a.fx[..], [Fx::Token { .. }]))
    }
}
#[derive(Deserialize)]
struct Oracle {
    #[serde(default)]
    cost: String,
    #[serde(rename = "type")]
    ty: String,
    power: Option<String>,
    toughness: Option<String>,
    loyalty: Option<String>,
    #[serde(default)]
    text: String,
    /// colour indicator of a back face, e.g. "B"
    #[serde(default)]
    colors: String,
}
#[derive(Deserialize)]
struct TokenDef {
    #[serde(rename = "type")]
    ty: String,
    #[serde(default)]
    pt: [i32; 2],
    #[serde(default)]
    colors: String,
    #[serde(flatten)]
    r: serde_json::Map<String, serde_json::Value>,
}
#[derive(Deserialize)]
struct Mapping {
    tokens: BTreeMap<String, TokenDef>,
    cards: BTreeMap<String, serde_json::Value>,
}
#[derive(Deserialize)]
struct DeckFile {
    /// Commander decks only (40 life, command zone)
    commander: Option<String>,
    #[serde(default)]
    tribe: String,
    cards: BTreeMap<String, u32>,
}
pub struct Deck {
    pub slug: String,
    pub commander: Option<CardId>,
    pub tribe: u128,
    pub colors: u8,
    pub cards: Vec<CardId>,
    /// the card this deck wants in every zone (Hedron Alignment)
    pub wish: Option<CardId>,
    /// it has a card that untaps a mana source for a loop (Freed from the Real)
    pub loops: bool,
    /// its loop of artifact creatures that return each other: what sacrifices them for mana, and such a creature (Ashnod's Altar, Myr Retriever)
    pub altar: Option<(CardId, CardId)>,
    /// its lands that are worth more together
    pub set: Vec<CardId>,
    /// colours it has a source of
    pub makes: u8,
    /// When to keep an opening hand (data/mulligans.json); None: a rule of thumb.
    pub keep: Option<Keep>,
}
/// What keeping a hand is worth against a mulligan, in points of win rate:
/// [on the play 0, on the draw 1][cards put on the bottom][lands][castable spells of three mana or less].
pub type Keep = [[[[f32; 6]; 8]; 3]; 2];
pub struct Db {
    pub cards: Vec<Card>,
    pub index: HashMap<String, CardId>,
    pub decks: Vec<Deck>,
    pub treasure: CardId,
    pub unmapped: Vec<String>,
}

/// Keyword-only lines of the oracle text ("Flying, haste"), so the mapping needn't repeat them.
fn text_keywords(text: &str) -> Keys {
    let mut out = 0;
    for line in text.lines() {
        let line = line.split(" (").next().unwrap().trim();
        let ks: Vec<_> = line.split(", ").map(|w| keyword(&w.to_lowercase().replace(' ', "_"))).collect();
        if ks.iter().all(|k| k.is_some()) {
            out |= ks.into_iter().flatten().fold(0, |a, b| a | b);
        }
    }
    out
}

impl Db {
    pub fn load(root: &str, slugs: &[String]) -> Result<Db, String> {
        let read = |p: String| std::fs::read_to_string(&p).map_err(|e| format!("{p}: {e}"));
        let mut files = vec![];
        for s in slugs { files.push((s.clone(), read(format!("{root}/data/decks/{s}.json"))?)) }
        let mut db = Db::parse(&read(format!("{root}/data/oracle.json"))?, &read(format!("{root}/data/cards.json"))?, &files)?;
        db.set_keep(&read(format!("{root}/data/mulligans.json"))?)?;
        Ok(db)
    }
    /// Gives each deck its own mulligan table, or that of the deck it shares at least half its cards with.
    pub fn set_keep(&mut self, text: &str) -> Result<(), String> {
        #[derive(serde::Deserialize)]
        struct Entry { cards: HashMap<String, usize>, keep: Keep }
        let tables: std::collections::BTreeMap<String, Entry> = serde_json::from_str(text).map_err(|e| format!("mulligans.json: {e}"))?;
        for d in &mut self.decks {
            let mut have: HashMap<&str, usize> = HashMap::new();
            for &c in &d.cards { *have.entry(self.cards[c as usize].name.as_str()).or_default() += 1 }
            let shared = |e: &Entry| e.cards.iter().map(|(n, &k)| k.min(have.get(n.as_str()).copied().unwrap_or(0))).sum::<usize>();
            d.keep = tables.values().map(|e| (shared(e), e)).filter(|x| x.0 * 2 >= d.cards.len()).max_by_key(|x| x.0).map(|x| x.1.keep);
        }
        Ok(())
    }
    /// From the contents of the data files; `decks`: name and JSON of each deck.
    pub fn parse(oracle: &str, map: &str, decks: &[(String, String)]) -> Result<Db, String> {
        let oracle: HashMap<String, Oracle> = serde_json::from_str(oracle).map_err(|e| e.to_string())?;
        let map: Mapping = serde_json::from_str(map).map_err(|e| format!("cards.json: {e}"))?;
        let mut files = vec![];
        for (s, text) in decks {
            let d: DeckFile = serde_json::from_str(text).map_err(|e| format!("{s}: {e}"))?;
            files.push((s.clone(), d));
        }
        // parse every rule first: filters intern the subtypes that matter
        let mut rules: HashMap<String, Rules> = HashMap::new();
        for (n, v) in &map.cards {
            rules.insert(n.clone(), serde_json::from_value(v.clone()).map_err(|e| format!("{n}: {e}"))?);
        }
        let mut db = Db { cards: vec![], index: HashMap::new(), decks: vec![], treasure: 0, unmapped: vec![] };
        for (n, t) in &map.tokens {
            let r: Rules = serde_json::from_value(serde_json::Value::Object(t.r.clone())).map_err(|e| format!("{n}: {e}"))?;
            let colors = COLORS.iter().enumerate().filter(|(_, c)| t.colors.contains(**c)).fold(0, |a, (i, _)| a | 1 << i);
            db.add(n, Cost::default(), &t.ty, t.pt[0], t.pt[1], colors, 0, r, true);
        }
        for (slug, d) in &files {
            let names = d.cards.keys().chain(d.commander.iter());
            for name in names.flat_map(|n| std::iter::once(n).chain(rules.get(n).and_then(|r| r.back.as_ref()))) {
                if db.index.contains_key(name) {
                    continue;
                }
                let o = oracle.get(name).ok_or(format!("{name}: not in oracle.json"))?;
                let cost: Cost = o.cost.clone().try_into()?;
                let pt = |s: &Option<String>| s.as_deref().and_then(|x| x.parse().ok()).unwrap_or(0);
                let vanilla = o.text.is_empty() || o.ty.starts_with("Basic Land");
                let mut r = rules.get(name).cloned();
                if r.is_none() && !vanilla {
                    db.unmapped.push(format!("{slug}: {name}"));
                }
                if o.ty.starts_with("Basic Land") {
                    let c = o.text.split("Add {").nth(1).and_then(|x| x.chars().next()).ok_or("basic land")?;
                    r = Some(Rules { mana: vec![ManaAb { n: 1, c: c.to_string(), ..Default::default() }], ..Default::default() });
                }
                let mut colors = (0..5).filter(|&i| cost.c[i] > 0).fold(cost.hm, |a, i| a | 1 << i);
                for (i, c) in COLORS.iter().enumerate() { if o.colors.contains(*c) { colors |= 1 << i } }
                db.add(name, cost, &o.ty, pt(&o.power), pt(&o.toughness), colors, text_keywords(&o.text),
                       r.unwrap_or_default(), false);
                let c = db.cards.last_mut().unwrap();
                (c.loyalty, c.text) = (pt(&o.loyalty), o.text.clone());
            }
        }
        for i in 0..db.cards.len() {
            if let Some(b) = &db.cards[i].r.back { db.cards[i].back = db.index[b] }
        }
        db.treasure = *db.index.get("Treasure").ok_or("no Treasure token")?;
        for c in &db.cards {
            let mut fxs: Vec<&Vec<Fx>> = vec![&c.r.spell];
            fxs.extend(c.r.trig.iter().map(|t| &t.fx));
            fxs.extend(c.r.act.iter().map(|t| &t.fx));
            fxs.extend(c.r.chapters.iter());
            fxs.extend(c.r.alt.iter().filter_map(|a| a.spell.as_ref()));
            check_tokens(&db, &c.name, fxs)?;
        }
        for (slug, d) in files {
            let mut cards = vec![];
            for (n, k) in &d.cards {
                cards.extend(std::iter::repeat(db.index[n]).take(*k as usize));
            }
            let commander = d.commander.as_ref().map(|n| db.index[n]);
            let colors = match commander {
                Some(c) => db.cards[c as usize].colors,
                None => cards.iter().fold(0, |a, &c: &CardId| a | db.cards[c as usize].colors),
            };
            let wish = cards.iter().copied().find(|&c: &CardId| db.cards[c as usize].r.all_zones);
            let mut set: Vec<CardId> = cards.iter().copied().filter(|&c: &CardId| db.cards[c as usize].r.set).collect();
            set.dedup();
            let makes = cards.iter().flat_map(|&c: &CardId| &db.cards[c as usize].r.mana).fold(0, |a, m| a | if m.c == "any" { 31 } else { COLORS.iter().enumerate().filter(|(_, c)| m.c.contains(**c)).fold(0, |a, (i, _)| a | 1 << i) });
            let find = |f: &dyn Fn(&Card) -> bool| cards.iter().copied().find(|&c: &CardId| f(&db.cards[c as usize]));
            let altar = find(&|d| d.altar_mana() > 0).and_then(|o| {
                let n = db.cards[o as usize].altar_mana();
                find(&|d| d.returns_artifact() && d.mv <= n && d.cost.g as i32 == d.mv).map(|r| (o, r))
            });
            if let Some((o, r)) = altar {
                let (types, subs) = (db.cards[r as usize].types, db.cards[r as usize].subs);
                for &c in &cards {
                    let d = &mut db.cards[c as usize];
                    let finds = d.r.trig.iter().any(|t| t.on == Ev::EnterSelf && matches!(&t.fx[..], [Fx::Fetch { f, hand: true, .. }] if f.0.iter().any(|f| f.types & !types == 0 && f.sub & !subs == 0 && f.sub | f.types as u128 != 0)));
                    d.role |= (c == o) as u8 * OUTLET | (c == r) as u8 * RETURNS | finds as u8 * FINDS | (d.drains() || d.foundry().is_some()) as u8 * PAYS | d.r.storm as u8 * STORM;
                }
            }
            db.decks.push(Deck { altar, set, makes, keep: None, slug, commander, colors, loops: cards.iter().any(|&c| db.cards[c as usize].r.untaps.is_some()), cards, wish, tribe: if d.tribe.is_empty() { 0 } else { sub_bit(&d.tribe) } });
        }
        Ok(db)
    }
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, name: &str, cost: Cost, ty: &str, p: i32, t: i32, colors: u8, kw: Keys, r: Rules, token: bool) {
        let (left, right) = ty.split_once(" — ").unwrap_or((ty, ""));
        let types = left.split(' ').filter_map(|w| type_bit(&w.to_lowercase())).fold(0, |a, b| a | b);
        let mut subs = 0;
        let known = SUBS.lock().unwrap().clone();
        for w in right.split(' ') {
            if let Some(i) = known.iter().position(|x| x == w) { subs |= 1u128 << i }
        }
        let kw = kw | r.kw.0;
        if kw & CHANGELING != 0 { subs = u128::MAX }
        let trig_mask = r.trig.iter().filter(|t| t.zone == Zone::Battlefield).fold(0, |a, t| a | 1u32 << t.on as u32);
        let gy = r.trig.iter().any(|t| t.zone == Zone::Graveyard) || r.stat.iter().any(|s| s.zone == Zone::Graveyard);
        let mut e = 0.0;
        for t in &r.trig {
            e += match t.on {
                Ev::EnterSelf => 0.0,
                Ev::DieSelf | Ev::Targeted | Ev::TargetedSelf => 0.7,
                Ev::DrawThird => 0.0,
                Ev::Upkeep => 3.0,
                Ev::AttackSelf | Ev::HitSelf => 1.5,
                _ => 2.0,
            }
        }
        e += r.act.iter().filter(|a| !a.sac && !a.combat).count() as f32;
        if let Some(l) = &r.less { e += 1.5 * l.n as f32 }
        if r.enter_with.is_some() || r.cast_top.is_some() { e += 1.5 }
        // an anthem pays for what isn't on the battlefield yet
        e += r.stat.iter().filter(|s| s.f.is_some() && s.zone == Zone::Battlefield).count() as f32 * 2.0;
        if r.equip.is_some() { e += 1.0 }
        let engine = r.value.unwrap_or(e);
        self.index.insert(name.to_string(), self.cards.len() as CardId);
        self.cards.push(Card { name: name.to_string(), text: String::new(), mv: cost.mv() + cost.ph as i32, cost, types, subs, colors, p, t, loyalty: 0, kw, trig_mask, gy, back: 0, engine, role: 0,
                               legendary: left.contains("Legendary"), basic: left.contains("Basic"), token, r });
    }
}
fn check_tokens(db: &Db, card: &str, fxs: Vec<&Vec<Fx>>) -> Result<(), String> {
    for fx in fxs.into_iter().flatten() {
        match fx {
            Fx::Token { name, .. } if !db.index.contains_key(name) => return Err(format!("{card}: no token '{name}'")),
            Fx::Choose { of } => check_tokens(db, card, of.iter().collect())?,
            Fx::DiscardThen { then, .. } | Fx::SacThen { then, .. } | Fx::ExileThen { then, .. } | Fx::Roll { then, .. } => check_tokens(db, card, vec![then])?,
            Fx::When { then, other, .. } => check_tokens(db, card, vec![then, other])?,
            _ => {}
        }
    }
    Ok(())
}

/// A room of the dungeon Undercity.
#[derive(Deserialize)]
pub struct Room {
    pub name: String,
    #[serde(rename = "do")]
    pub fx: Vec<Fx>,
    pub next: Vec<usize>,
}
pub fn undercity() -> &'static [Room] {
    static R: std::sync::OnceLock<Vec<Room>> = std::sync::OnceLock::new();
    R.get_or_init(|| serde_json::from_str(r#"[
        {"name": "outside", "do": [], "next": [1]},
        {"name": "Secret Entrance", "do": [{"do": "fetch", "f": "basic land", "hand": true}], "next": [2, 3]},
        {"name": "Forge", "do": [{"do": "counters", "n": 2, "to": "creature you"}], "next": [4, 5]},
        {"name": "Lost Well", "do": [{"do": "scry", "n": 2}], "next": [5, 6]},
        {"name": "Trap!", "do": [{"do": "life", "n": -5, "who": "opps"}], "next": [7]},
        {"name": "Arena", "do": [{"do": "goad", "to": "creature opp"}], "next": [7, 8]},
        {"name": "Stash", "do": [{"do": "token", "name": "Treasure"}], "next": [8]},
        {"name": "Archives", "do": [{"do": "draw"}], "next": [9]},
        {"name": "Catacombs", "do": [{"do": "token", "name": "Skeleton 4/1"}], "next": [9]},
        {"name": "Throne of the Dead Three", "do": [{"do": "throne"}], "next": []}
    ]"#).expect("undercity"))
}
