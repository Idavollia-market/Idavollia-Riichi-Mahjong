// 青林月影。仅消费当前查看者投影，所有动作都取自规则插件的白名单。
;(() => {
  'use strict'
  const $ = (s) => document.querySelector(s)
  const stage = $('#stage'),
    table = $('#table'),
    overlay = $('#overlay')
  const opt = {
    sort: true,
    win: false,
    skip: false,
    draw: false,
    felt: false,
    sound: true,
    reduced: false,
    speed: 1,
  }
  const labels = {
    sort: '自动理牌',
    win: '预选和牌',
    skip: '预选过牌',
    draw: '预选摸切',
    felt: '绿绒桌布',
    sound: '牌桌音效',
    reduced: '减少动态效果',
  }
  const rules = {
    nine: '九种九牌',
    winds: '四风连打',
    four_kans: '四杠散了',
    all_reach: '全员立直流局',
    nagashi: '流局满贯',
    pao: '包牌支付',
    kokushi_rob: '国士抢暗杠',
    triple_draw: '三家和了流局',
    extend: '延长战',
    bust: '负分结束',
    agari_yame: '终局止和',
  }
  const icons = {
    book: 'M12 6Q7 2 2 5V20Q7 17 12 21Q17 17 22 20V5Q17 2 12 6V21',
    cloth: 'M2 8L12 3L22 8L12 13ZM2 12L12 17L22 12M2 16L12 21L22 16',
    settings:
      'M9 3L10 1H14L15 4L18 5L21 5L23 9L20 11V14L22 17L19 21L16 20L14 21L13 23H10L9 20L6 19L3 20L1 16L4 13V10L2 7L5 4L8 5ZM16 12A4 4 0 1 1 8 12A4 4 0 1 1 16 12',
    eye: 'M1 12Q12 -3 23 12Q12 27 1 12ZM16 12A4 4 0 1 1 8 12A4 4 0 1 1 16 12',
    close: 'M5 5L19 19M19 5L5 19',
  }
  const icon = (k) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${icons[k]}"/></svg>`
  const esc = (s) =>
    String(s).replace(
      /[&<>"']/g,
      (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c],
    )
  const base = (t) => (t >= 34 ? 4 + (t - 34) * 9 : t)
  const name = (t) => {
    if (t == null) return '暗牌'
    const b = base(t)
    return b >= 27
      ? '东南西北白发中'[b - 27]
      : (t >= 34 ? '赤' : '') + ((b % 9) + 1) + '万筒索'[Math.floor(b / 9)]
  }
  const types = {
    tsumo: '自摸',
    ron: '荣和',
    chi: '吃',
    pon: '碰',
    kan: '明杠',
    ankan: '暗杠',
    kakan: '加杠',
    reach: '立直',
    pass: '过',
    kita: '拔北',
    nine: '九种九牌',
    next: '下一局',
  }
  let view,
    pub,
    mine,
    readOnly,
    actions = new Map(),
    discards = new Set(),
    syncKey
  let selected = -1,
    reach = false,
    focus = 0,
    dialog = '',
    group = '',
    hostSpeed = 1
  let timer,
    alertTimer,
    ordered = [],
    previousRound
  const post = (data) => parent.postMessage(data, '*')
  const draft = window.connectDraft((state, message) => {
    if (!view || readOnly) return
    if (state.busy || state.action_type) clearTimeout(timer)
    if (state.action_type === 'discard' && state.payload?.tile != null) {
      if (ordered[selected] !== state.payload.tile) selected = ordered.indexOf(state.payload.tile)
    } else if (!state.action_type) {
      selected = -1
      reach = false
      group = ''
    }
    // 取消立直或宿主解除忙碌时，重新计算每张手牌可否点选。
    if (state.action_type?.startsWith('reach_')) {
      reach = true
      const tile = Number(state.action_type.slice(6))
      if (ordered[selected] !== tile) selected = ordered.indexOf(tile)
    } else if (state.action_type) {
      reach = false
      group = ''
      if (state.action_type !== 'discard') selected = -1
    }
    render()
    toast(message)
  })
  const playable = () => !readOnly && mine && !draft.busy
  const length = () => (pub.mode === 1 ? '一局战' : pub.mode === pub.seats ? '东风战' : '半庄战')
  function resize() {
    const width = innerWidth
    post({ type: 'resize', height: Math.round((width * 9) / 16) })
    stage.style.setProperty('--scale', Math.min(width / 1920, innerHeight / 1080))
    stage.classList.toggle('small', width < 950)
  }
  function toast(text) {
    clearTimeout(alertTimer)
    $('#notice').textContent = text
    if (text) alertTimer = setTimeout(() => ($('#notice').textContent = ''), 3000)
  }
  function tile(t, cls = '', attrs = '', title = name(t)) {
    const back = t == null,
      tag = attrs.includes('data-hand=') ? 'button' : 'span'
    return `<${tag} class="tile ${back ? 'back' : ''} ${cls}" ${attrs} title="${esc(title)}" aria-label="${esc(title)}"
      ${back ? '' : `data-tile="${t}" data-base="${base(t)}"`}><i><img alt="" draggable="false" src="${back ? 'crest.svg' : `tiles/${t}.webp`}"></i></${tag}>`
  }
  const tiles = (list) => list.map((t) => tile(t)).join('')
  function direction(i) {
    const d = (i - focus + pub.seats) % pub.seats
    return d === 2 && pub.seats === 3 ? 3 : d
  }
  function meld(m, seat) {
    const faces = m.tiles.slice()
    if (m.kind === '暗杠') {
      faces.sort((a, b) => b - a)
      return tile(null) + tile(faces[0]) + tile(faces[1]) + tile(null)
    }
    const borrowed = m.taken ?? faces[0]
    const added = m.kind === '加杠' ? faces.pop() : null
    faces.splice(faces.indexOf(borrowed), 1)
    const from = (m.from - seat + pub.seats) % pub.seats
    const side = from === 1 ? faces.length : from === 2 && pub.seats === 4 ? 1 : 0
    const parts = faces.map((t) => tile(t))
    parts.splice(
      side,
      0,
      `<span class="borrowed">${tile(borrowed, 'side')}${added == null ? '' : tile(added, 'side stacked')}</span>`,
    )
    return parts.join('')
  }
  function sets(row, i) {
    return row.sets
      .map((m) => `<div class="meld" title="${m.kind} · ${pub.players[m.from].wind}家">${meld(m, i)}</div>`)
      .join('')
  }
  function river(row, i, d) {
    const rows = Math.ceil(row.river.length / 6)
    // 不折叠长牌河。极端情况下按整行缩放，给自家选牌预留抬起空间。
    const scale = Math.min(1, (d % 2 ? 388 : 242) / (Math.max(rows, 1) * 69))
    let html = ''
    for (let start = 0; start < row.river.length; start += 6) {
      const line = row.river.slice(start, start + 6)
      html +=
        `<div class="line">` +
        line
          .map((t, j) => {
            const k = start + j,
              riichi = k + 1 === row.reach,
              taken = row.called.includes(k + 1)
            const latest = i === pub.turn && pub.offered === t && k === row.river.length - 1 && !taken
            // 右家和对家的牌河从近往远排，让近处的牌挡住后排的侧壁。
            const layer = d === 1 ? 6 - j : d === 2 ? rows - start / 6 : 0
            return tile(
              t,
              [riichi ? 'side reach' : '', taken ? 'called' : '', latest ? 'latest' : ''].join(' '),
              `data-instance-id="river-${i}-${k}" style="z-index:${layer}"`,
              `${row.wind}家 第${k + 1}打 · ${name(t)}${riichi ? ' 立直' : ''}${taken ? ' 已被鸣走' : ''}`,
            )
          })
          .join('') +
        '</div>'
    }
    return `<div class="river r${d}" style="--fit:${scale}">${html}</div>`
  }
  function counter(row, i, d, active) {
    return `<div class="score s${d} ${active ? 'lit' : ''}"><b class="${row.wind === '东' ? 'east' : ''}">${row.wind}</b><strong>${row.points}</strong>${row.reach ? '<i class="stick"></i>' : ''}</div>`
  }
  function seatTag(row, i, d, active) {
    const nick = esc(view.players[i].display_name)
    return `<section class="seat p${d} ${active ? 'active' : ''}" data-seat="${i}">
      <div class="seal">${row.wind}</div><div class="nickname" title="${nick}">${nick}</div>
      <div class="tags">${row.reach ? '<b>立直</b>' : ''}${row.nuki ? `<b>拔北 × ${row.nuki}</b>` : ''}</div></section>`
  }
  function discardHint(t) {
    const tip = mine?.after_discard?.[t]
    return tip ? (tip.furiten ? '振听 ' : '听 ') + tip.wait.map(name).join(' ') : ''
  }
  function rack(row, i, d) {
    const self = mine?.seat === i
    let faces
    if (self) {
      faces = ordered
        .map((t, j) => {
          const draw = j === ordered.length - 1 && mine.draw != null
          const candidate = actions.has('reach_' + t)
          const ok = reach ? candidate : discards.has(t)
          const tip = discardHint(t)
          return tile(
            t,
            [
              draw ? 'drawn' : '',
              reach && candidate ? 'candidate' : '',
              selected === j ? 'selected' : '',
              (reach || discards.size) && !ok ? 'muted' : '',
            ].join(' '),
            `data-hand="${j}" ${ok && playable() ? '' : 'aria-disabled="true"'}`,
            (draw ? '摸入 · ' : '') + name(t) + (tip ? ' · 打后' + tip : ''),
          )
        })
        .join('')
    } else faces = tiles(row.shown || Array(row.count).fill(null))
    return `<div class="rack rack${d}" data-rack="${i}"><div class="concealed">${faces}</div>${sets(row, i)}</div>`
  }
  function indicators() {
    return `<aside id="dora"><div class="indicators">${tiles([...pub.dora, ...Array(5 - pub.dora.length).fill(null)])}</div>
      <div class="sticks"><label title="供托"><i class="stick"></i>× ${pub.sticks}</label><label title="本场"><i class="stick honba"></i>× ${pub.honba}</label></div>
      <div class="mode">${pub.seats === 4 ? '四人' : '三人'} · ${length()}</div></aside>`
  }
  const toggle = (k) => `<button data-toggle="${k}" aria-pressed="${opt[k]}">${labels[k]}<i></i></button>`
  function controls() {
    return `<nav>
      ${!mine ? `<button data-command="rotate">${icon('eye')}观战 · ${pub.players[focus].wind}家</button>` : ''}
      <button data-command="rules" title="房间规则" aria-label="房间规则">${icon('book')}</button>
      <button data-toggle="felt" title="切换桌布" aria-label="切换桌布">${icon('cloth')}</button>
      <button data-command="settings" title="设置" aria-label="设置">${icon('settings')}</button></nav>
      ${mine && !readOnly ? `<aside class="switches">${['sort', 'win', 'skip', 'draw'].map(toggle).join('')}</aside>` : ''}`
  }
  function operationBar() {
    const bar = $('#operations')
    if (!bar) return
    let msg = '',
      html = ''
    const possible = [...actions.keys()].filter((k) => k !== 'discard')
    if (pub.result) html = '<button data-command="result">查看结算</button>'
    else if (draft.busy) msg = '行动处理中…'
    else if (reach) {
      const candidate = actions.get('reach_' + ordered[selected])
      msg = candidate?.label || '立直 · 请选择高亮舍牌'
      html = '<button data-command="cancel">取消立直</button>'
    } else if (group) {
      html =
        possible
          .filter((k) => k.startsWith(group + '_'))
          .map(
            (k) =>
              `<button data-act="${k}" aria-label="${esc(actions.get(k).label)}">${types[group]} ${tiles(k.split('_').slice(1).map(Number))}</button>`,
          )
          .join('') + '<button data-command="cancel">返回</button>'
    } else {
      const groups = [...new Set(possible.map((k) => k.split('_')[0]))]
      for (const g of groups) {
        const items = possible.filter((k) => k.split('_')[0] === g)
        const multi = items.length > 1 || g === 'reach'
        const label = types[g] || actions.get(items[0]).label
        const add = !multi && ['ankan', 'kakan'].includes(g) ? tile(Number(items[0].split('_')[1])) : ''
        html += `<button class="act ${g}" ${multi ? `data-group="${g}"` : `data-act="${items[0]}"`}>${esc(label)}${add}</button>`
      }
      if (!readOnly && mine && (mine.wait.length || mine.furiten))
        msg = (mine.furiten ? '振听' : '听牌') + ' ' + mine.wait.map(name).join(' ')
      if (view.phase === 'claim' && actions.size) msg = pub.note
      if (selected >= 0) msg = discardHint(ordered[selected])
    }
    if (readOnly && mine) msg = '只读 · 席位复盘'
    bar.classList.toggle('combinations', !!group)
    bar.innerHTML = `<div class="hint">${esc(msg)}</div><div class="buttons">${html}</div>`
  }
  function resultBody() {
    const ranks = pub.players.map((p, i) => ({ ...p, i })).sort((a, b) => b.points - a.points || a.i - b.i)
    const summary = pub.wins.length ? '' : `<p>${esc(pub.result.split(' · ').slice(0, -1).join(' · '))}</p>`
    const wins = pub.wins
      .map((w) => {
        const row = pub.players[w.seat],
          h = row.shown.slice()
        if (w.tsumo) h.pop()
        const fu = {
          base: '底符',
          menzen_ron: '门清荣和',
          tsumo: '自摸',
          melds: '面子',
          pair: '雀头',
          wait: '听型',
        }
        const line = Object.entries(fu)
          .filter(([k]) => w.fu[k])
          .map(([k, v]) => v + ' ' + w.fu[k])
          .join('　')
        return `<article><h3>${row.wind}家 · ${w.tsumo ? '自摸' : '荣和'}　<em>${w.level}</em></h3>
        <div class="won">${tiles(h)}${tile(w.tile, 'drawn')}${sets(row, w.seat)}</div>
        <p>${esc(w.details)}</p>${line ? `<small>${line}</small>` : ''}</article>`
      })
      .join('')
    const list = ranks
      .map(
        (
          p,
          j,
        ) => `<div class="rank"><b>${j + 1}</b><span>${p.wind}　${esc(view.players[p.i].display_name)}</span>
      <strong>${p.points}</strong><em class="${p.delta < 0 ? 'loss' : ''}">${p.delta > 0 ? '+' : ''}${p.delta}</em></div>`,
      )
      .join('')
    return (
      summary +
      wins +
      `<div class="bonus">表宝 ${tiles(pub.dora)}${pub.ura.length ? '　里宝 ' + tiles(pub.ura) : ''}</div>` +
      list
    )
  }
  function showDialog() {
    if (!dialog) {
      overlay.replaceChildren()
      return
    }
    const settings = dialog === 'settings',
      result = dialog === 'result'
    const title = settings
      ? '牌桌设置'
      : result
        ? view.phase === 'finished'
          ? '最终顺位'
          : '本局结算'
        : '房间规则'
    const content = settings
      ? `<div class="options">${['sound', 'felt', 'reduced'].map(toggle).join('')}</div>
      <button data-command="speed">演出速度 × ${opt.speed}</button>
      <p>单击选牌，点其他牌可改选。右键选择过牌。所有行动（含预选）均在底部浮条确认或取消。关闭理牌时保留新牌的摸入顺序。</p>`
      : result
        ? resultBody()
        : `<h3>${length()}　${pub.options.multi_ron ? '多人荣和' : '头跳'}</h3>
        <div class="options">${Object.keys(rules)
          .map((k) => `<div>${rules[k]}<b>${pub.options[k] ? '开' : '关'}</b></div>`)
          .join('')}</div>
        <p>${pub.seats === 3 ? '三人不吃，无二至八万，北可拔出。' : ''}和牌须有役。门清听牌可立直。横牌为立直宣言，标「鸣」的是被取走的舍牌。供托归最近和牌者。</p>`
    overlay.innerHTML = `<div class="veil"><section class="dialog" role="dialog" aria-label="${title}">
      <header>${title}<button aria-label="关闭" data-command="cancel">${icon('close')}</button></header>
      <div class="scroll">${content}</div>
      ${result && actions.has('next') ? '<button class="next" data-act="next">下一局</button>' : ''}</section></div>`
  }
  function render() {
    let grid = '',
      scores = '',
      players = ''
    pub.players.forEach((row, i) => {
      const d = direction(i),
        active = view.players[i].actor_id === view.active_speaker_id
      scores += counter(row, i, d, active)
      grid += river(row, i, d)
      players += seatTag(row, i, d, active) + rack(row, i, d)
    })
    document.body.classList.toggle('felt', opt.felt)
    document.body.classList.toggle('still', opt.reduced)
    table.inert = !!dialog
    table.innerHTML = `<div class="plane"><div class="inlay"></div><div id="counter">${scores}
      <div id="center"><strong>${pub.round_wind} ${pub.hand_no} 局</strong><span>余 <b>${pub.remaining}</b></span></div>
      </div>${grid}</div>${players}${indicators()}${controls()}<div id="operations"></div>`
    operationBar()
    showDialog()
  }
  // 保留同局手牌相对次序，仅使用授权手牌做多重集对齐。切换席位或跳转时重建。
  function updateOrder(reset) {
    const list = mine?.hand.slice() || []
    if (!mine || opt.sort || reset) {
      ordered = list
      return
    }
    if (mine.draw != null) list.pop()
    ordered = ordered.filter((t) => {
      const i = list.indexOf(t)
      if (i < 0) return false
      list.splice(i, 1)
      return true
    })
    ordered.push(...list)
    if (mine.draw != null) ordered.push(mine.draw)
  }
  function submit(type, payload = null) {
    if (!playable() || !actions.has(type) || !Number.isSafeInteger(view.phase_seq)) return
    if (type === 'discard' && !discards.has(payload?.tile)) return
    clearTimeout(timer)
    Motion.stop()
    draft.update(type, payload)
  }
  function auto() {
    clearTimeout(timer)
    if (draft.state.action_type || !playable() || !actions.size || dialog || group || reach || selected >= 0) return
    const win = actions.has('tsumo') ? 'tsumo' : actions.has('ron') ? 'ron' : null
    if (win && !opt.win) return
    const type =
      win ||
      (opt.skip && actions.has('pass')
        ? 'pass'
        : opt.draw && mine.draw != null && discards.has(mine.draw)
          ? 'discard'
          : null)
    if (type) timer = setTimeout(() => submit(type, type === 'discard' ? { tile: mine.draw } : null), 440)
  }
  function sync(data) {
    const next = data.view
    if (!next?.public_state?.players || !Array.isArray(next.allowed_actions)) return
    const key = JSON.stringify([
      next.room_id,
      next.viewer_id,
      next.phase_seq,
      next.phase,
      next.round_num,
      next.active_speaker_id,
      data.read_only,
      next.public_state,
      next.private_state,
      next.allowed_actions,
    ])
    hostSpeed = data.speed || 1
    if (key === syncKey) {
      if (!data.presentation) {
        Motion.stop()
        Motion.reset()
      }
      return
    }
    const changedSeat = !view || next.viewer_id !== view.viewer_id || next.room_id !== view.room_id
    const reset = changedSeat || next.round_num !== previousRound || next.phase_seq !== view.phase_seq + 1
    const prev = Motion.capture()
    Motion.stop()
    clearTimeout(timer)
    toast('')
    if (changedSeat) {
      focus = 0
      Object.assign(opt, { win: false, skip: false, draw: false })
    }
    syncKey = key
    view = next
    previousRound = view.round_num
    pub = view.public_state
    mine = Array.isArray(view.private_state?.hand) ? view.private_state : null
    focus = mine?.seat ?? focus % pub.seats
    readOnly = data.read_only !== false || !mine
    actions = new Map((readOnly ? [] : view.allowed_actions).map((a) => [a.action_type, a]))
    const choices = actions.get('discard')?.payload_schema?.properties?.tile?.oneOf
    discards = new Set(choices?.map((choice) => choice.const))
    selected = -1
    group = ''
    reach = false
    if (changedSeat || dialog === 'result') dialog = ''
    if (pub.result) dialog = 'result'
    updateOrder(reset)
    render()
    if (data.presentation) Motion.play(data.presentation, prev, opt, hostSpeed)
    else Motion.reset()
    auto()
  }
  function cancel() {
    if (dialog) dialog = ''
    else if (!draft.busy) {
      draft.cancel()
      group = ''
      reach = false
      selected = -1
    }
    render()
    auto()
  }
  function pick(btn) {
    const j = Number(btn.dataset.hand),
      t = ordered[j]
    if (!playable() || btn.getAttribute('aria-disabled') === 'true') return
    selected = j
    table.querySelectorAll('[data-hand]').forEach((b) => b.classList.toggle('selected', b === btn))
    operationBar()
    if (reach) submit('reach_' + t)
    else submit('discard', { tile: t })
  }
  stage.addEventListener('pointerdown', () => {
    Motion.stop()
    if (opt.sound) Motion.unlock()
  })
  stage.addEventListener('click', (e) => {
    const btn = e.target.closest('button')
    if (!btn || !view) return
    const a = btn.dataset
    if (a.hand != null) {
      pick(btn)
      return
    }
    if (a.act) {
      submit(a.act)
      return
    }
    if (a.toggle) {
      opt[a.toggle] = !opt[a.toggle]
      if (a.toggle === 'sort') {
        const chosen = ordered[selected]
        updateOrder(false)
        if (ordered[selected] !== chosen) selected = ordered.indexOf(chosen)
      }
      if (a.toggle === 'sound' && opt.sound) Motion.unlock()
    }
    if (a.group === 'reach') {
      reach = true
      selected = -1
      group = ''
    } else if (a.group) group = a.group
    if (a.command === 'cancel') {
      cancel()
      return
    }
    if (['rules', 'settings', 'result'].includes(a.command)) dialog = a.command
    if (a.command === 'rotate' && !mine) focus = (focus + 1) % pub.seats
    if (a.command === 'speed') opt.speed = opt.speed === 1 ? 1.5 : opt.speed === 1.5 ? 2 : 1
    render()
    auto()
  })
  stage.addEventListener('contextmenu', (e) => {
    e.preventDefault()
    if (dialog || reach) {
      cancel()
      return
    }
    submit('pass')
  })
  document.addEventListener('keydown', (e) => {
    Motion.stop()
    if (view && e.key === 'Escape') cancel()
  })
  table.addEventListener('pointerover', (e) => {
    const t = e.target.closest('[data-base]')
    if (t) table.querySelectorAll(`[data-base="${t.dataset.base}"]`).forEach((x) => x.classList.add('match'))
  })
  table.addEventListener('pointerout', () =>
    table.querySelectorAll('.match').forEach((x) => x.classList.remove('match')),
  )
  window.addEventListener('resize', resize)
  window.addEventListener('message', (e) => {
    if (e.source !== parent || !e.data) return
    const msg = e.data
    if (msg.type === 'view_sync') sync(msg)
  })
  post({ type: 'ready' })
  resize()
})()
