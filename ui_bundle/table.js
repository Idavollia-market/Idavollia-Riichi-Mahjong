/** 青林月影。仅消费当前查看者投影，所有动作都取自规则插件的白名单。 */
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
    sound: true,
    pause: true,
    reduced: false,
    speed: 1,
  }
  const labels = {
    sort: '自动理牌',
    win: '预选和牌',
    skip: '预选过牌',
    draw: '预选摸切',
    sound: '牌桌音效',
    pause: '拟真停顿',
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
    hostSpeed = 1,
    winIndex = 0
  let timer,
    alertTimer,
    ordered = [],
    previousRound,
    pendingDraw = null,
    layoutHeightMode = 'auto'
  const reducedMotion = () => opt.reduced || matchMedia('(prefers-reduced-motion: reduce)').matches
  function clearPendingDraw() {
    if (!pendingDraw) return
    clearTimeout(pendingDraw.timer)
    pendingDraw = null
  }
  function pauseDuration() {
    const rate = Math.min(8, Math.max(0.25, opt.speed * hostSpeed))
    // 舍牌落定 250ms 后，常规 200–600ms，约 22% 偶发 800–1500ms 模拟有人犹豫鸣牌。
    const gap = Math.random() < 0.22 ? 800 + Math.random() * 700 : 200 + Math.random() * 400
    return Math.round((250 + gap) / rate)
  }
  function finishPendingDraw(skipMotion = false) {
    if (!pendingDraw) return
    const { drawCue } = pendingDraw
    clearPendingDraw()
    if (!view) return
    render()
    if (!skipMotion && drawCue) Motion.playDraw(opt, hostSpeed)
    auto()
  }
  const post = (data) => parent.postMessage(data, '*')
  const draft = window.connectDraft((state, message) => {
    if (!view || readOnly) return
    const wasWaiting = !!pendingDraw
    if (state.busy || state.action_type) {
      clearTimeout(timer)
      clearPendingDraw()
    }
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
    // 草稿回执可能紧跟在点牌之后。只有提前结束摸牌停顿才需要同步桌心和牌数。
    if (wasWaiting && !pendingDraw) render()
    else refreshSelection()
    toast(message)
  })
  const playable = () => !readOnly && mine && !draft.busy
  const length = () => (pub.mode === 1 ? '一局战' : pub.mode === pub.seats ? '东风战' : '半庄战')
  function pickLayout(width, height) {
    const ratio = width / Math.max(height, 1)
    if (ratio < 0.82) return { mode: 'portrait', dw: 760, dh: 1260 }
    if (ratio < 1.32) return { mode: 'tablet', dw: 1320, dh: 1120 }
    if (height < 460 && width < 1100) return { mode: 'compact', dw: 1680, dh: 1000 }
    return { mode: 'desktop', dw: 1920, dh: 1080 }
  }
  function resize() {
    const width = innerWidth
    const naturalHeight =
      width < 540 ? Math.max(1, Math.round(width * 1.48)) : Math.max(1, Math.round((width * 9) / 16))
    if (layoutHeightMode === 'auto' && width > 0) {
      post({ type: 'resize', height: naturalHeight })
    }
    const height =
      layoutHeightMode === 'allocated'
        ? innerHeight
        : innerHeight > 0
          ? innerHeight
          : naturalHeight
    if (width > 0 && height > 0) {
      const { mode, dw, dh } = pickLayout(width, height)
      document.body.dataset.layout = mode
      stage.dataset.layout = mode
      stage.style.setProperty('--dw', `${dw}px`)
      stage.style.setProperty('--dh', `${dh}px`)
      stage.style.setProperty('--scale', Math.min(width / dw, height / dh))
    }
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
  // Android WebView 重建透视图层时可能短暂露出桌布。分区保留节点，跳过内容相同的写入。
  const markup = new WeakMap()
  function fill(node, html) {
    if (markup.get(node) === html) return
    node.innerHTML = html
    markup.set(node, html)
  }
  function river(node, row, i, d) {
    const rows = Math.ceil(row.river.length / 6)
    // 触屏的正交投影没有远端透视缩小，长牌河要给对家叠放的加杠留出空间。
    const limit = d % 2 ? 388 : d === 2 && matchMedia('(pointer: coarse)').matches ? 196 : 242
    const scale = Math.min(1, limit / (Math.max(rows, 1) * 69))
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
    node.style.setProperty('--fit', scale)
    fill(node, html)
  }
  function counter(row, i, d, active) {
    return `<div class="score s${d} ${active ? 'lit' : ''}"><b class="${row.wind === '东' ? 'east' : ''}">${row.wind}</b><strong>${row.points}</strong>${row.reach ? '<i class="stick"></i>' : ''}</div>`
  }
  function seatTag(node, row, i, active) {
    const nick = esc(view.players[i].display_name)
    node.classList.toggle('active', active)
    fill(node, `<div class="seal">${row.wind}</div><div class="nickname" title="${nick}">${nick}</div>
      <div class="tags">${row.reach ? '<b>立直</b>' : ''}${row.nuki ? `<b>拔北 × ${row.nuki}</b>` : ''}</div>`)
  }
  function discardHint(t) {
    const tip = mine?.after_discard?.[t]
    return tip ? (tip.furiten ? '振听 ' : '听 ') + tip.wait.map(name).join(' ') : ''
  }
  function rack(node, row, i) {
    const self = mine?.seat === i
    const hideDraw = Boolean(pendingDraw && i === pub.turn)
    fill(node, `<div class="concealed"></div>${sets(row, i)}`)
    const hand = node.firstElementChild
    if (self) {
      const visible = hideDraw && mine.draw != null ? ordered.slice(0, -1) : ordered
      fill(hand, visible
        .map((t, j) => {
          const draw = !hideDraw && j === visible.length - 1 && mine.draw != null
          const tip = discardHint(t)
          return tile(
            t,
            draw ? 'drawn' : '',
            `data-hand="${j}"`,
            (draw ? '摸入 · ' : '') + name(t) + (tip ? ' · 打后' + tip : ''),
          )
        })
        .join(''))
    } else if (row.shown) {
      fill(hand, tiles(row.shown))
    } else {
      // 摸打只增减末尾的暗牌。复盘从摊牌退回时先清空所有明牌。
      const count = hideDraw ? Math.max(0, row.count - 1) : row.count
      if (markup.delete(hand)) hand.replaceChildren()
      while (hand.childElementCount > count) hand.lastElementChild.remove()
      if (hand.childElementCount < count) hand.insertAdjacentHTML('beforeend', tile(null).repeat(count - hand.childElementCount))
    }
  }
  function refreshSelection() {
    const hideDraw = pendingDraw && mine?.seat === pub.turn
    table.querySelectorAll('[data-hand]').forEach((btn) => {
      const j = Number(btn.dataset.hand)
      const t = ordered[j]
      const candidate = reach && actions.has('reach_' + t)
      const ok = !hideDraw && (reach ? candidate : discards.has(t))
      btn.classList.toggle('candidate', !hideDraw && candidate)
      btn.classList.toggle('selected', !hideDraw && selected === j)
      btn.classList.toggle('muted', !!(!hideDraw && (reach || discards.size) && !ok))
      if (ok && playable()) btn.removeAttribute('aria-disabled')
      else if (!btn.hasAttribute('aria-disabled')) btn.setAttribute('aria-disabled', 'true')
    })
    operationBar()
  }
  function indicators() {
    return `<div class="indicators">${tiles([...pub.dora, ...Array(5 - pub.dora.length).fill(null)])}</div>
      <div class="sticks"><label title="供托"><i class="stick"></i>× ${pub.sticks}</label><label title="本场"><i class="stick honba"></i>× ${pub.honba}</label></div>`
  }
  const toggle = (k) => `<button data-toggle="${k}" aria-pressed="${opt[k]}">${labels[k]}<i></i></button>`
  function controls() {
    return `<div class="tool-dock" role="toolbar" aria-label="牌桌工具">
      ${!mine ? `<button data-command="rotate">${icon('eye')}<span>观战 · ${pub.players[focus].wind}家</span></button>` : ''}
      <button data-command="rules" title="游戏规则" aria-label="游戏规则" aria-haspopup="dialog">${icon('book')}</button>
      <button data-command="settings" title="牌桌设置" aria-label="牌桌设置">${icon('settings')}</button></div>
      ${mine && !readOnly ? `<aside class="switches" aria-label="牌桌快捷开关">${['sort', 'win', 'skip', 'draw'].map(toggle).join('')}</aside>` : ''}`
  }
  function waitMessage() {
    const waits = mine.wait.map(name).join(' ')
    if (!mine.furiten) return '听牌 ' + waits
    const reason = {
      discarded_wait: pub.players[mine.seat]?.reach ? '舍牌振听，本局仅可自摸' : '舍牌振听，须改变听口',
      temporary_furiten: '同巡振听，下次摸牌解除',
      riichi_furiten: '立直后见逃，本局仅可自摸'
    }
    return (reason[mine.furiten_reason] || '振听，仅可自摸') + ' ' + waits
  }
  function operationBar() {
    const bar = $('#operations')
    if (!bar) return
    let msg = '',
      html = ''
    const possible = [...actions.keys()].filter((k) => k !== 'discard')
    if (pub.result) html = '<button data-command="result">查看结算</button>'
    else if (pendingDraw) {
      if (!readOnly && mine && (mine.wait.length || mine.furiten))
        msg = waitMessage()
    } else if (draft.busy) msg = '行动处理中…'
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
        msg = waitMessage()
      if (view.phase === 'claim' && actions.size) msg = pub.note
      if (selected >= 0) msg = discardHint(ordered[selected])
    }
    if (readOnly && mine) msg = '只读 · 席位复盘'
    bar.classList.toggle('combinations', !!group)
    fill(bar, `<div class="hint">${esc(msg)}</div><div class="buttons">${html}</div>`)
  }
  function rankCards() {
    const ranks = pub.players.map((p, i) => ({ ...p, i })).sort((a, b) => b.points - a.points || a.i - b.i)
    const winners = new Set(pub.wins.map((w) => w.seat))
    return ranks
      .map(
        (p, j) => `<div class="rank ${winners.has(p.i) ? 'winner' : ''}">
        <b>${j + 1}</b>
        <span class="rank-name"><i class="rank-wind">${p.wind}</i>${esc(view.players[p.i].display_name)}</span>
        <strong>${p.points}</strong>
        <em class="${p.delta < 0 ? 'loss' : p.delta > 0 ? 'gain' : ''}">${p.delta > 0 ? '+' : ''}${p.delta}</em>
      </div>`,
      )
      .join('')
  }
  function fuDetailText(fu) {
    const labels = {
      base: '底符',
      menzen_ron: '门清荣和',
      tsumo: '自摸',
      melds: '面子',
      pair: '雀头',
      wait: '听型',
    }
    return Object.entries(labels)
      .filter(([k]) => fu?.[k])
      .map(([k, v]) => `${v} ${fu[k]}`)
      .join(' · ')
  }
  function winEntries(w, row) {
    const list = []
    const pureYakuman = !w.counted_yakuman && Array.isArray(w.yaku) && w.yaku.some((y) => y.yakuman > 0)
    if (Array.isArray(w.yaku) && w.yaku.length) {
      for (const y of w.yaku) {
        const badge =
          y.yakuman >= 2
            ? `<em class="yakuman">${y.yakuman}倍役满</em>`
            : y.yakuman === 1
              ? '<em class="yakuman">役满</em>'
              : `<b>${y.han}</b><span>番</span>`
        list.push({ name: y.name, badge, yakuman: y.yakuman > 0, zero: false })
      }
      if (!pureYakuman && w.dora) {
        if (w.dora.regular > 0) list.push({ name: '宝牌', badge: `<b>${w.dora.regular}</b><span>番</span>` })
        if (w.dora.aka > 0) list.push({ name: '红宝牌', badge: `<b>${w.dora.aka}</b><span>番</span>` })
        if (w.dora.nuki > 0) list.push({ name: '拔北宝牌', badge: `<b>${w.dora.nuki}</b><span>番</span>` })
        if (row.reach > 0)
          list.push({
            name: '里宝牌',
            badge: `<b>${w.dora.ura}</b><span>番</span>`,
            zero: w.dora.ura === 0,
          })
      }
    } else if (w.details) {
      list.push({ name: w.details.split(' · ')[0], badge: w.han ? `<b>${w.han}</b><span>番</span>` : '' })
    }
    return { list, pureYakuman }
  }
  function winBanner() {
    const idx = Math.min(winIndex, pub.wins.length - 1)
    const w = pub.wins[idx]
    const row = pub.players[w.seat]
    const h = (row.shown || []).slice()
    if (w.tsumo) h.pop()
    const compact = h.length + row.sets.reduce((n, m) => n + m.tiles.length, 0) >= 15
    const doraSlots = [...pub.dora, ...Array(Math.max(0, 5 - pub.dora.length)).fill(null)].slice(0, 5)
    const uraOpen = row.reach > 0 ? pub.ura : []
    const uraSlots = [...uraOpen, ...Array(Math.max(0, 5 - uraOpen.length)).fill(null)].slice(0, 5)
    const { list, pureYakuman } = winEntries(w, row)
    const split = Math.ceil(list.length / 2)
    const leftList = list.slice(0, split)
    const rightList = list.slice(split)
    const renderYaku = (items, offset) =>
      items
        .map(
          (item, k) => `<div class="yaku-row ${item.yakuman ? 'is-yakuman' : ''} ${item.zero ? 'is-zero' : ''}" style="--idx:${offset + k}">
            <span class="yaku-name">${esc(item.name)}</span>
            <span class="han-pill">${item.badge}</span>
          </div>`,
        )
        .join('')
    const fuLine = pureYakuman ? '' : fuDetailText(w.fu)
    const totalYakuman = pureYakuman ? w.yaku.reduce((sum, y) => sum + (y.yakuman || 0), 0) : 0
    const sealInner = pureYakuman
      ? `<div class="seal-yakuman">${totalYakuman >= 2 ? `${totalYakuman}倍<br>役满` : '役满'}</div>`
      : `<div class="seal-han"><b>${w.han || ''}</b><span>番</span></div>${w.fu_total ? `<div class="seal-fu">${w.fu_total}符</div>` : ''}`
    let splitText = ''
    if (w.transfers?.[w.seat] > 0) {
      const paid = pub.players.flatMap((p, i) => w.transfers[i] < 0 ? [p.wind + '付' + -w.transfers[i]] : [])
      const pot = w.awarded_pot || 0
      splitText = paid.join(' / ') + (pub.honba ? '（含' + pub.honba + '本场）' : '') +
        (pot ? ' + 供托' + pot : '') + ' · 实收' + (w.transfers[w.seat] + pot)
    } else if (w.tsumo && w.from_non_dealer != null) {
      if (w.from_dealer != null) splitText = `亲 ${w.from_dealer} ／ 闲 ${w.from_non_dealer}`
      else splitText = `${w.from_non_dealer} ALL`
    }
    const tabs =
      pub.wins.length > 1
        ? `<div class="win-tabs" role="tablist">${pub.wins
            .map((item, k) => {
              const p = pub.players[item.seat]
              return `<button role="tab" aria-selected="${k === idx}" data-win="${k}">${k + 1}/${pub.wins.length} ${p.wind}家 · ${esc(view.players[item.seat].display_name)}</button>`
            })
            .join('')}</div>`
        : ''
    const title = view.phase === 'finished' ? '终局和牌结算' : '本局和牌结算'
    const points = w.points || Number((w.details.match(/(\d+)点/) || [])[1] || 0)
    return `<div class="veil win-veil"><section class="win-banner" role="dialog" aria-label="${title}">
      <div class="win-slab" aria-hidden="true">
        <svg class="win-watermark" viewBox="0 0 320 320"><g>
          <circle cx="160" cy="160" r="128"/><circle cx="160" cy="160" r="96"/>
          <path d="M160 32 Q196 104 160 160 Q124 104 160 32 Z"/>
          <path d="M288 160 Q216 196 160 160 Q216 124 288 160 Z"/>
          <path d="M160 288 Q124 216 160 160 Q196 216 160 288 Z"/>
          <path d="M32 160 Q104 124 160 160 Q104 196 32 160 Z"/>
          <path d="M70 70 Q138 102 160 160 Q102 138 70 70 Z"/>
          <path d="M250 70 Q218 138 160 160 Q182 102 250 70 Z"/>
          <path d="M250 250 Q182 218 160 160 Q218 182 250 250 Z"/>
          <path d="M70 250 Q102 182 160 160 Q138 218 70 250 Z"/>
        </g></svg>
      </div>
      <div class="win-inner">
        <header class="win-head">
          <div class="win-who">
            <span class="win-wind">${row.wind}</span>
            <strong class="win-nick">${esc(view.players[w.seat].display_name)}</strong>
            <span class="win-way">${w.tsumo ? '自摸' : '荣和'}</span>
            ${w.pao ? `<span class="win-pao">${esc(w.pao)}</span>` : ''}
            ${view.phase === 'finished' ? '<span class="win-final-tag">终局</span>' : ''}
          </div>
          ${tabs}
          <button class="win-close" aria-label="关闭" data-command="cancel">${icon('close')}</button>
        </header>
        <div class="win-hand-row ${compact ? 'compact' : ''}">
          <div class="won">${tiles(h)}<span class="win-tile-wrap">${tile(w.tile, 'drawn')}<em class="win-stamp">和</em></span>${sets(row, w.seat)}</div>
        </div>
        <div class="win-dora-row">
          <div class="dora-group"><span class="dora-label">宝牌</span><div class="dora-slots">${tiles(doraSlots)}</div></div>
          <div class="dora-group ${row.reach > 0 ? '' : 'is-hidden-ura'}"><span class="dora-label">里宝牌</span><div class="dora-slots">${tiles(uraSlots)}</div></div>
        </div>
        <div class="win-score-grid ${list.length > 8 ? 'dense' : ''}">
          <div class="yaku-col left">${renderYaku(leftList, 0)}</div>
          <div class="win-seal-col">
            <div class="han-seal ${pureYakuman ? 'is-yakuman' : ''}">${sealInner}</div>
            ${fuLine ? `<div class="fu-breakdown">${esc(fuLine)}</div>` : ''}
          </div>
          <div class="yaku-col right">${renderYaku(rightList, leftList.length)}</div>
        </div>
        <div class="win-payout-bar">
          ${w.level ? `<strong class="win-level">${esc(w.level)}</strong>` : ''}
          <div class="win-points-wrap">
            <strong class="win-points">${points}<span>点</span></strong>
            ${splitText ? `<small class="win-split">${esc(splitText)}</small>` : ''}
          </div>
        </div>
        <footer class="win-bottom-bar">
          <div class="win-ranks">${rankCards()}</div>
          ${actions.has('next') ? '<button class="next" data-act="next">下一局</button>' : ''}
        </footer>
      </div>
    </section></div>`
  }
  function resultBody() {
    const summary = `<p>${esc(pub.result.split(' · ').slice(0, -1).join(' · '))}</p>`
    return (
      summary +
      `<div class="bonus">表宝 ${tiles(pub.dora)}${pub.ura.length ? '　里宝 ' + tiles(pub.ura) : ''}</div>` +
      rankCards()
    )
  }
  function rulesBody() {
    const sanma = pub.seats === 3
    const options = Object.entries(rules)
      .filter(([key]) => !sanma || !['winds', 'triple_draw'].includes(key))
      .map(([key, label]) => `<div>${label}<b>${pub.options[key] ? '开' : '关'}</b></div>`)
      .join('')
    return `<h3>${sanma ? '三人' : '四人'}立直麻将 · ${length()}</h3>
      <p>每人起始 ${sanma ? '35000' : '25000'} 点，庄家先打牌。轮到你时摸一张、打一张。牌河中横放的牌表示宣言立直，标「鸣」的牌已被取走。</p>
      <p>${sanma ? '三人场没有二至八万，不能吃牌。北风可拔出作宝牌，补摸一张，不破坏门清。' : '只能吃上家的舍牌，可以碰或杠任意一家的舍牌。荣和优先，其次是碰或杠，最后是吃。'}</p>
      <h3>和牌与立直</h3>
      <p>凑齐四组面子和一对将，或组成七对子、国士无双。和牌至少需要一役。自己摸到和牌张为自摸，和别人的舍牌为荣和。振听时只能自摸。</p>
      <p>门清听牌、余牌至少四张时，可支付 1000 点立直。先点「立直」，再选高亮手牌，并在底部确认。</p>
      <h3>宝牌</h3>
      <p>左上角显示宝牌指示牌。按顺序的下一张是宝牌，数牌九接一，风牌东南西北循环，三元牌白发中循环。${sanma ? '三人场一万与九万互相指示。' : ''}每张宝牌加一番，宝牌本身不算役。立直和牌可翻里宝牌。</p>
      <h3>本房间规则</h3>
      <p>${pub.options.multi_ron ? '允许多人荣和，供托归顺位最近的和牌者。' : '采用头跳，同一张舍牌只结算顺位最近的和牌者。'}</p>
      <div class="options">${options}</div>`
  }
  function showDialog() {
    if (!dialog) {
      overlay.replaceChildren()
      return
    }
    // 同一房间内规则不变，其他玩家出牌时保留阅读位置。
    if (dialog === 'rules' && overlay.querySelector('[data-dialog="rules"]')) return
    const settings = dialog === 'settings',
      result = dialog === 'result'
    if (result && pub.wins.length) {
      overlay.innerHTML = winBanner()
      return
    }
    const title = settings
      ? '牌桌设置'
      : result
        ? view.phase === 'finished'
          ? '最终顺位'
          : '本局结算'
        : '游戏规则'
    const content = settings
      ? `${mine && !readOnly ? `<h3>打牌辅助</h3><div class="options">${['sort', 'win', 'skip', 'draw'].map(toggle).join('')}</div>` : ''}
      <h3>画面与音效</h3>
      <div class="options">${['sound', 'pause', 'reduced'].map(toggle).join('')}</div>
      <button data-command="speed">演出速度 × ${opt.speed}</button>
      <p>单击选牌，点其他牌可改选。右键选择过牌。所有行动（含预选）均在底部浮条确认或取消。关闭理牌时保留新牌的摸入顺序；开启拟真停顿时，无人鸣牌的切换会加入短暂随机缓冲（点击可随时跳过）。</p>`
      : result
        ? resultBody()
        : rulesBody()
    overlay.innerHTML = `<div class="veil"><section class="dialog" data-dialog="${dialog}" role="dialog" aria-label="${title}">
      <header>${title}<button aria-label="关闭" data-command="cancel">${icon('close')}</button></header>
      <div class="scroll">${content}</div>
      ${result && actions.has('next') ? '<button class="next" data-act="next">下一局</button>' : ''}</section></div>`
  }
  function mountTable() {
    const rivers = pub.players.map((_, i) => `<div class="river r${direction(i)}"></div>`)
    const seats = pub.players.map((_, i) => {
      const d = direction(i)
      return `<section class="seat p${d}" data-seat="${i}"></section><div class="rack rack${d}" data-rack="${i}"></div>`
    })
    table.innerHTML = `<div class="plane"><div class="inlay"></div><div id="counter"></div>${rivers.join('')}</div>
      ${seats.join('')}<aside id="dora" aria-label="宝牌与供托"></aside><div id="controls"></div><div id="operations"></div>`
  }
  function render() {
    let scores = ''
    // 鸣牌或荣和尚未确认、或正在等待拟真停顿时，灯仍停在出牌人，确认/摸牌后再切到下家。
    const lampId = pendingDraw
      ? view.players[pendingDraw.discardSeat]?.actor_id
      : view.phase === 'claim'
        ? view.players[pub.turn]?.actor_id
        : view.active_speaker_id
    const remaining = pendingDraw ? pub.remaining + 1 : pub.remaining
    pub.players.forEach((row, i) => {
      const d = direction(i),
        active = view.players[i].actor_id === lampId
      scores += counter(row, i, d, active)
      river($(`.river.r${d}`), row, i, d)
      seatTag($(`.seat.p${d}`), row, i, active)
      rack($(`.rack${d}`), row, i)
    })
    document.body.classList.toggle('still', opt.reduced)
    table.inert = !!dialog
    fill($('#counter'), `${scores}
      <div id="center"><strong>${pub.round_wind} ${pub.hand_no} 局</strong><span>余 <b>${remaining}</b></span></div>`)
    fill($('#dora'), indicators())
    fill($('#controls'), controls())
    refreshSelection()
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
    if (pendingDraw || draft.state.action_type || !playable() || !actions.size || dialog || group || reach || selected >= 0) return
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
    const changedSeat = !view || next.viewer_id !== view.viewer_id || next.room_id !== view.room_id ||
      next.private_state?.seat !== view.private_state?.seat || next.public_state.seats !== pub.seats
    const reset = changedSeat || next.round_num !== previousRound || next.phase_seq !== view.phase_seq + 1
    const prev = Motion.capture()
    Motion.stop()
    clearPendingDraw()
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
    if (changedSeat) mountTable()
    readOnly = data.read_only !== false || !mine
    actions = new Map((readOnly ? [] : view.allowed_actions).map((a) => [a.action_type, a]))
    const choices = actions.get('discard')?.payload_schema?.properties?.tile?.oneOf
    discards = new Set(choices?.map((choice) => choice.const))
    selected = -1
    group = ''
    reach = false
    winIndex = 0
    if (changedSeat || dialog === 'result') dialog = ''
    if (pub.result) dialog = 'result'
    updateOrder(reset)
    const cues = data.presentation?.cues || []
    const moveCue = cues.find((c) => c.kind === 'move' && c.to?.id?.startsWith('river-'))
    const drawCue = cues.find((c) => c.kind === 'draw')
    const shouldPause = Boolean(
      opt.pause && !reducedMotion() && !reset && !pub.result && moveCue && drawCue && !draft.state.action_type,
    )
    if (shouldPause) {
      const discardSeat = Number(moveCue.to.id.split('-')[1])
      pendingDraw = {
        discardSeat,
        drawCue,
        timer: setTimeout(() => finishPendingDraw(false), pauseDuration()),
      }
      render()
      Motion.play({ ...data.presentation, cues: cues.filter((c) => c !== drawCue) }, prev, opt, hostSpeed)
      return
    }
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
    refreshSelection()
    if (reach) submit('reach_' + t)
    else submit('discard', { tile: t })
  }
  stage.addEventListener('pointerdown', () => {
    Motion.stop()
    if (pendingDraw) finishPendingDraw(true)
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
    if (a.win != null) {
      winIndex = Number(a.win)
      showDialog()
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
      if ((a.toggle === 'pause' && !opt.pause) || (a.toggle === 'reduced' && opt.reduced)) finishPendingDraw(true)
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
    if (a.command === 'rotate' && !mine) {
      focus = (focus + 1) % pub.seats
      mountTable()
    }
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
    if (pendingDraw) finishPendingDraw(true)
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
    if (msg.type === 'layout_mode') {
      const nextMode = msg.height === 'allocated' ? 'allocated' : 'auto'
      if (layoutHeightMode !== nextMode) {
        layoutHeightMode = nextMode
        document.documentElement.classList.toggle('allocated', nextMode === 'allocated')
        resize()
      }
      return
    }
    if (msg.type === 'view_sync') sync(msg)
  })
  post({ type: 'ready' })
  resize()
})()
