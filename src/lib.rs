//! 立直麻将。四人或三人共用同一套状态；投影只给出当前席位获准看到的牌。
use agari::{
    context::{GameContext, WinType},
    hand::{self, KanType, Meld},
    parse::to_counts,
    rules::Rules,
    scoring::{ScoreLevel, calculate_score},
    tile::{Honor, Suit, Tile},
    yaku::detect_yaku_with_context,
};
use plugin_sdk::{AtpPlugin, PluginRng, abi::*, export_plugin};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
mod view;
type T = u8;
const WIND: [&str; 4] = ["东", "南", "西", "北"];
const HON: [Honor; 7] = [
    Honor::East,
    Honor::South,
    Honor::West,
    Honor::North,
    Honor::White,
    Honor::Green,
    Honor::Red,
];
fn base(t: T) -> T {
    if t >= 34 { 4 + 9 * (t - 34) } else { t }
}
fn tile(t: T) -> Tile {
    let n = base(t);
    if n >= 27 {
        Tile::Honor(HON[(n - 27) as usize])
    } else {
        Tile::suited(
            [Suit::Man, Suit::Pin, Suit::Sou][(n / 9) as usize],
            n % 9 + 1,
        )
    }
}
fn name(t: T) -> String {
    let n = base(t);
    if n >= 27 {
        return ["东", "南", "西", "北", "白", "发", "中"][(n - 27) as usize].into();
    }
    format!(
        "{}{}{}",
        if t >= 34 { "赤" } else { "" },
        n % 9 + 1,
        ["万", "筒", "索"][(n / 9) as usize]
    )
}
fn names(h: &[T]) -> String {
    h.iter().copied().map(name).collect::<Vec<_>>().join(" ")
}
fn unique(h: &[T]) -> Vec<T> {
    let mut v = h.to_vec();
    v.sort_unstable();
    v.dedup();
    v
}
fn take(h: &mut Vec<T>, t: T) {
    let i = h.iter().rposition(|&a| a == t).unwrap();
    h.remove(i);
}
fn count(h: &[T]) -> [u8; 34] {
    let mut c = [0; 34];
    for &t in h {
        c[base(t) as usize] += 1
    }
    c
}
// 每次只尝试最小剩余牌的刻子和顺子，避免枚举所有排列。
fn groups(mut c: [T; 34], mut i: usize) -> bool {
    while i < 34 && c[i] == 0 {
        i += 1
    }
    if i == 34 {
        return true;
    }
    if c[i] >= 3 {
        c[i] -= 3;
        if groups(c, i) {
            return true;
        }
        c[i] += 3
    }
    if i < 27 && i % 9 < 7 && c[i + 1] > 0 && c[i + 2] > 0 {
        c[i] -= 1;
        c[i + 1] -= 1;
        c[i + 2] -= 1;
        return groups(c, i);
    }
    false
}
fn wall_tiles(sanma: bool) -> Vec<T> {
    let mut wall = vec![];
    for i in 0..34 {
        if sanma && (1..8).contains(&i) {
            continue;
        }
        for copy in 0..4 {
            let red = copy == 0 && (i == 13 || i == 22 || (!sanma && i == 4));
            wall.push(if red { 34 + (i - 4) / 9 } else { i });
        }
    }
    wall
}
fn terminal(t: T) -> bool {
    let b = base(t);
    b >= 27 || b % 9 == 0 || b % 9 == 8
}
fn orphans(h: &[T]) -> usize {
    let c = count(h);
    [0, 8, 9, 17, 18, 26, 27, 28, 29, 30, 31, 32, 33]
        .iter()
        .filter(|&&i| c[i] > 0)
        .count()
}
fn complete(mut c: [T; 34], closed14: bool) -> bool {
    if closed14
        && (c.iter().filter(|&&x| x == 2).count() == 7
            || [0, 8, 9, 17, 18, 26, 27, 28, 29, 30, 31, 32, 33]
                .iter()
                .all(|&i| c[i] > 0)
                && c.iter()
                    .enumerate()
                    .any(|(i, &n)| n == 2 && (i >= 27 || i % 9 == 0 || i % 9 == 8)))
    {
        return true;
    }
    for i in 0..34 {
        if c[i] >= 2 {
            c[i] -= 2;
            if groups(c, 0) {
                return true;
            }
            c[i] += 2
        }
    }
    false
}
fn waits(h: &[T]) -> Vec<T> {
    shaped_waits(h, 0)
}
/// 副露已经占掉的面子不再交给闭牌拆解。门清仍走余数筛选，避免每巡枚举全部牌。
fn shaped_waits(h: &[T], melds: usize) -> Vec<T> {
    let c = count(h);
    let mut rem = [0u8; 10];
    for i in 0..34 {
        rem[if i < 27 { i / 9 } else { i - 24 }] += c[i]
    }
    // 只有六对单骑或至少十二种幺九才可能绕过面子余数筛选。
    let special = melds == 0
        && h.len() == 13
        && (c.iter().filter(|&&v| v == 2).count() == 6
            || [0, 8, 9, 17, 18, 26, 27, 28, 29, 30, 31, 32, 33]
                .iter()
                .filter(|&&i| c[i] > 0)
                .count()
                >= 12);
    (0..34)
        .filter(|&t| {
            let i = t as usize;
            if c[i] >= 4 {
                return false;
            }
            if melds == 0 {
                let mut r = rem;
                r[if i < 27 { i / 9 } else { i - 24 }] += 1;
                if !special && r.iter().any(|x| x % 3 == 1) {
                    return false;
                }
            }
            let mut d = c;
            d[i] += 1;
            complete(d, melds == 0 && h.len() == 13)
        })
        .collect()
}
#[derive(Default, Serialize, Deserialize, Clone)]
struct Set {
    kind: String,
    tiles: Vec<T>,
    from: usize,
    /// 横置牌来自哪一张实际舍牌，区分赤五和普通五。
    #[serde(default)]
    taken: Option<T>,
}
#[derive(Default, Serialize, Deserialize, Clone)]
struct Seat {
    hand: Vec<T>,
    sets: Vec<Set>,
    river: Vec<T>,
    called: Vec<usize>,
    reach: usize,
    double: bool,
    ippatsu: bool,
    furiten: bool,
    wait: Vec<T>,
    /// 三人拔北张数。北不计入副露，手牌仍然门清。
    #[serde(default)]
    nuki: u8,
}
/// 舍牌候选的私有事实；不同席位可以独立听同一组牌。
#[derive(Serialize)]
struct WaitHint {
    wait: Vec<T>,
    furiten: bool,
}
impl std::fmt::Display for WaitHint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {}",
            if self.furiten { "振听" } else { "听" },
            names(&self.wait)
        )
    }
}
impl Seat {
    fn closed(&self) -> bool {
        self.sets.iter().all(|s| s.kind == "暗杠")
    }
    fn refresh(&mut self) {
        self.wait = if self.sets.is_empty() {
            waits(&self.hand)
        } else {
            shaped_waits(&self.hand, self.sets.len())
        };
        self.wait.retain(|&t| {
            self.sets
                .iter()
                .flat_map(|m| &m.tiles)
                .chain(&self.hand)
                .filter(|&&x| base(x) == t)
                .count()
                < 4
        })
    }
    fn furiten_reason(&self) -> Option<&'static str> {
        if self.furiten && self.reach > 0 {
            Some("riichi_furiten")
        } else if self.river.iter().any(|&x| self.wait.contains(&base(x))) {
            Some("discarded_wait")
        } else if self.furiten {
            Some("temporary_furiten")
        } else {
            None
        }
    }
    fn blocked(&self) -> bool {
        self.furiten_reason().is_some()
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
enum Act {
    Discard(T),
    Reach(T),
    Tsumo,
    Ron,
    Call(String, Vec<T>),
    Closed(T),
    Add(T),
    Kita(T),
    Nine,
    Pass,
    Next,
}
use Act::*;
/// 房间缺省值与原版一致，旧牌谱未保存配置时仍能投影。
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(default)]
struct Options {
    nine: bool,
    winds: bool,
    four_kans: bool,
    all_reach: bool,
    nagashi: bool,
    pao: bool,
    kokushi_rob: bool,
    multi_ron: bool,
    triple_draw: bool,
    extend: bool,
    bust: bool,
    agari_yame: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            nine: true,
            winds: true,
            four_kans: true,
            all_reach: true,
            nagashi: true,
            pao: true,
            kokushi_rob: true,
            multi_ron: false,
            triple_draw: false,
            extend: false,
            bust: true,
            agari_yame: false,
        }
    }
}

/// 读取本局房规。缺省字段沿用默认值，类型或对局长度非法时拒绝开局。
fn read_room_config(config: &Value, seats: usize) -> Result<(Options, usize), AbiError> {
    let object = match config {
        Value::Null => None,
        Value::Object(map) => Some(map),
        _ => return Err(AbiError::new("config", "开局配置须为对象")),
    };
    let length = match object.and_then(|map| map.get("length")) {
        None | Some(Value::Null) => "single",
        Some(Value::String(value)) if matches!(value.as_str(), "single" | "east" | "south") => {
            value.as_str()
        }
        _ => {
            return Err(AbiError::new("config", "对局长度须为一局、东风战或半庄"));
        }
    };
    let mut rest = config.clone();
    if let Some(map) = rest.as_object_mut() {
        map.remove("length");
    }
    let options = if rest.is_null() || rest.as_object().is_some_and(|map| map.is_empty()) {
        Options::default()
    } else {
        serde_json::from_value(rest)
            .map_err(|error| AbiError::new("config", format!("房规无法解析：{error}")))?
    };
    let limit = match length {
        "east" => seats,
        "south" => seats * 2,
        _ => 1,
    };
    Ok((options, limit))
}

/// 单条役种计分明细，供结算横幅逐项展示。
#[derive(Serialize, Deserialize, Clone)]
struct YakuItem {
    name: String,
    han: u8,
    #[serde(default)]
    yakuman: u8,
}
/// 各类宝牌张数明细。
#[derive(Default, Serialize, Deserialize, Clone)]
struct DoraSummary {
    regular: u8,
    aka: u8,
    ura: u8,
    nuki: u8,
}
/// 只记录已经成立的和牌。尚未完成的多家荣和询问不可提前摊牌。
#[derive(Serialize, Deserialize)]
struct Win {
    seat: usize,
    tile: T,
    tsumo: bool,
    level: String,
    details: String,
    fu: Value,
    #[serde(default)]
    yaku: Vec<YakuItem>,
    #[serde(default)]
    dora: DoraSummary,
    #[serde(default)]
    han: u8,
    #[serde(default)]
    fu_total: u8,
    #[serde(default)]
    points: u32,
    #[serde(default)]
    from_dealer: Option<u32>,
    #[serde(default)]
    from_non_dealer: Option<u32>,
    #[serde(default)]
    counted_yakuman: bool,
    #[serde(default)]
    pao: String,
    // 逐笔记录本场加算、包牌分摊后的实际转移，供托另列。
    #[serde(default)]
    transfers: [i32; 4],
    #[serde(default)]
    awarded_pot: i32,
}
#[derive(Default, Serialize, Deserialize)]
struct Game {
    #[serde(default)]
    options: Options,
    #[serde(default)]
    rons: Vec<usize>,
    #[serde(default)]
    wins: Vec<Win>,
    #[serde(default)]
    delta: [i32; 4],
    #[serde(default)]
    exhaustive_draw: bool,
    room: String,
    seats: Vec<PlayerSeatView>,
    p: [Seat; 4],
    points: [i32; 4],
    limit: usize,
    round: usize,
    honba: i32,
    pot: i32,
    serial: u32,
    wall: Vec<T>,
    dead: Vec<T>,
    kan: usize,
    /// 已经取走的岭上张数。杠与拔北共用四张岭上，只有杠增加宝牌指示牌。
    #[serde(default)]
    rin: usize,
    /// 已经成立的杠的申报者。四人各杠一次时四杠散了。
    #[serde(default)]
    kans: Vec<usize>,
    /// 大三元、大四喜、四杠子的包牌席。只在对应役成立时改写支付。
    #[serde(default)]
    pao_d: Option<usize>,
    #[serde(default)]
    pao_w: Option<usize>,
    #[serde(default)]
    pao_k: Option<usize>,
    /// 暗杠尚未成立，正在询问国士抢杠。
    #[serde(default)]
    rob: bool,
    turn: usize,
    draw: Option<T>,
    rinshan: bool,
    ban: Vec<T>,
    last: Option<T>,
    adding: bool,
    pending: bool,
    queue: Vec<(usize, Vec<Act>)>,
    result: String,
    done: bool,
    repeat: bool,
    won: bool,
    reveal: Option<usize>,
    note: String,
}
impl Game {
    fn n(&self) -> usize {
        self.seats.len()
    }
    fn dealer(&self) -> usize {
        self.round % self.n()
    }
    fn wind(&self, i: usize) -> usize {
        (i + self.n() - self.dealer()) % self.n()
    }
    fn actor(&self) -> usize {
        self.queue.first().map_or(self.turn, |x| x.0)
    }
    fn phase(&self) -> Phase {
        Phase {
            name: if self.done {
                "finished"
            } else if !self.result.is_empty() {
                "settle"
            } else if self.queue.is_empty() {
                "play"
            } else {
                "claim"
            }
            .into(),
            round_num: self.serial,
            floor_mode: FloorMode::Sequential,
            active_speaker_id: (!self.done).then(|| self.seats[self.actor()].actor_id.clone()),
        }
    }
    fn deal(&mut self, rng: &mut impl PluginRng) {
        let n = self.n();
        let turn = self.dealer();
        *self = Game {
            options: self.options,
            room: std::mem::take(&mut self.room),
            seats: std::mem::take(&mut self.seats),
            points: self.points,
            limit: self.limit,
            round: self.round,
            honba: self.honba,
            pot: self.pot,
            serial: self.serial + 1,
            turn,
            ..Default::default()
        };
        self.wall = wall_tiles(n == 3);
        rng.shuffle(&mut self.wall);
        self.dead = self.wall.split_off(if n == 3 { 94 } else { 122 });
        for i in 0..n {
            self.p[i].hand = self.wall.split_off(self.wall.len() - 13);
            self.p[i].refresh()
        }
        self.draw_live()
    }
    fn take_draw(&mut self, t: T) {
        self.ban.clear();
        self.last = None;
        self.draw = Some(t);
        let p = &mut self.p[self.turn];
        if p.reach == 0 {
            p.furiten = false
        }
        p.hand.sort_by_key(|&x| base(x));
        p.hand.push(t)
    }
    fn draw_live(&mut self) {
        let t = self.wall.pop().unwrap();
        self.rinshan = false;
        self.take_draw(t)
    }
    /// 岭上牌补入。只有开杠的补牌记岭上开花，并多翻一张宝牌。
    fn draw_dead(&mut self, rinshan_yaku: bool) {
        let n = self.rin;
        self.rin += 1;
        if rinshan_yaku {
            self.kan += 1
        }
        let t = std::mem::replace(&mut self.dead[n], self.wall.pop().unwrap());
        self.rinshan = rinshan_yaku;
        self.take_draw(t)
    }
    fn ind(&self, ura: bool) -> Vec<T> {
        (0..=self.kan)
            .map(|n| self.dead[4 + 2 * n + ura as usize])
            .collect()
    }
    fn clean(&self) -> bool {
        self.p.iter().all(|p| p.sets.is_empty())
    }
    fn score(&self, i: usize, t: T, tsumo: bool) -> Option<(u32, [i32; 4], Win)> {
        let p = &self.p[i];
        if !p.wait.contains(&base(t)) || (!tsumo && p.blocked()) {
            return None;
        }
        let mut h = p.hand.clone();
        if !tsumo {
            h.push(t)
        }
        let mut ctx = GameContext::new(
            if tsumo { WinType::Tsumo } else { WinType::Ron },
            HON[(self.round / self.n()).min(3)],
            HON[self.wind(i)],
        )
        .with_winning_tile(tile(t))
        .with_rules(if self.n() == 3 {
            Rules::sanma()
        } else {
            Rules::default()
        });
        ctx.nukidora = p.nuki;
        ctx.is_open = !p.closed();
        ctx.is_riichi = p.reach > 0;
        ctx.is_double_riichi = p.double;
        ctx.is_ippatsu = p.ippatsu;
        ctx.is_rinshan = tsumo && self.rinshan;
        ctx.is_chankan = self.adding || self.rob;
        ctx.is_last_tile = self.wall.is_empty() && !ctx.is_rinshan;
        let first = self.clean() && p.river.is_empty() && p.nuki == 0 && self.rin == 0;
        ctx.is_tenhou = tsumo && first && i == self.dealer();
        ctx.is_chiihou = tsumo && first && i != self.dealer();
        ctx.dora_indicators = self.ind(false).into_iter().map(tile).collect();
        if p.reach > 0 {
            ctx.ura_dora_indicators = self.ind(true).into_iter().map(tile).collect()
        }
        let tiles = h.iter().copied().map(tile).collect::<Vec<_>>();
        let c = to_counts(&tiles);
        let mut sets = vec![];
        for m in &p.sets {
            let x = tile(m.tiles[0]);
            sets.push(match m.kind.as_str() {
                "吃" => Meld::shuntsu_open(x),
                "碰" => Meld::koutsu_open(x),
                "暗杠" => Meld::kan(x, KanType::Closed),
                "加杠" => Meld::kan(x, KanType::Added),
                _ => Meld::kan(x, KanType::Open),
            });
            h.extend(&m.tiles)
        }
        ctx.aka_count = h.iter().filter(|&&x| x >= 34).count() as u8;
        let all = to_counts(&h.into_iter().map(tile).collect::<Vec<_>>());
        let structures = if sets.is_empty() {
            hand::decompose_hand(&c)
        } else {
            hand::decompose_hand_with_melds(&c, &sets)
        };
        let best = structures.iter().filter_map(|s| {
            let y = detect_yaku_with_context(s, &all, &ctx);
            if y.yaku_list.is_empty() {
                return None;
            }
            let keys: Vec<_> = y.yaku_list.iter().map(|k| format!("{k:?}")).collect();
            // 普通和牌不能抢暗杠，只有国士无双可以。
            if self.rob && !keys.iter().any(|k| k.starts_with("Kokushi")) {
                return None;
            }
            let score = calculate_score(s, &y, &ctx);
            let pay = score.payment;
            let mut d = [0; 4];
            for j in 0..self.n() {
                if j != i && (tsumo || j == self.turn) {
                    let v = if !tsumo {
                        pay.total
                    } else if j == self.dealer() {
                        pay.from_dealer.unwrap()
                    } else {
                        pay.from_non_dealer.unwrap()
                    } as i32
                        + self.honba * if tsumo { 100 } else { 300 };
                    d[j] -= v;
                    d[i] += v
                }
            }
            let (who, d) = self.settle_pao(&keys, d);
            let mut round_wind_used = false;
            let mut yaku_items = Vec::with_capacity(y.yaku_list.len());
            let mut text_parts = Vec::with_capacity(y.yaku_list.len());
            for (k, yaku) in keys.iter().zip(&y.yaku_list) {
                let han = if ctx.is_open {
                    yaku.han_open().unwrap_or_else(|| yaku.han())
                } else {
                    yaku.han()
                };
                let label = match k.as_str() {
                    "Yakuhai(East)" | "Yakuhai(South)" | "Yakuhai(West)" | "Yakuhai(North)" => {
                        let wind_ch = match k.as_str() {
                            "Yakuhai(East)" => "东",
                            "Yakuhai(South)" => "南",
                            "Yakuhai(West)" => "西",
                            _ => "北",
                        };
                        let h = match k.as_str() {
                            "Yakuhai(East)" => Honor::East,
                            "Yakuhai(South)" => Honor::South,
                            "Yakuhai(West)" => Honor::West,
                            _ => Honor::North,
                        };
                        if h == ctx.round_wind && !round_wind_used {
                            round_wind_used = true;
                            format!("场风{wind_ch}")
                        } else if h == ctx.seat_wind {
                            format!("自风{wind_ch}")
                        } else {
                            view::yaku(k).into()
                        }
                    }
                    _ => view::yaku(k).into(),
                };
                let yakuman = if yaku.is_yakuman() {
                    (han / 13).max(1)
                } else {
                    0
                };
                if yakuman > 0 {
                    text_parts.push(label.clone());
                } else {
                    text_parts.push(format!("{label} {han}番"));
                }
                yaku_items.push(YakuItem {
                    name: label,
                    han,
                    yakuman,
                });
            }
            let ys = text_parts.join("、");
            let nuki = if y.nuki_dora > 0 {
                format!(" 拔{}", y.nuki_dora)
            } else {
                String::new()
            };
            let tail = if who.is_empty() {
                String::new()
            } else {
                format!(" · {who}")
            };
            let level = match score.score_level {
                ScoreLevel::Normal => String::new(),
                ScoreLevel::Mangan => "满贯".into(),
                ScoreLevel::Haneman => "跳满".into(),
                ScoreLevel::Baiman => "倍满".into(),
                ScoreLevel::Sanbaiman => "三倍满".into(),
                ScoreLevel::Yakuman(1) => "役满".into(),
                ScoreLevel::Yakuman(n) => format!("{n}倍役满"),
            };
            Some((
                pay.total,
                d,
                Win {
                    seat: i,
                    tile: t,
                    tsumo,
                    level,
                    fu: json!(score.fu.breakdown),
                    details: format!(
                        "{ys} · {}番{}符 · {}点（宝{} 赤{} 里{}{nuki}）{tail}",
                        score.han,
                        score.fu.total,
                        pay.total,
                        y.regular_dora,
                        y.aka_dora,
                        y.ura_dora
                    ),
                    yaku: yaku_items,
                    dora: DoraSummary {
                        regular: y.regular_dora,
                        aka: y.aka_dora,
                        ura: y.ura_dora,
                        nuki: y.nuki_dora,
                    },
                    han: score.han,
                    fu_total: score.fu.total,
                    points: pay.total,
                    from_dealer: pay.from_dealer,
                    from_non_dealer: pay.from_non_dealer,
                    counted_yakuman: score.is_counted_yakuman,
                    pao: who,
                    transfers: d,
                    awarded_pot: 0,
                },
            ))
        });
        best.max_by_key(|a| a.0)
    }
    /// 包牌者承担全部支付。多家包牌时平分，余数留给先形成包牌的一家。
    fn settle_pao(&self, keys: &[String], mut d: [i32; 4]) -> (String, [i32; 4]) {
        if !self.options.pao {
            return (String::new(), d);
        }
        let mut who = vec![];
        if keys.iter().any(|k| k == "Daisangen") {
            who.extend(self.pao_d)
        }
        if keys.iter().any(|k| k == "Daisuushii") {
            who.extend(self.pao_w)
        }
        if keys.iter().any(|k| k == "SuuKantsu") {
            who.extend(self.pao_k)
        }
        who.sort_unstable();
        who.dedup();
        if who.is_empty() {
            return (String::new(), d);
        }
        let loss: i32 = (0..self.n()).map(|j| d[j].min(0)).sum();
        for j in 0..self.n() {
            if d[j] < 0 {
                d[j] = 0
            }
        }
        let each = loss / who.len() as i32;
        let rem = loss - each * who.len() as i32;
        for (k, &p) in who.iter().enumerate() {
            d[p] += each + if k == 0 { rem } else { 0 }
        }
        (
            who.iter()
                .map(|&p| format!("{}家包牌", WIND[self.wind(p)]))
                .collect::<Vec<_>>()
                .join("、"),
            d,
        )
    }

    fn actions(&self) -> Vec<Act> {
        self.actions_with_waits(None)
    }
    /// 仅当前行动者投影需要逐张舍牌提示。复用立直的拆牌结果，包含副露后的听口。
    fn actions_with_waits(&self, mut hints: Option<&mut BTreeMap<T, WaitHint>>) -> Vec<Act> {
        if self.done {
            return vec![];
        }
        if !self.result.is_empty() {
            return vec![Next];
        }
        if let Some((_, v)) = self.queue.first() {
            return v.clone();
        }
        let p = &self.p[self.turn];
        let mut a = vec![];
        if let Some(t) = self.draw {
            if self.score(self.turn, t, true).is_some() {
                a.push(Tsumo)
            }
        }
        if self.options.nine
            && self.draw.is_some()
            && p.river.is_empty()
            && self.rin == 0
            && self.p.iter().take(self.n()).all(|s| s.sets.is_empty())
            && orphans(&p.hand) >= 9
        {
            a.push(Nine)
        }
        let c = count(&p.hand);
        for t in unique(&p.hand) {
            if self.ban.contains(&base(t)) {
                continue;
            }
            if self.draw.is_some() && !self.wall.is_empty() && self.rin < 4 {
                if t < 34 && c[t as usize] == 4 {
                    let rest = p
                        .hand
                        .iter()
                        .copied()
                        .filter(|&x| base(x) != t)
                        .collect::<Vec<_>>();
                    if p.reach == 0
                        || (self.draw.map(base) == Some(t)
                            && !p.wait.contains(&t)
                            && shaped_waits(&rest, p.sets.len() + 1) == p.wait)
                    {
                        a.push(Closed(t))
                    }
                }
                if p.reach == 0
                    && p.sets
                        .iter()
                        .any(|m| m.kind == "碰" && base(m.tiles[0]) == base(t))
                {
                    a.push(Add(t))
                }
            }
            if p.reach > 0 && self.draw != Some(t) {
                continue;
            }
            a.push(Discard(t));
            let may_reach = p.reach == 0
                && p.closed()
                && self.points[self.turn] >= 1000
                && self.wall.len() >= 4;
            if may_reach || hints.is_some() {
                let mut q = Seat {
                    hand: p.hand.clone(),
                    sets: p.sets.clone(),
                    ..Default::default()
                };
                take(&mut q.hand, t);
                q.refresh();
                if !q.wait.is_empty() {
                    if may_reach {
                        a.push(Reach(t));
                    }
                    if let Some(map) = hints.as_deref_mut() {
                        let blocked = p.furiten
                            || p.river
                                .iter()
                                .chain([&t])
                                .any(|&x| q.wait.contains(&base(x)));
                        map.insert(
                            t,
                            WaitHint {
                                wait: q.wait,
                                furiten: blocked,
                            },
                        );
                    }
                }
            }
        }
        if self.n() == 3 && self.rin < 4 && !self.wall.is_empty() {
            for t in unique(&p.hand).into_iter().filter(|&t| base(t) == 30) {
                if p.reach == 0 || self.draw == Some(t) {
                    a.push(Kita(t))
                }
            }
        }
        a
    }
    fn interrupt(&mut self) {
        for p in &mut self.p {
            p.ippatsu = false
        }
    }
    fn ask(&mut self, t: T) {
        self.draw = None;
        self.last = Some(t);
        self.queue.clear();
        let n = base(t);
        for k in 1..self.n() {
            let i = (self.turn + k) % self.n();
            if self.score(i, t, false).is_some() {
                self.queue.push((i, vec![Ron, Pass]))
            } else if self.p[i].wait.contains(&n) {
                self.p[i].furiten = true
            }
        }
        if !self.adding && !self.wall.is_empty() {
            for k in 1..self.n() {
                let i = (self.turn + k) % self.n();
                let p = &self.p[i];
                if p.reach > 0 {
                    continue;
                }
                let same = p
                    .hand
                    .iter()
                    .copied()
                    .filter(|&x| base(x) == n)
                    .collect::<Vec<_>>();
                let mut v = vec![];
                if same.len() == 3 && self.rin < 4 {
                    v.push(Call("明杠".into(), same.clone()))
                }
                for x in 0..same.len() {
                    for y in x + 1..same.len() {
                        let mut pair = vec![same[x], same[y]];
                        pair.sort();
                        let a = Call("碰".into(), pair);
                        if !v.contains(&a) {
                            v.push(a)
                        }
                    }
                }
                if !v.is_empty() {
                    v.push(Pass);
                    self.queue.push((i, v))
                }
            }
            let i = (self.turn + 1) % self.n();
            let p = &self.p[i];
            if self.n() == 4 && n < 27 && p.reach == 0 {
                let mut v = vec![];
                let u = unique(&p.hand);
                for &x in &u {
                    for &y in &u {
                        if base(x) >= base(y) {
                            continue;
                        }
                        let mut b = [base(x), base(y), n];
                        b.sort();
                        if b[0] / 9 == b[2] / 9 && b[0] + 1 == b[1] && b[1] + 1 == b[2] {
                            let mut h = p.hand.clone();
                            take(&mut h, x);
                            take(&mut h, y);
                            if h.iter().any(|&z| !forbid(n, &b).contains(&base(z))) {
                                v.push(Call("吃".into(), vec![x, y]))
                            }
                        }
                    }
                }
                if !v.is_empty() {
                    v.push(Pass);
                    self.queue.push((i, v))
                }
            }
        }
        self.advance()
    }
    fn accept(&mut self) {
        if self.pending {
            self.pending = false;
            self.points[self.turn] -= 1000;
            self.pot += 1000
        }
    }
    fn advance(&mut self) {
        if self.queue.iter().any(|(_, a)| a.contains(&Ron)) {
            return;
        }
        if !self.rons.is_empty() {
            self.resolve_wins(false);
            return;
        }
        self.accept();
        if !self.queue.is_empty() {
            return;
        }
        if self.rob {
            let t = self.last.unwrap();
            self.rob = false;
            self.last = None;
            self.draw = None;
            self.commit_closed(t);
            return;
        }
        if self.adding {
            self.adding = false;
            let t = self.last.unwrap();
            let p = &mut self.p[self.turn];
            take(&mut p.hand, t);
            let m = p
                .sets
                .iter_mut()
                .find(|m| m.kind == "碰" && base(m.tiles[0]) == base(t))
                .unwrap();
            m.tiles.push(t);
            m.kind = "加杠".into();
            p.refresh();
            self.after_kan(self.turn);
            return;
        }
        if self.options.winds && self.suufon() {
            self.abort("四风连打");
            return;
        }
        if self.options.all_reach && self.p.iter().take(self.n()).all(|p| p.reach > 0) {
            self.abort(if self.n() == 4 {
                "四家立直"
            } else {
                "三家立直"
            });
            return;
        }
        if self.wall.is_empty() {
            self.exhaustive();
            return;
        }
        self.turn = (self.turn + 1) % self.n();
        self.draw_live()
    }
    fn suufon(&self) -> bool {
        self.n() == 4
            && self
                .p
                .iter()
                .take(4)
                .all(|p| p.sets.is_empty() && p.river.len() == 1)
            && (27..31).contains(&base(self.p[0].river[0]))
            && self
                .p
                .iter()
                .take(4)
                .all(|p| base(p.river[0]) == base(self.p[0].river[0]))
    }
    fn abort(&mut self, msg: &str) {
        self.repeat = true;
        self.won = false;
        self.finish(msg.into(), [0; 4])
    }
    fn nagashi(&self, i: usize) -> bool {
        let p = &self.p[i];
        !p.river.is_empty() && p.called.is_empty() && p.river.iter().copied().all(terminal)
    }
    fn exhaustive(&mut self) {
        self.exhaustive_draw = true;
        let n = self.n();
        let flow: Vec<bool> = (0..n)
            .map(|i| self.options.nagashi && self.nagashi(i))
            .collect();
        let ten: Vec<bool> = (0..n)
            .map(|i| !self.p[i].wait.is_empty() || flow[i])
            .collect();
        let nten = ten.iter().filter(|x| **x).count();
        let mut delta = [0; 4];
        if nten > 0 && nten < n {
            let gain = 3000 / nten as i32;
            let loss = 3000 / (n - nten) as i32;
            for i in 0..n {
                delta[i] = if ten[i] { gain } else { -loss }
            }
        }
        let dealer = self.dealer();
        for i in 0..n {
            if !flow[i] {
                continue;
            }
            for j in 0..n {
                if j == i {
                    continue;
                }
                let v = (if i == dealer || j == dealer {
                    4000
                } else {
                    2000
                }) + self.honba * 100;
                delta[j] -= v;
                delta[i] += v
            }
        }
        self.repeat = ten[dealer];
        self.won = false;
        let mut parts = vec![];
        for i in 0..n {
            let real = !self.p[i].wait.is_empty();
            let label = match (real, flow[i]) {
                (false, false) => continue,
                (true, false) => format!("{}家听", WIND[self.wind(i)]),
                (false, true) => format!("{}家流局满贯", WIND[self.wind(i)]),
                (true, true) => format!("{}家听·流局满贯", WIND[self.wind(i)]),
            };
            parts.push(label)
        }
        self.finish(
            format!(
                "荒牌流局 · {}",
                if parts.is_empty() {
                    "无人听牌".into()
                } else {
                    parts.join("、")
                }
            ),
            delta,
        )
    }
    fn commit_closed(&mut self, t: T) {
        let i = self.turn;
        let p = &mut self.p[i];
        let tiles = p.hand.iter().copied().filter(|&x| base(x) == t).collect();
        p.hand.retain(|&x| base(x) != t);
        p.sets.push(Set {
            kind: "暗杠".into(),
            tiles,
            from: i,
            taken: None,
        });
        p.refresh();
        self.after_kan(i)
    }
    fn after_kan(&mut self, who: usize) {
        self.kans.push(who);
        if self.options.four_kans && self.kans.len() == 4 && self.kans.iter().any(|&s| s != who) {
            self.kan += 1;
            self.abort("四杠散了");
            return;
        }
        self.draw_dead(true)
    }
    /// 第三组三元、第四组风或第四个明杠由打出者包牌。
    fn note_pao(&mut self, kind: &str, tile: T, from: usize) {
        if kind == "吃" {
            return;
        }
        let sets = &self.p[self.turn].sets;
        let groups = |lo, hi| {
            sets.iter()
                .filter(|m| (lo..hi).contains(&base(m.tiles[0])))
                .count()
        };
        if (31..34).contains(&base(tile)) && groups(31, 34) == 3 && self.pao_d.is_none() {
            self.pao_d = Some(from)
        }
        if (27..31).contains(&base(tile)) && groups(27, 31) == 4 && self.pao_w.is_none() {
            self.pao_w = Some(from)
        }
        if kind == "明杠" && self.kans.len() == 3 && self.pao_k.is_none() {
            self.pao_k = Some(from)
        }
    }
    fn finish(&mut self, msg: String, mut d: [i32; 4]) {
        self.queue.clear();
        self.rob = false;
        self.adding = false;
        for i in 0..self.n() {
            self.points[i] += d[i]
        }
        let last = self.round + 1 >= self.limit;
        let goal = if self.n() == 3 { 40000 } else { 30000 };
        let reached = self.points[self.leader()] >= goal;
        // 东风延长至南场，半庄延长至西场。延长场达到返还点即结束，最多一圈。
        let extension = self.options.extend && self.round >= self.limit;
        self.done = self.limit == 1
            || (self.options.bust && self.points.iter().take(self.n()).any(|&x| x < 0))
            || (last
                && self.options.agari_yame
                && self.won
                && self.repeat
                && self.leader() == self.dealer()
                && (!self.options.extend || reached))
            || (extension
                && (reached || (self.round + 1 >= self.limit + self.n() && !self.repeat)))
            || (last && !self.repeat && (!self.options.extend || reached));
        if self.done && self.pot > 0 {
            let j = self.leader();
            self.points[j] += self.pot;
            d[j] += self.pot;
            self.pot = 0
        }
        self.delta = d;
        self.result = format!(
            "{} · {}",
            msg,
            (0..self.n())
                .map(|i| format!("{} {:+}", WIND[self.wind(i)], d[i]))
                .collect::<Vec<_>>()
                .join(" / ")
        )
    }
    fn leader(&self) -> usize {
        (0..self.n())
            .max_by_key(|&i| (self.points[i], self.n() - i))
            .unwrap()
    }
    fn resolve_wins(&mut self, tsumo: bool) {
        if self.pending {
            self.p[self.turn].reach = 0;
            self.pending = false;
        }
        let mut winners = std::mem::take(&mut self.rons);
        if winners.len() == 3 && self.options.triple_draw {
            self.abort("三家和了流局");
            return;
        }
        if !self.options.multi_ron {
            winners.truncate(1);
        }
        let t = if tsumo { self.draw } else { self.last }.unwrap();
        let mut delta = [0; 4];
        let mut lines = Vec::new();
        self.repeat = winners.contains(&self.dealer());
        self.reveal = winners.first().copied();
        self.won = true;
        for i in winners {
            let (_, d, mut win) = self.score(i, t, tsumo).unwrap();
            win.awarded_pot = self.pot;
            for j in 0..self.n() {
                delta[j] += d[j];
            }
            delta[i] += self.pot;
            self.pot = 0;
            lines.push(format!(
                "{}家{}{} {} · {} {}",
                WIND[self.wind(i)],
                if tsumo { "自摸" } else { "荣和" },
                if self.rob { "（抢暗杠）" } else { "" },
                name(t),
                win.level,
                win.details
            ));
            self.wins.push(win);
        }
        self.finish(lines.join(" ／ "), delta);
    }
    fn play(&mut self, a: Act, rng: &mut impl PluginRng) {
        let i = self.actor();
        let w = WIND[self.wind(i)];
        match a {
            Next => {
                if !self.repeat {
                    self.round += 1
                }
                self.honba = if self.won && !self.repeat {
                    0
                } else {
                    self.honba + 1
                };
                self.deal(rng)
            }
            Tsumo | Ron => {
                self.rons.push(i);
                if a == Ron && (self.options.multi_ron || self.options.triple_draw) {
                    self.queue.remove(0);
                    self.advance();
                } else {
                    self.resolve_wins(a == Tsumo);
                }
            }
            Nine => self.abort(&format!("{w}家九种九牌")),
            Kita(t) => {
                let p = &mut self.p[i];
                take(&mut p.hand, t);
                p.nuki += 1;
                p.refresh();
                self.note = format!("{w}家拔北");
                self.draw_dead(false)
            }
            Pass => {
                let (_, acts) = self.queue.remove(0);
                if acts.contains(&Ron) {
                    self.p[i].furiten = true
                }
                self.advance()
            }
            Discard(t) | Reach(t) => {
                let r = matches!(a, Reach(_));
                let clean = self.clean();
                let p = &mut self.p[i];
                take(&mut p.hand, t);
                p.river.push(t);
                p.ippatsu = r;
                self.pending = r;
                if r {
                    p.reach = p.river.len();
                    p.double = p.reach == 1 && clean
                }
                p.refresh();
                self.note = format!("{w}家{} {}", if r { "立直" } else { "打" }, name(t));
                self.ask(t)
            }
            Add(t) => {
                self.adding = true;
                self.interrupt();
                self.note = format!("{w}家加杠 {}", name(t));
                self.ask(t)
            }
            Closed(t) => {
                self.rob = true;
                self.last = Some(t);
                self.interrupt();
                self.note = format!("{w}家暗杠 {}", name(t));
                self.queue.clear();
                for k in 1..self.n() {
                    let seat = (self.turn + k) % self.n();
                    if self.options.kokushi_rob && self.score(seat, t, false).is_some() {
                        self.queue.push((seat, vec![Ron, Pass]))
                    }
                }
                self.advance()
            }
            Call(kind, mut tiles) => {
                let from = self.turn;
                let t = self.last.unwrap();
                let n = self.p[from].river.len();
                self.p[from].called.push(n);
                self.queue.clear();
                self.interrupt();
                self.turn = i;
                self.last = None;
                let p = &mut self.p[i];
                for &x in &tiles {
                    take(&mut p.hand, x)
                }
                tiles.push(t);
                tiles.sort_by_key(|&x| base(x));
                let kan = tiles.len() == 4;
                self.ban = if kind == "吃" {
                    forbid(
                        base(t),
                        &tiles.iter().copied().map(base).collect::<Vec<_>>(),
                    )
                } else {
                    vec![base(t)]
                };
                p.wait.clear();
                self.note = format!("{w}家{kind} {}", names(&tiles));
                p.sets.push(Set {
                    kind: kind.clone(),
                    tiles,
                    from,
                    taken: Some(t),
                });
                if kan {
                    p.refresh();
                }
                self.note_pao(&kind, t, from);
                if kan {
                    self.after_kan(i)
                }
            }
        }
    }
}
fn forbid(n: T, b: &[T]) -> Vec<T> {
    let mut v = vec![n];
    if b[0] == n && n % 9 < 6 {
        v.push(n + 3)
    }
    if b[2] == n && n % 9 >= 3 {
        v.push(n - 3)
    }
    v
}

/// 三人或四人牌局入口。
#[derive(Default)]
pub struct Riichi;
export_plugin!(Riichi);
#[cfg(test)]
mod tests;
