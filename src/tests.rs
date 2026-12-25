//! 计分、响应顺序、牌数守恒与跨席位隔离回归。
use super::*;
struct R(u64);
impl PluginRng for R {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        self.0
    }
}
fn new() -> Game {
    Game {
        points: [25000; 4],
        limit: 1,
        seats: (1..=4)
            .map(|n| PlayerSeatView {
                actor_id: format!("p{n}"),
                seat_no: n,
                display_name: format!("玩家{n}"),
            })
            .collect(),
        wall: vec![2; 20],
        dead: vec![29; 14],
        ..Default::default()
    }
}
fn ready() -> Game {
    let mut g = new();
    let p = &mut g.p[1];
    p.hand = vec![0, 1, 2, 12, 13, 14, 23, 24, 25, 19, 20, 31, 31];
    p.refresh();
    g
}
#[test]
fn special() {
    let a = [0, 8, 9, 17, 18, 26, 27, 28, 29, 30, 31, 32, 33];
    assert_eq!(waits(&a), a);
    let mut g = new();
    g.p[1].hand = a.to_vec();
    g.p[1].refresh();
    assert!(g.score(1, 27, false).unwrap().0 >= 32000);
    assert_eq!(
        waits(&[0, 0, 4, 34, 10, 10, 15, 15, 20, 20, 31, 31, 32]),
        vec![32]
    );
}
#[test]
fn yaku_and_furiten() {
    let mut g = ready();
    assert_eq!(g.p[1].wait, [18, 21]);
    assert!(g.score(1, 21, false).is_none());
    g.p[1].reach = 1;
    assert_eq!(g.score(1, 21, false).unwrap().0, 1300);
    g.p[1].river.push(18);
    assert!(g.score(1, 21, false).is_none());
    g.p[1].river.clear();
    g.ask(21);
    g.play(Pass, &mut R(1));
    assert!(g.p[1].furiten);
    let mut g = ready();
    g.wall.clear();
    g.ask(21);
    assert!(g.actions().contains(&Ron));
    g.play(Pass, &mut R(1));
    assert_eq!(g.points, [24000, 28000, 24000, 24000])
}
#[test]
fn declaration_ron() {
    let mut g = ready();
    g.p[1].reach = 1;
    g.p[0].hand.push(21);
    g.play(Reach(21), &mut R(1));
    assert_eq!(g.pot, 0);
    g.play(Ron, &mut R(1));
    assert_eq!(g.points, [23700, 26300, 25000, 25000]);
    assert_eq!(g.p[0].reach, 0)
}
#[test]
fn chankan() {
    let mut g = ready();
    g.p[0].hand.push(21);
    g.p[0].sets.push(Set {
        kind: "碰".into(),
        tiles: vec![21; 3],
        from: 3,
        taken: Some(21),
    });
    g.play(Add(21), &mut R(1));
    assert!(g.actions().contains(&Ron));
    g.play(Ron, &mut R(1));
    assert_eq!(g.kan, 0);
    assert!(g.result.contains("抢杠"))
}
#[test]
fn calls() {
    let mut g = new();
    g.p[1].hand = vec![3, 4, 34, 6, 8];
    g.p[2].hand = vec![5, 5];
    g.p[0].river.push(5);
    g.ask(5);
    assert_eq!(g.actor(), 2);
    g.play(Pass, &mut R(1));
    assert_eq!(g.actor(), 1);
    let a = Call("吃".into(), vec![3, 34]);
    assert!(g.actions().contains(&a));
    g.play(a, &mut R(1));
    assert_eq!(g.p[1].sets[0].tiles, [3, 34, 5]);
    assert_eq!(g.ban, [5, 2]);
    assert_eq!(g.p[0].called, [1]);
}
#[test]
fn kan_dead_wall() {
    let mut g = new();
    g.p[0].hand = vec![34, 4, 4, 4, 0, 1, 2, 9, 10, 11, 18, 19, 20, 27];
    g.draw = Some(4);
    assert!(g.actions().contains(&Closed(4)));
    g.play(Closed(4), &mut R(0));
    assert_eq!(
        (g.ind(false).len(), g.wall.len(), g.dead.len()),
        (2, 19, 14)
    );
    assert!(g.rinshan && g.p[0].closed())
}
#[test]
fn projection() {
    let mut g = new();
    g.deal(&mut R(3));
    let ctx = |access| ViewerContext {
        viewer_id: "p1".into(),
        access,
        role_id: None,
        team_id: None,
    };
    let raw = json!(g);
    let view = |access| {
        serde_json::from_value::<Game>(raw.clone())
            .unwrap()
            .view(ctx(access))
    };
    let v = view(ViewerAccess::Player);
    assert_eq!(v.private_state["hand"].as_array().unwrap().len(), 14);
    let a = g.fallback().action();
    assert!(g.legal("p2", &a).is_none());
    assert!(g.legal("p1", &a).is_some());
    for access in [
        ViewerAccess::Spectator,
        ViewerAccess::AuthorizedSpectator,
        ViewerAccess::GameMaster,
    ] {
        let s = view(access);
        assert_eq!(s.public_state, v.public_state);
        assert!(s.private_state.is_null() && s.allowed_actions.is_empty());
        assert!(!json!(s.ui_directives).to_string().contains("\"hand\""))
    }
}
fn conserved(g: &Game) {
    let n = g.seats.len();
    let mut all = g.wall.clone();
    all.extend(&g.dead);
    for p in g.p.iter().take(n) {
        all.extend(&p.hand);
        for m in &p.sets {
            all.extend(&m.tiles)
        }
        for (k, t) in p.river.iter().enumerate() {
            if !p.called.contains(&(k + 1)) {
                all.push(*t)
            }
        }
        for _ in 0..p.nuki {
            all.push(30)
        }
    }
    let c = count(&all);
    if n == 3 {
        for i in 0..34 {
            assert_eq!(c[i], if (1..8).contains(&i) { 0 } else { 4 }, "{i}");
        }
        assert_eq!(all.iter().filter(|&&t| t >= 34).count(), 2);
        assert_eq!(g.points.iter().sum::<i32>() + g.pot, 105000);
    } else {
        assert_eq!(c, [4; 34]);
        assert_eq!(all.iter().filter(|&&t| t >= 34).count(), 3);
        assert_eq!(g.points.iter().sum::<i32>() + g.pot, 100000);
    }
}
fn sanma() -> Game {
    let mut g = new();
    g.seats.pop();
    g.points = [35000, 35000, 35000, 0];
    g
}
#[test]
fn matches() {
    let mut wins = 0;
    for seed in 1..=12 {
        let mut r = R(seed);
        let mut g = new();
        g.limit = if seed % 2 == 0 { 4 } else { 8 };
        g.deal(&mut r);
        for _ in 0..3000 {
            conserved(&g);
            if g.done {
                break;
            }
            let a = if seed < 8 {
                g.fallback()
            } else {
                let v = g.actions();
                if v.iter().any(|a| matches!(a, Tsumo | Ron)) {
                    g.fallback()
                } else {
                    v[r.gen_range_usize(0..v.len())].clone()
                }
            };
            if matches!(a, Ron | Tsumo) {
                wins += 1
            }
            g.play(a, &mut r)
        }
        assert!(g.done);
        assert_eq!(g.pot, 0)
    }
    assert!(wins > 0)
}
#[test]
fn temporary_pass_and_head_bump() {
    let mut g = ready();
    g.p[1].hand[11] = 16;
    g.p[1].hand[12] = 16;
    g.p[1].refresh();
    g.p[2] = g.p[1].clone();
    g.ask(21);
    assert_eq!(g.actor(), 1);
    assert!(g.actions().contains(&Ron));
    g.play(Pass, &mut R(1));
    assert_eq!(g.actor(), 2);
    assert!(g.p[1].furiten);
    g.play(Pass, &mut R(1));
    while !g.queue.is_empty() {
        g.play(Pass, &mut R(1))
    }
    assert!(!g.p[1].furiten);
    assert!(g.p[2].furiten)
}
#[test]
fn tsumo_and_honba() {
    let mut g = ready();
    g.turn = 1;
    g.honba = 2;
    g.p[1].river.push(32);
    g.p[1].hand.push(21);
    g.draw = Some(21);
    let (v, d, _) = g.score(1, 21, true).unwrap();
    assert_eq!(v, 1100);
    assert_eq!(d, [-700, 1700, -500, -500]);
    g.play(Tsumo, &mut R(8));
    assert_eq!(g.points, [24300, 26700, 24500, 24500])
}
#[test]
fn carry_and_repeat() {
    let mut g = new();
    g.limit = 4;
    g.pot = 1000;
    g.points[1] -= 1000;
    g.repeat = true;
    g.finish("流局".into(), [0; 4]);
    g.play(Next, &mut R(3));
    assert_eq!((g.dealer(), g.honba, g.pot), (0, 1, 1000));
    g.round = 3;
    g.finish("流局".into(), [0; 4]);
    assert!(g.done);
    assert_eq!(g.points, [26000, 24000, 25000, 25000]);
    assert!(g.result.contains("+1000"))
}
fn dragons(from: usize) -> Vec<Set> {
    [31, 32, 33]
        .into_iter()
        .map(|t| Set {
            kind: "碰".into(),
            tiles: vec![t; 3],
            from,
            taken: Some(t),
        })
        .collect()
}
#[test]
fn abortives_and_nagashi() {
    let mut g = new();
    g.turn = 0;
    g.draw = Some(5);
    g.p[0].hand = vec![0, 8, 9, 17, 18, 26, 27, 28, 29, 1, 2, 3, 4, 5];
    assert!(g.actions().contains(&Nine));
    assert!(!matches!(g.fallback(), Nine));
    g.play(Nine, &mut R(1));
    assert!(g.repeat && g.result.contains("九种九牌"));
    assert_eq!(g.points, [25000; 4]);
    g.play(Next, &mut R(1));
    assert_eq!((g.dealer(), g.honba), (0, 1));

    let mut g = new();
    for p in &mut g.p {
        p.river.push(27)
    }
    g.advance();
    assert!(g.result.contains("四风连打") && g.repeat);

    let mut g = new();
    for p in &mut g.p {
        p.reach = 1
    }
    g.advance();
    assert!(g.result.contains("四家立直"));
    let mut g = sanma();
    for p in g.p.iter_mut().take(3) {
        p.reach = 1
    }
    g.wall = vec![1; 4];
    g.advance();
    assert!(g.result.contains("三家立直"));

    let mut g = new();
    g.wall.clear();
    g.p[0].river = vec![27, 31];
    g.advance();
    assert_eq!(g.points, [40000, 20000, 20000, 20000]);
    assert!(g.repeat && g.result.contains("流局满贯"));
}
#[test]
fn pao_and_kokushi_chankan() {
    let mut g = new();
    g.turn = 1;
    g.pao_d = Some(2);
    g.p[1].sets = dragons(2);
    g.p[1].hand = vec![9, 10, 11, 13];
    g.p[1].refresh();
    g.p[1].hand.push(13);
    g.draw = Some(13);
    let (_, d, msg) = g.score(1, 13, true).unwrap();
    assert!(
        msg.details.contains("大三元") && msg.details.contains("包牌"),
        "{}",
        msg.details
    );
    assert_eq!(d, [0, 32000, -32000, 0]);

    let mut g = sanma();
    g.turn = 1;
    g.p[1].sets = dragons(2);
    g.p[1].hand = vec![9, 10, 11, 13];
    g.p[1].refresh();
    g.p[1].hand.push(13);
    g.draw = Some(13);
    let (_, d, _) = g.score(1, 13, true).unwrap();
    assert_eq!(d[3], 0);
    assert_eq!(d.iter().sum::<i32>(), 0);
    assert_eq!(d[1], 24000);

    let mut g = ready();
    g.turn = 0;
    g.p[0].hand = vec![21, 21, 21, 21, 0, 1, 2, 9, 10, 11, 18, 19, 20, 5];
    g.draw = Some(21);
    g.play(Closed(21), &mut R(1));
    assert!(g.result.is_empty() && g.kan == 1, "{}", g.result);

    let mut g = new();
    g.turn = 0;
    g.p[0].hand = vec![33, 33, 33, 33, 0, 1, 2, 9, 10, 11, 18, 19, 20, 5];
    g.draw = Some(33);
    g.p[1].hand = vec![0, 0, 8, 9, 17, 18, 26, 27, 28, 29, 30, 31, 32];
    g.p[1].refresh();
    g.play(Closed(33), &mut R(1));
    assert_eq!(g.actor(), 1);
    assert!(g.actions().contains(&Ron));
    g.play(Ron, &mut R(1));
    assert!(
        g.result.contains("国士") && g.result.contains("抢暗杠"),
        "{}",
        g.result
    );
    assert_eq!(g.kan, 0);
    assert_eq!(g.points, [-7000, 57000, 25000, 25000]);
}
#[test]
fn sanma_table() {
    let mut g = sanma();
    g.deal(&mut R(9));
    conserved(&g);
    assert_eq!(g.p[0].hand.len(), 14);
    assert_eq!(
        (g.p[1].hand.len(), g.p[2].hand.len(), g.p[3].hand.len()),
        (13, 13, 0)
    );
    assert!(g.summary().contains("三人"));
    g.p[1].hand = vec![0, 0, 1, 2];
    g.turn = 0;
    g.wall.push(8);
    g.ask(0);
    assert!(
        g.queue
            .iter()
            .any(|(_, a)| a.iter().any(|x| matches!(x, Call(k, _) if k == "碰")))
    );
    assert!(
        !g.queue
            .iter()
            .any(|(_, a)| a.iter().any(|x| matches!(x, Call(k, _) if k == "吃")))
    );

    let mut g = sanma();
    g.turn = 0;
    g.wall = vec![29; 6];
    g.dead = vec![18; 14];
    g.p[0].hand = vec![30, 0, 0, 8, 8, 9, 9, 13, 13, 18, 18, 22, 22, 27];
    g.draw = Some(27);
    assert!(g.actions().contains(&Kita(30)));
    g.play(Kita(30), &mut R(1));
    assert_eq!(
        (g.p[0].nuki, g.kan, g.rin, g.p[0].hand.len()),
        (1, 0, 1, 14)
    );
    assert!(!g.p[0].hand.contains(&30));
}
#[test]
fn sanma_matches() {
    for seed in 1..=4 {
        let mut r = R(seed + 20);
        let mut g = sanma();
        g.limit = if seed % 2 == 0 { 3 } else { 6 };
        g.deal(&mut r);
        for _ in 0..4000 {
            conserved(&g);
            if g.done {
                break;
            }
            let a = if seed < 3 {
                g.fallback()
            } else {
                let v = g.actions();
                assert!(!v.is_empty(), "{}", g.note);
                if v.iter().any(|a| matches!(a, Tsumo | Ron)) {
                    g.fallback()
                } else {
                    v[r.gen_range_usize(0..v.len())].clone()
                }
            };
            g.play(a, &mut r)
        }
        assert!(g.done, "seed {seed} {}", g.result);
        assert_eq!(g.pot, 0);
    }
}
#[test]
fn riichi_ankan_keeps_the_wait() {
    let mut g = new();
    g.turn = 0;
    g.p[0].hand = vec![0, 0, 0, 3, 4, 5, 6, 7, 8, 13, 13, 22, 23];
    g.p[0].refresh();
    assert_eq!(g.p[0].wait, vec![21, 24]);
    g.p[0].hand.push(0);
    g.p[0].reach = 1;
    g.draw = Some(0);
    assert!(g.actions().contains(&Closed(0)));
}
#[test]
fn suukaikan_splits_responsibility() {
    let mut g = new();
    g.kans = vec![0, 0, 1];
    g.kan = 3;
    g.rin = 3;
    g.turn = 2;
    g.p[2].hand = vec![4, 4, 4, 4, 0, 1, 2, 9, 10, 11, 18, 19, 20, 27];
    g.draw = Some(4);
    g.play(Closed(4), &mut R(1));
    assert!(g.result.contains("四杠散了"), "{}", g.result);
    assert_eq!((g.kan, g.rin), (4, 3));

    let mut g = new();
    g.kans = vec![0, 0, 0];
    g.kan = 3;
    g.rin = 3;
    g.turn = 0;
    g.p[0].hand = vec![4, 4, 4, 4, 0, 1, 2, 9, 10, 11, 18, 19, 20, 27];
    g.draw = Some(4);
    let before = g.wall.len();
    g.play(Closed(4), &mut R(1));
    assert!(g.result.is_empty(), "{}", g.result);
    assert_eq!((g.kan, g.rin, g.wall.len()), (4, 4, before - 1));
}

// 公开投影与可选房规的回归。
fn spectator(g: &Game) -> ProjectedView {
    serde_json::from_value::<Game>(json!(g))
        .unwrap()
        .view(ViewerContext {
            viewer_id: "p1".into(),
            access: ViewerAccess::Spectator,
            role_id: None,
            team_id: None,
        })
}
#[test]
fn multiple_ron_keeps_claims_private_until_resolution() {
    let mut g = ready();
    g.p[1].reach = 1;
    g.p[2] = g.p[1].clone();
    g.pot = 2000;
    g.honba = 1;
    g.options.multi_ron = true;
    g.ask(21);
    g.play(Ron, &mut R(1));
    assert_eq!(g.actor(), 2);
    let pending = spectator(&g);
    assert!(pending.public_state["players"][1]["shown"].is_null());
    assert_eq!(pending.public_state["ura"], json!([]));
    g.play(Ron, &mut R(1));
    assert_eq!(g.delta, [-3200, 3600, 1600, 0]);
    assert_eq!(g.wins.len(), 2);
    let shown = spectator(&g);
    assert_eq!(shown.public_state["ura"], json!([29]));
    let wins = &shown.public_state["wins"];
    assert_eq!(wins[0]["transfers"], json!([-1600,1600,0,0]));
    assert_eq!(wins[1]["transfers"], json!([-1600,0,1600,0]));
    assert_eq!(wins[0]["awarded_pot"], 2000);
    assert_eq!(wins[1]["awarded_pot"], 0);
    for i in [1, 2] {
        assert!(shown.public_state["players"][i]["shown"].is_array());
    }
    assert!(shown.public_state["players"][0]["shown"].is_null());
}
#[test]
fn triple_ron_and_head_bump() {
    for (multi, triple, pass, count) in [
        (false, false, false, 1),
        (false, true, false, 0),
        (true, true, false, 0),
        (true, false, false, 3),
        (true, true, true, 2),
        (false, true, true, 1),
    ] {
        let mut g = ready();
        g.p[1].reach = 1;
        g.p[2] = g.p[1].clone();
        g.p[3] = g.p[1].clone();
        g.options.multi_ron = multi;
        g.options.triple_draw = triple;
        g.ask(21);
        while !g.done {
            assert!(g.actions().contains(&Ron));
            g.play(if pass && g.actor() == 2 { Pass } else { Ron }, &mut R(0));
        }
        assert_eq!(g.wins.len(), count);
        assert_eq!(g.delta[0], -1300 * count as i32);
        assert_eq!(g.delta.iter().sum::<i32>(), 0);
        if count == 0 {
            assert!(g.repeat && g.result.contains("三家和了"));
        } else {
            assert_eq!(g.wins[0].seat, 1);
        }
    }
}
#[test]
fn abortive_draw_and_kita_limits() {
    let mut g = ready();
    g.abort("九种九牌");
    let view = spectator(&g);
    assert!(view.public_state["players"][1]["shown"].is_null());
    assert!(!json!(view.ui_directives).to_string().contains("摊牌"));
    let mut g = sanma();
    g.rin = 4;
    g.p[1].hand = vec![6, 6, 6, 12];
    g.ask(6);
    assert!(g.actions().contains(&Call("碰".into(), vec![6, 6])));
    assert!(
        g.actions()
            .iter()
            .all(|a| !matches!(a,Call(s,_) if s=="明杠"))
    );
}
#[test]
fn end_conditions_and_room_settings_survive_deal() {
    let mut g = new();
    g.limit = 8;
    g.round = 7;
    g.options.extend = true;
    g.options.bust = false;
    g.finish("流局".into(), [0; 4]);
    assert!(!g.done);
    g.play(Next, &mut R(42));
    assert!(g.summary().contains("西1局") && g.options.extend && !g.options.bust);
    g.finish("自摸".into(), [5000, -5000, 0, 0]);
    assert!(g.done);
    let mut g = new();
    g.limit = 4;
    g.options.bust = false;
    g.finish("荣和".into(), [-32000, 32000, 0, 0]);
    assert!(!g.done);
    g.options.bust = true;
    g.finish("流局".into(), [0; 4]);
    assert!(g.done);
    let mut g = new();
    g.limit = 4;
    g.round = 3;
    g.repeat = true;
    g.won = true;
    g.finish("和牌".into(), [-3000, 0, 0, 3000]);
    assert!(!g.done);
    g.options.agari_yame = true;
    g.finish("和牌".into(), [0; 4]);
    assert!(g.done);
}
#[test]
fn configurable_abort_and_pao() {
    let mut g = new();
    g.options.winds = false;
    g.options.all_reach = false;
    for p in &mut g.p {
        p.river.push(27);
        p.reach = 1;
    }
    g.advance();
    assert!(g.result.is_empty());
    g.options.nagashi = false;
    g.exhaustive();
    assert_eq!(g.delta, [0; 4]);
    let mut g = new();
    g.pao_d = Some(1);
    g.options.pao = false;
    let d = [32000, -16000, -8000, -8000];
    assert_eq!(g.settle_pao(&["Daisangen".into()], d).1, d);
}
#[test]
fn match_matrix_with_extended_rules() {
    for n in [3, 4] {
        for rounds in [1, 2] {
            for seed in 1..=5 {
                let mut g = if n == 3 { sanma() } else { new() };
                g.limit = n * rounds;
                g.options.multi_ron = true;
                g.options.triple_draw = true;
                g.options.extend = true;
                g.options.agari_yame = true;
                let mut rng = R(seed + 1000);
                g.deal(&mut rng);
                for _ in 0..4000 {
                    conserved(&g);
                    if g.done {
                        break;
                    }
                    g.play(g.fallback(), &mut rng);
                }
                assert!(g.done && g.pot == 0, "{n}人 {rounds}圈 种子{seed}");
            }
        }
    }
}

#[test]
fn after_discard_is_private_and_marks_furiten() {
    let mut g = ready();
    g.turn = 1;
    g.p[1].river.push(18);
    g.take_draw(33);
    assert!(!json!(spectator(&g)).to_string().contains("after_discard"));
    let v = g.view(ViewerContext {
        access: ViewerAccess::Player,
        viewer_id: "p2".into(),
        role_id: None,
        team_id: None,
    });
    assert_eq!(
        v.private_state["after_discard"]["33"],
        json!({"furiten":true,"wait":[18,21]})
    );
    assert!(
        v.allowed_actions
            .iter()
            .any(|a| a.action_type == "reach_33" && a.label.contains("振听"))
    );
}

/// 门清立直七对子三番。用真实指示牌、赤五和里宝覆盖各档闲家荣和支付。
#[test]
fn score_limits_and_reveals() {
    for (indicators, red, level, payment) in [
        (1, false, "满贯", 8000),
        (1, true, "跳满", 12000),
        (2, true, "倍满", 16000),
        (4, false, "三倍满", 24000),
        (5, false, "役满", 32000),
    ] {
        let mut g = new();
        g.kan = (indicators - 1) / 2;
        g.dead[4..4 + indicators].copy_from_slice(&[8, 1, 3, 9, 11][..indicators]);
        let p = &mut g.p[1];
        p.hand = vec![
            0,
            0,
            2,
            2,
            4,
            if red { 34 } else { 4 },
            10,
            10,
            12,
            12,
            23,
            23,
            25,
        ];
        p.reach = 1;
        p.river.push(32);
        p.refresh();
        g.ask(25);
        g.play(Ron, &mut R(1));
        assert_eq!(g.wins[0].level, level, "{}", g.wins[0].details);
        assert_eq!(g.delta, [-payment, payment, 0, 0]);
        assert_eq!(
            spectator(&g).public_state["ura"].as_array().unwrap().len(),
            g.kan + 1
        );
    }
}

#[test]
fn hidden_opponent_tiles_cannot_change_another_projection() {
    let mut g = new();
    g.deal(&mut R(991));
    let project = |game: &Game, access| {
        let copy: Game = serde_json::from_value(json!(game)).unwrap();
        json!(copy.view(ViewerContext {
            viewer_id: "p1".into(),
            access,
            role_id: None,
            team_id: None
        }))
    };
    let before = project(&g, ViewerAccess::Player);
    let observer = project(&g, ViewerAccess::Spectator);
    g.p[2].hand = vec![0, 1, 2, 12, 13, 14, 23, 24, 25, 19, 20, 31, 31];
    g.p[2].refresh();
    g.p[2].furiten = true;
    g.dead[5] = 33;
    assert_eq!(project(&g, ViewerAccess::Player), before);
    assert_eq!(project(&g, ViewerAccess::Spectator), observer);
    assert_eq!(
        project(&g, ViewerAccess::AuthorizedReplay)["public_state"],
        observer["public_state"]
    );
    for data in [
        before,
        observer,
        project(&g, ViewerAccess::AuthorizedReplay),
    ] {
        assert_eq!(
            data["ui_directives"],
            json!([{
                "component": "layout",
                "root": {
                    "kind": "item",
                    "height": {"vh": 100},
                    "content": {"component": "sandbox_panel"}
                }
            }])
        );
    }
}

#[test]
fn rejects_invalid_room_config() {
    let players = (1..=4)
        .map(|n| RoomPlayer {
            id: format!("p{n}"),
            seat_no: n,
            display_name: format!("玩家{n}"),
            player_type: PlayerType::LocalHuman,
        })
        .collect::<Vec<_>>();
    let mut rng = R(1);
    let bad_length = Riichi.init_game(
        InitGameInput {
            room_id: "room".into(),
            config: json!({"length":"west"}),
            players: players.clone(),
            rng_seed: 1,
        },
        &mut rng,
    );
    assert!(bad_length.is_err());
    let bad_flag = Riichi.init_game(
        InitGameInput {
            room_id: "room".into(),
            config: json!({"length":"east","nine":"yes"}),
            players: players.clone(),
            rng_seed: 1,
        },
        &mut rng,
    );
    assert!(bad_flag.is_err());
    let ok = Riichi
        .init_game(
            InitGameInput {
                room_id: "room".into(),
                config: json!({"length":"east","nine":false}),
                players,
                rng_seed: 1,
            },
            &mut rng,
        )
        .unwrap();
    let view = Riichi
        .project_view(ProjectViewInput {
            state: ok.state,
            viewer: ViewerContext {
                viewer_id: "p1".into(),
                access: ViewerAccess::Player,
                role_id: None,
                team_id: None,
            },
        })
        .unwrap();
    assert_eq!(view.public_state["mode"], 4);
    assert_eq!(view.public_state["options"]["nine"], false);
}

#[test]
fn structured_win_fields() {
    // 东家立直平和 + 表宝 + 赤五 + 里宝，检验逐条番种与宝牌结构化字段。
    let mut g = new();
    g.dead[4] = 18; // 表宝指示牌 1索 -> 2索为宝牌
    g.dead[5] = 0; // 里宝指示牌 1万 -> 2万为里宝
    let p = &mut g.p[0];
    p.hand = vec![0, 1, 2, 12, 35, 14, 20, 21, 23, 24, 25, 9, 9];
    p.reach = 1;
    p.refresh();
    let (pts, _, win) = g.score(0, 19, false).unwrap();
    assert_eq!(win.points, pts);
    assert_eq!(win.han, 5);
    assert_eq!(win.fu_total, 30);
    assert_eq!(win.level, "满贯");
    assert_eq!(win.dora.regular, 1);
    assert_eq!(win.dora.aka, 1);
    assert_eq!(win.dora.ura, 1);
    let names: Vec<_> = win.yaku.iter().map(|y| (y.name.as_str(), y.han)).collect();
    assert!(names.contains(&("立直", 1)));
    assert!(names.contains(&("平和", 1)));

    // 东场东家持东刻，连风应拆分为场风东与自风东，避免同名重复。
    let mut g2 = new();
    g2.p[0].hand = vec![27, 27, 27, 0, 1, 2, 10, 11, 12, 20, 21, 22, 31];
    g2.p[0].refresh();
    let (_, _, win2) = g2.score(0, 31, false).unwrap();
    let names2: Vec<_> = win2.yaku.iter().map(|y| y.name.as_str()).collect();
    assert!(names2.contains(&"场风东"), "{names2:?}");
    assert!(names2.contains(&"自风东"), "{names2:?}");
}

#[test]
fn schema_1_3_layout_and_presentation() {
    let expected = json!([{
        "component": "layout",
        "root": {
            "kind": "item",
            "height": {"vh": 100},
            "content": {"component": "sandbox_panel"}
        }
    }]);
    for mut g in [new(), sanma()] {
        g.deal(&mut R(88));
        for access in [
            ViewerAccess::Player,
            ViewerAccess::Spectator,
            ViewerAccess::GameMaster,
            ViewerAccess::AuthorizedReplay,
        ] {
            let v = serde_json::from_value::<Game>(json!(g))
                .unwrap()
                .view(ViewerContext {
                    viewer_id: "p1".into(),
                    access,
                    role_id: None,
                    team_id: None,
                });
            assert_eq!(json!(v.ui_directives), expected);
            if access != ViewerAccess::Player {
                assert!(v.private_state.is_null() && v.allowed_actions.is_empty());
            }
        }
        g.finish("终局测试".into(), [0; 4]);
        let over = spectator(&g);
        assert_eq!(json!(over.ui_directives), expected);
    }
    let state = PluginState {
        phase: new().phase(),
        data: json!(new()),
        identities: Default::default(),
    };
    let pres = Riichi
        .project_presentation(ProjectPresentationInput {
            state,
            viewer: ViewerContext {
                viewer_id: "p1".into(),
                access: ViewerAccess::Player,
                role_id: None,
                team_id: None,
            },
            step_events: vec![GameEvent {
                seq: 12,
                event_type: "mahjong".into(),
                actor_id: Some("p1".into()),
                visibility: VisibilityScope::Public,
                payload: json!({
                    "discard": 21,
                    "slot": "river-0-0",
                    "announcement": "立直",
                    "draw_seat": "p2",
                    "flip": true,
                    "settle": false
                }),
                created_at_ms: 0,
            }],
        })
        .unwrap()
        .expect("应生成立直演出");
    assert_eq!(pres.batch_id, "12");
    assert_eq!(pres.cues.len(), 4);
}
#[test]
fn furiten_reason_is_private_and_clears_on_the_correct_draw() {
    let mut g = ready();
    g.turn = 1;
    g.p[1].river.push(18);
    let reason = |game: &Game| serde_json::from_value::<Game>(json!(game)).unwrap().view(ViewerContext {
        access: ViewerAccess::Player, viewer_id: "p2".into(), role_id: None, team_id: None,
    }).private_state["furiten_reason"].clone();
    assert_eq!(reason(&g), "discarded_wait");
    let other = serde_json::from_value::<Game>(json!(g)).unwrap().view(ViewerContext {
        access: ViewerAccess::Player, viewer_id: "p1".into(), role_id: None, team_id: None,
    });
    assert!(other.private_state["furiten_reason"].is_null());
    assert!(!json!(other).to_string().contains("discarded_wait"));
    assert!(!json!(spectator(&g)).to_string().contains("furiten_reason"));
    g.p[1].river.clear();
    g.p[1].furiten = true;
    assert_eq!(reason(&g), "temporary_furiten");
    g.take_draw(33);
    assert!(reason(&g).is_null());
    g.p[1].hand.pop();
    g.p[1].reach = 1;
    g.p[1].furiten = true;
    g.take_draw(33);
    assert_eq!(reason(&g), "riichi_furiten");
}
#[test]
fn sanma_seven_pairs_two_honba_and_carried_stick() {
    let mut g = sanma();
    g.honba = 2;
    g.pot = 1000;
    g.points[2] -= 1000;
    g.p[1].hand = vec![0, 0, 8, 8, 10, 10, 13, 13, 17, 17, 23, 23, 31];
    g.p[1].refresh();
    g.ask(31);
    assert!(g.actions().contains(&Ron));
    g.play(Ron, &mut R(1));
    let w = &g.wins[0];
    assert_eq!((w.han, w.fu_total, w.points), (2, 25, 1600));
    assert_eq!(w.transfers, [-2200, 2200, 0, 0]);
    assert_eq!(w.awarded_pot, 1000);
    assert_eq!(g.points, [32800, 38200, 34000, 0]);
    assert_eq!(g.pot, 0);
}
