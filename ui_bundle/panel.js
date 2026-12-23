// 立直麻将 · 独立沙盒面板渲染脚本（按 data-panel 分别渲染 status / standings / rules）。
// 仅只读消费当前视角投影，不持有宿主动作草稿。
;(() => {
  'use strict'
  const panelKind = document.documentElement.dataset.panel || 'status'
  const root = document.getElementById('panel-root')
  const post = (data) => parent.postMessage(data, '*')
  const esc = (s) =>
    String(s).replace(
      /[&<>"']/g,
      (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c],
    )
  const base = (t) => (t >= 34 ? 4 + (t - 34) * 9 : t)
  const tileName = (t) => {
    if (t == null) return '暗牌'
    const b = base(t)
    return b >= 27
      ? '东南西北白发中'[b - 27]
      : (t >= 34 ? '赤' : '') + ((b % 9) + 1) + '万筒索'[Math.floor(b / 9)]
  }
  const ruleNames = [
    ['multi_ron', '多人荣和'],
    ['nine', '九种九牌'],
    ['winds', '四风连打'],
    ['four_kans', '四杠散了'],
    ['all_reach', '全员立直流局'],
    ['nagashi', '流局满贯'],
    ['pao', '包牌支付'],
    ['kokushi_rob', '国士抢暗杠'],
    ['triple_draw', '三家和了流局'],
    ['extend', '延长战'],
    ['bust', '负分结束'],
    ['agari_yame', '终局止和'],
  ]
  let view = null
  let layoutMode = 'auto'
  let lastReportedHeight = 0

  function reportHeight(force = false) {
    if (layoutMode !== 'auto') return
    const h = Math.ceil(Math.max(root.getBoundingClientRect().height, root.scrollHeight)) + 6
    if (h > 0 && (force || Math.abs(h - lastReportedHeight) >= 2)) {
      lastReportedHeight = h
      post({ type: 'resize', height: h })
    }
  }

  function tileHtml(t) {
    const back = t == null
    const label = tileName(t)
    return `<span class="tile ${back ? 'back' : ''}" title="${esc(label)}" aria-label="${esc(label)}"><i><img alt="" draggable="false" src="${back ? 'crest.svg' : `tiles/${t}.webp`}"></i></span>`
  }

  function lengthText(pub) {
    return pub.mode === 1 ? '一局战' : pub.mode === pub.seats ? '东风战' : '半庄战'
  }

  function renderStatus(pub, mine) {
    const doraSlots = [...pub.dora, ...Array(Math.max(0, 5 - pub.dora.length)).fill(null)].slice(0, 5)
    const uraSlots = [...(pub.ura || []), ...Array(Math.max(0, 5 - (pub.ura || []).length)).fill(null)].slice(0, 5)
    const waitHtml =
      mine && (mine.wait?.length || mine.furiten)
        ? `<div class="wait-bar ${mine.furiten ? 'furiten' : ''}">
            <strong>${mine.furiten ? '振听' : '听牌'}</strong>
            <div class="wait-tiles">${(mine.wait || []).map(tileHtml).join('')}</div>
          </div>`
        : ''
    const noteText = pub.result || pub.note
    return `<section class="card" aria-label="宝牌与局况">
      <div class="card-head">
        <h2>宝牌与局况</h2>
        <span>${pub.seats === 4 ? '四人' : '三人'} · ${lengthText(pub)}</span>
      </div>
      <div class="meta-row">
        <span class="round-badge">${pub.round_wind} ${pub.hand_no} 局</span>
        <span class="pill">余 <strong>${pub.remaining}</strong> 张</span>
        <span class="pill">本场 <strong>${pub.honba}</strong></span>
        <span class="pill">供托 <strong>${pub.sticks}</strong></span>
      </div>
      ${noteText ? `<div class="note">${esc(noteText)}</div>` : ''}
      <div class="dora-block">
        <div class="dora-line">
          <span class="dora-tag">表宝指示</span>
          <div class="dora-slots">${doraSlots.map(tileHtml).join('')}</div>
        </div>
        <div class="dora-line">
          <span class="dora-tag">里宝指示</span>
          <div class="dora-slots">${uraSlots.map(tileHtml).join('')}</div>
        </div>
      </div>
      <div class="sticks-row">
        <div class="stick-box">
          <span class="stick-label"><i class="stick"></i>供托</span>
          <strong>× ${pub.sticks}</strong>
        </div>
        <div class="stick-box">
          <span class="stick-label"><i class="stick honba"></i>本场</span>
          <strong>× ${pub.honba}</strong>
        </div>
      </div>
      ${waitHtml}
    </section>`
  }

  function renderStandings(pub, mine) {
    const ranks = pub.players
      .map((p, i) => ({ ...p, i }))
      .sort((a, b) => b.points - a.points || a.i - b.i)
    const lampId = view.phase === 'claim' ? view.players[pub.turn]?.actor_id : view.active_speaker_id
    return `<section class="card" aria-label="实时顺位">
      <div class="card-head">
        <h2>实时顺位</h2>
        <span>余牌 ${pub.remaining} 张</span>
      </div>
      <div class="ranks">
        ${ranks
          .map((p, idx) => {
            const seat = view.players[p.i]
            const isActive = seat?.actor_id === lampId
            const isMe = mine?.seat === p.i
            const deltaCls = p.delta > 0 ? 'gain' : p.delta < 0 ? 'loss' : ''
            const deltaText = p.delta > 0 ? `+${p.delta}` : p.delta < 0 ? `${p.delta}` : '±0'
            return `<div class="rank-item ${isActive ? 'active' : ''} ${isMe ? 'me' : ''}">
              <span class="rank-no">${idx + 1}</span>
              <span class="wind-chip ${p.wind === '东' ? 'east' : ''}">${p.wind}</span>
              <div class="player-meta">
                <div class="player-name">${esc(seat?.display_name || '')}</div>
                <div class="mini-tags">
                  ${isMe ? '<span class="mini-tag sub">本席</span>' : ''}
                  ${p.reach ? '<span class="mini-tag">立直</span>' : ''}
                  ${p.nuki ? `<span class="mini-tag">拔北×${p.nuki}</span>` : ''}
                  <span class="mini-tag sub">手牌 ${p.count}</span>
                </div>
              </div>
              <div class="score-col">
                <strong>${p.points}</strong>
                <em class="${deltaCls}">${deltaText}</em>
              </div>
            </div>`
          })
          .join('')}
      </div>
    </section>`
  }

  function renderRules(pub) {
    return `<section class="card" aria-label="房间规则">
      <div class="card-head">
        <h2>房间规则</h2>
        <span>${pub.options.multi_ron ? '多人荣和' : '头跳'} · 起始 ${pub.seats === 3 ? 35000 : 25000}</span>
      </div>
      <div class="rule-grid">
        ${ruleNames
          .map(([k, label]) => {
            const on = Boolean(pub.options?.[k])
            return `<div class="rule-chip ${on ? 'on' : ''}"><span>${label}</span><b>${on ? '开' : '关'}</b></div>`
          })
          .join('')}
      </div>
      <p class="tips">${pub.seats === 3 ? '三人不吃，无二至八万，北可拔出。' : ''}单击手牌预选，右键快速过牌，立直先点「立直」再选高亮牌，所有行动均在底部浮条确认。</p>
    </section>`
  }

  function render() {
    if (!view?.public_state?.players) return
    const pub = view.public_state
    const mine = Array.isArray(view.private_state?.hand) ? view.private_state : null
    if (panelKind === 'standings') root.innerHTML = renderStandings(pub, mine)
    else if (panelKind === 'rules') root.innerHTML = renderRules(pub)
    else root.innerHTML = renderStatus(pub, mine)
    requestAnimationFrame(() => reportHeight(false))
  }

  if (typeof ResizeObserver !== 'undefined') {
    new ResizeObserver(() => reportHeight(false)).observe(root)
  }
  window.addEventListener('resize', () => requestAnimationFrame(() => reportHeight(true)))

  window.addEventListener('message', (e) => {
    if (e.source !== parent || !e.data) return
    const msg = e.data
    if (msg.type === 'layout_mode') {
      layoutMode = msg.height === 'allocated' ? 'allocated' : 'auto'
      if (layoutMode === 'auto') reportHeight(true)
      return
    }
    if (msg.type === 'view_sync' && msg.view) {
      view = msg.view
      render()
    }
  })

  post({ type: 'ready' })
})()
