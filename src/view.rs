//! 规则动作、席位投影与牌桌点选共用同一合法动作集合。
use super::*;
use plugin_sdk::{CueBuilder, PresentationBuilder};
pub(super) fn yaku(k: &str) -> &'static str {
    match k {
        "Riichi" => "立直",
        "Ippatsu" => "一发",
        "MenzenTsumo" => "门前清自摸和",
        "Tanyao" => "断幺九",
        "Pinfu" => "平和",
        "Iipeikou" => "一杯口",
        "RinshanKaihou" => "岭上开花",
        "Chankan" => "抢杠",
        "HaiteiRaoyue" => "海底摸月",
        "HouteiRaoyui" => "河底捞鱼",
        "DoubleRiichi" => "双立直",
        "Toitoi" => "对对和",
        "SanshokuDoujun" => "三色同顺",
        "SanshokuDoukou" => "三色同刻",
        "Ittsu" => "一气通贯",
        "Chiitoitsu" => "七对子",
        "Chanta" => "混全带幺九",
        "SanAnkou" => "三暗刻",
        "SanKantsu" => "三杠子",
        "Honroutou" => "混老头",
        "Shousangen" => "小三元",
        "Honitsu" => "混一色",
        "Junchan" => "纯全带幺九",
        "Ryanpeikou" => "二杯口",
        "Chinitsu" => "清一色",
        "Tenhou" => "天和",
        "Chiihou" => "地和",
        "KokushiMusou" => "国士无双",
        "Suuankou" => "四暗刻",
        "Daisangen" => "大三元",
        "Shousuushii" => "小四喜",
        "Daisuushii" => "大四喜",
        "Tsuuiisou" => "字一色",
        "Chinroutou" => "清老头",
        "Ryuuiisou" => "绿一色",
        "ChuurenPoutou" => "九莲宝灯",
        "SuuKantsu" => "四杠子",
        "Kokushi13Wait" => "国士无双十三面",
        "SuuankouTanki" => "四暗刻单骑",
        "JunseiChuurenPoutou" => "纯正九莲宝灯",
        "Yakuhai(East)" => "役牌东",
        "Yakuhai(South)" => "役牌南",
        "Yakuhai(West)" => "役牌西",
        "Yakuhai(North)" => "役牌北",
        "Yakuhai(White)" => "役牌白",
        "Yakuhai(Green)" => "役牌发",
        "Yakuhai(Red)" => "役牌中",
        _ => "役牌",
    }
}
impl Act {
    fn info(&self) -> (String, String) {
        match self {
            Discard(_) => ("discard".into(), "打牌".into()),
            Reach(t) => (format!("reach_{t}"), format!("立直 · 打{}", name(*t))),
            Tsumo => ("tsumo".into(), "自摸".into()),
            Ron => ("ron".into(), "荣和".into()),
            Pass => ("pass".into(), "过".into()),
            Next => ("next".into(), "下一局".into()),
            Closed(t) => (format!("ankan_{t}"), format!("暗杠 {}", name(*t))),
            Add(t) => (format!("kakan_{t}"), format!("加杠 {}", name(*t))),
            Kita(_) => ("kita".into(), "拔北".into()),
            Nine => ("nine".into(), "九种九牌".into()),
            Call(k, v) => (
                format!(
                    "{}_{}",
                    match k.as_str() {
                        "吃" => "chi",
                        "碰" => "pon",
                        _ => "kan",
                    },
                    v.iter().map(T::to_string).collect::<Vec<_>>().join("_")
                ),
                format!("{k} · {}", names(v)),
            ),
        }
    }
    pub(super) fn action(&self) -> GameAction {
        GameAction {
            action_type: self.info().0,
            payload: if let Discard(t) = self {
                json!({"tile":t})
            } else {
                Value::Null
            },
            client_req_id: None,
            expected_phase_seq: None,
        }
    }
}
fn allowed(acts: &[Act], hints: &BTreeMap<T, WaitHint>) -> Vec<AllowedAction> {
    let mut out = vec![];
    let mut tiles = vec![];
    for a in acts {
        let (action_type, mut label) = a.info();
        if let Reach(t) = a
            && let Some(hint) = hints.get(t)
        {
            label.push_str(&format!(" · {hint}"));
        }
        if let Discard(t) = a {
            tiles.push(json!({"const": t, "title": name(*t)}))
        } else {
            out.push(AllowedAction {
                action_type,
                label,
                payload_schema: json!({"type":"null"}),
            })
        }
    }
    if !tiles.is_empty() {
        out.push(AllowedAction {
            action_type: "discard".into(),
            label: "打牌".into(),
            payload_schema: json!({
                "type": "object", "required": ["tile"], "additionalProperties": false,
                "properties": {"tile": {"title": "舍牌", "type": "integer", "oneOf": tiles}}
            }),
        })
    }
    out
}
impl Game {
    fn decode(v: Value) -> Result<Self, AbiError> {
        serde_json::from_value(v).map_err(|_| AbiError::new("state", "牌局状态无效"))
    }
    pub(super) fn legal(&self, id: &str, action: &GameAction) -> Option<Act> {
        if self.seats[self.actor()].actor_id != id {
            return None;
        }
        self.actions().into_iter().find(|a| {
            let x = a.action();
            x.action_type == action.action_type && x.payload == action.payload
        })
    }
    pub(super) fn summary(&self) -> String {
        format!(
            "{}{}{}局 · {}本场 · 供托{} · 余{}张 · {}",
            if self.n() == 3 { "三人 · " } else { "" },
            WIND[self.round / self.n()],
            self.dealer() + 1,
            self.honba,
            self.pot / 1000,
            self.wall.len(),
            if self.result.is_empty() {
                &self.note
            } else {
                &self.result
            }
        )
    }
    pub(super) fn fallback(&self) -> Act {
        let a = self.actions();
        if let Some(x) = a
            .iter()
            .find(|x| matches!(x, Tsumo | Ron | Next | Reach(_) | Pass))
        {
            return x.clone();
        }
        let p = &self.p[self.turn];
        let c = count(&p.hand);
        a.into_iter()
            .filter(|x| matches!(x, Discard(_)))
            .min_by_key(|x| {
                let Discard(t) = *x else { unreachable!() };
                let n = base(t) as usize;
                let mut v = if t >= 34 { 9 } else { 0 };
                v += if c[n] > 1 { 14 } else { 0 };
                if n < 27 {
                    v += 2;
                    for j in n / 9 * 9..n / 9 * 9 + 9 {
                        if c[j] > 0 {
                            v += match j.abs_diff(n) {
                                1 => 6,
                                2 => 3,
                                _ => 0,
                            }
                        }
                    }
                }
                v
            })
            .unwrap()
    }
    pub(super) fn view(self, viewer: ViewerContext) -> ProjectedView {
        let me = self
            .seats
            .iter()
            .position(|s| s.actor_id == viewer.viewer_id && viewer.access == ViewerAccess::Player);
        let mut hints = BTreeMap::new();
        let acts = if me == Some(self.actor()) {
            self.actions_with_waits(Some(&mut hints))
        } else {
            vec![]
        };
        let ind = self.ind(false);
        let ura = if self.wins.iter().any(|w| self.p[w.seat].reach > 0)
            || self.reveal.is_some_and(|j| self.p[j].reach > 0)
        {
            self.ind(true)
        } else {
            vec![]
        };
        let mut rows = Vec::with_capacity(self.n());
        for i in 0..self.n() {
            let p = &self.p[i];
            let open = self.reveal == Some(i)
                || self.wins.iter().any(|w| w.seat == i)
                || (self.exhaustive_draw && !p.wait.is_empty());
            rows.push(json!({
                "wind":WIND[self.wind(i)], "points":self.points[i], "delta": self.delta[i],
                "river":p.river, "called":p.called, "sets":p.sets, "reach":p.reach,
                "count":p.hand.len(), "nuki":p.nuki, "shown":open.then_some(&p.hand)
            }));
        }
        let private = if let Some(i) = me {
            let p = &self.p[i];
            let draw = if i == self.turn { self.draw } else { None };
            let mut h = p.hand.clone();
            if draw.is_some() {
                h.pop();
            }
            h.sort_by_key(|&x| base(x));
            h.extend(draw);
            let waiting = if h.len() % 3 == 1 || p.reach > 0 {
                p.wait.as_slice()
            } else {
                &[]
            };
            json!({"seat":i,"hand":h,"draw":draw,"wait":waiting,
                    "furiten":p.blocked(),"after_discard":hints})
        } else {
            Value::Null
        };
        let phase = self.phase();
        let allowed_actions = allowed(&acts, &hints);
        ProjectedView {
            public_state: json!({
                "summary":self.summary(), "players":rows, "dora":ind, "ura":ura,
                "offered":self.last, "seats":self.n(), "mode":self.limit, "options":self.options,
                "round_wind":WIND[self.round / self.n()], "hand_no":self.dealer()+1,
                "remaining":self.wall.len(), "honba":self.honba, "sticks":self.pot/1000,
                "turn":self.turn, "note":self.note, "result":self.result, "wins":self.wins
            }),
            private_state: private,
            room_id: self.room,
            viewer_id: viewer.viewer_id,
            phase: phase.name,
            phase_seq: 0,
            round_num: self.serial,
            floor_mode: FloorMode::Sequential,
            active_speaker_id: phase.active_speaker_id,
            players: self.seats,
            allowed_actions,
            ui_directives: vec![layout(
                column([
                    item(StageComponent::SandboxPanel).height(vh(90)),
                    row([
                        item(StageComponent::NamedSandboxPanel {
                            panel_id: "status".into(),
                        })
                        .width(fr(1))
                        .min_width(300),
                        item(StageComponent::NamedSandboxPanel {
                            panel_id: "standings".into(),
                        })
                        .width(fr(1))
                        .min_width(300),
                        item(StageComponent::NamedSandboxPanel {
                            panel_id: "rules".into(),
                        })
                        .width(fr(1))
                        .min_width(300),
                    ])
                    .key("off_table")
                    .gap(GapToken::Md)
                    .collapse(Collapse::Wrap),
                ])
                .gap(GapToken::Md),
            )],
        }
    }
}
impl AtpPlugin for Riichi {
    fn init_game(
        &self,
        input: InitGameInput,
        rng: &mut impl PluginRng,
    ) -> Result<InitGameOutput, AbiError> {
        let mut seats: Vec<_> = input
            .players
            .into_iter()
            .filter(|p| p.player_type != PlayerType::Gm)
            .map(|p| PlayerSeatView {
                actor_id: p.id,
                display_name: p.display_name,
                seat_no: p.seat_no,
            })
            .collect();
        seats.sort_by_key(|p| p.seat_no);
        let n = seats.len();
        if !(3..=4).contains(&n)
            || seats[0].seat_no == 0
            || seats.windows(2).any(|s| s[0].seat_no == s[1].seat_no)
        {
            return Err(AbiError::new("players", "需要三或四个独立席位"));
        }
        let identities = seats
            .iter()
            .map(|s| {
                (
                    s.actor_id.clone(),
                    PlayerIdentity {
                        role_id: None,
                        team_id: None,
                    },
                )
            })
            .collect();
        let start = if n == 3 { 35000 } else { 25000 };
        let mut points = [0; 4];
        points[..n].fill(start);
        let (options, limit) = read_room_config(&input.config, n)?;
        let mut g = Game {
            options,
            room: input.room_id,
            seats,
            points,
            limit,
            ..Default::default()
        };
        g.deal(rng);
        Ok(InitGameOutput {
            state: PluginState {
                phase: g.phase(),
                identities,
                data: json!(g),
            },
            events: vec![],
        })
    }
    fn project_view(&self, input: ProjectViewInput) -> Result<ProjectedView, AbiError> {
        Ok(Game::decode(input.state.data)?.view(input.viewer))
    }
    fn validate_action(&self, x: ValidateActionInput) -> Result<ValidationResult, AbiError> {
        Ok(
            if Game::decode(x.state)?
                .legal(&x.actor_id, &x.action)
                .is_some()
            {
                ValidationResult::Valid
            } else {
                ValidationResult::Invalid {
                    code: "illegal".into(),
                    message: "请按当前席位和牌形选择动作".into(),
                    hint: None,
                }
            },
        )
    }
    fn apply_action(
        &self,
        x: ApplyActionInput,
        rng: &mut impl PluginRng,
    ) -> Result<ApplyActionOutput, AbiError> {
        let mut state = x.state;
        let mut g = Game::decode(state.data)?;
        let a = g
            .legal(&x.actor_id, &x.action)
            .ok_or_else(|| AbiError::new("illegal", "无效操作"))?;
        // 增量只带公开舍牌、公开宣言与摸牌席位，禁止序列化手牌索引或牌山内容。
        let seat = g.actor();
        let river_index = g.p[seat].river.len();
        let discard = match a {
            Discard(t) | Reach(t) => Some(t),
            _ => None,
        };
        let mut announcement = match &a {
            Reach(_) => "立直",
            Call(k, _) => k,
            Closed(_) => "暗杠",
            Add(_) => "加杠",
            Kita(_) => "拔北",
            Next => "开局",
            _ => "",
        }
        .to_owned();
        let old_kan = g.kan;
        let old_wall = g.wall.len();
        let silent = matches!(a, Pass | Ron);
        g.play(a, rng);
        if let Some(w) = g.wins.first() {
            announcement = if w.tsumo { "自摸" } else { "荣和" }.into();
        } else if !g.result.is_empty() {
            announcement = "流局".into();
        }
        let phase = g.phase();
        let reenter_phase = phase.name == state.phase.name;
        state.phase = phase;
        let drew = g.draw.is_some() && g.wall.len() < old_wall && g.result.is_empty();
        let events = if silent && g.result.is_empty() && !drew {
            vec![]
        } else {
            vec![NewEvent {
                event_type: "mahjong".into(),
                actor_id: (!silent).then_some(x.actor_id),
                payload: json!({"summary":g.summary(), "announcement":announcement,
                    "discard":discard, "slot":discard.map(|_|format!("river-{seat}-{river_index}")),
                    "draw_seat":drew.then_some(&g.seats[g.turn].actor_id),
                    "flip":g.kan > old_kan, "settle":!g.result.is_empty()}),
                visibility: VisibilityScope::Public,
            }]
        };
        state.data = json!(g);
        Ok(ApplyActionOutput {
            state,
            events,
            reenter_phase,
        })
    }
    fn project_presentation(
        &self,
        input: ProjectPresentationInput,
    ) -> Result<Option<Presentation>, AbiError> {
        let Some(event) = input.step_events.iter().find(|e| e.event_type == "mahjong") else {
            return Ok(None);
        };
        let data = &event.payload;
        let mut batch = PresentationBuilder::new(event.seq.to_string());
        if let (Some(t), Some(id), Some(actor)) = (
            data["discard"].as_u64(),
            data["slot"].as_str(),
            &event.actor_id,
        ) {
            batch.push(
                CueBuilder::new(MotionKind::Move)
                    .from(BoardAnchor::seat(actor))
                    .to(BoardAnchor::instance(id))
                    .subject(MotionSubject::asset(format!("t{t}"), None))
                    .face(CardFace::Up)
                    .hold_ms(250),
            );
        }
        if let Some(label) = data["announcement"].as_str().filter(|s| !s.is_empty()) {
            let ms = match label {
                "开局" | "自摸" | "荣和" => 1200,
                "立直" => 800,
                _ => 400,
            };
            batch.push(CueBuilder::new(MotionKind::Badge).title(label).hold_ms(ms));
        }
        if data["flip"] == true {
            batch.push(
                CueBuilder::new(MotionKind::Flip)
                    .to(BoardAnchor::zone("dora"))
                    .hold_ms(350),
            );
        }
        if let Some(actor) = data["draw_seat"].as_str() {
            batch.push(
                CueBuilder::new(MotionKind::Draw)
                    .from(BoardAnchor::pile("wall"))
                    .to(BoardAnchor::seat(actor))
                    .subject(MotionSubject::asset("back", None))
                    .face(CardFace::Down)
                    .hold_ms(200),
            );
        }
        if data["settle"] == true {
            batch.push(
                CueBuilder::new(MotionKind::Count)
                    .to(BoardAnchor::custom("points"))
                    .hold_ms(1000),
            );
        }
        Ok(batch.build())
    }
    fn check_victory(&self, x: CheckVictoryInput) -> Result<Option<VictoryResult>, AbiError> {
        let g = Game::decode(x.state)?;
        Ok(g.done.then(|| VictoryResult {
            winning_teams: vec![],
            winner_ids: vec![g.seats[g.leader()].actor_id.clone()],
            reason: "highest_score".into(),
            summary: format!(
                "{} · {} 以 {} 点获胜",
                g.result,
                g.seats[g.leader()].display_name,
                g.points[g.leader()]
            ),
        }))
    }
    fn get_fallback_action(&self, x: FallbackActionInput) -> Result<Option<GameAction>, AbiError> {
        let g = Game::decode(x.state.data)?;
        Ok((!g.done && g.seats[g.actor()].actor_id == x.actor_id).then(|| g.fallback().action()))
    }
}
