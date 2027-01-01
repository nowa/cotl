// The page. It decides nothing about the game: what a card would do, what it did and whether a
// level is solved all come from the rules, which run the cotl file of the card.
{
  const $ = (s) => document.querySelector(s), $$ = (s) => [...document.querySelectorAll(s)];
  const calm = matchMedia('(prefers-reduced-motion:reduce)');
  const wait = (ms) => new Promise((done) => setTimeout(done, calm.matches ? 0 : ms));
  const shapes = ['round', 'square', 'arch', 'leaf'];

  /* What is kept between visits. */
  const key = 'open-hand-1';
  const my = {
    lang: navigator.language.startsWith('zh') ? 'zh' : 'en',
    loud: true,
    at: 0,
    solved: {},
    saves: {},
    texts: {},
  };
  try {
    Object.assign(my, JSON.parse(localStorage.getItem(key)));
  } catch {}
  const keep = () => {
    if (show) return;
    my.saves[my.at] = S.save;
    my.texts[my.at] = Object.fromEntries(S.cards.filter((c) => c.changed).map((c) => [c.name, c.text]));
    try {
      localStorage.setItem(key, JSON.stringify(my));
    } catch {}
  };
  let W = WORDS[my.lang];

  let ask, levels, files; // the rules, and the levels and cards as they were written
  let S; // the game as the rules tell it
  let V; // the heights that are in sight: those of S, but not while a card plays
  let held = null; // the place in the hand of the card that is held
  let aim = null, lock = null; // the stack whose preview is shown, and the one that was picked by a tap or key
  let busy = false, up = 0; // a card plays; the place of a card that is not done
  let note = '', again_ = false, show = false, drafts = {};
  let seen = {}; // the previews of this state

  const names = (i) => W.stacks[i];
  const title = (card) => W.cards[card][0];
  const cardOf = (name) => S.cards.find((c) => c.name === name);
  const trial = () => S.cards.some((c) => c.changed);
  const left = () => V.reduce((a, b) => a + b, 0);
  const used = () => S.moves.filter((m) => m.card).length;
  const can = (i) => S.waiting ? S.waiting.of.includes(i) : V[i] > 0;
  const fits = (k) => cardOf(S.hand[k]).cost <= S.force;
  const rest = () => {
    held = aim = lock = null;
  };
  function now(state) {
    S = state;
    V = [...S.stacks];
    seen = {};
  }
  const ways = () =>
    S.waiting
      ? seen['?'] ??= ask({ do: 'choices' }).ways
      : seen[S.hand[held]] ??= ask({ do: 'preview', card: S.hand[held] }).ways;

  /* ---- What a card would do, in words: always from a run of it on this table. ---- */
  const upTo = (events, kind) => {
    const n = events.findIndex((e) => e.kind === kind);
    return n < 0 ? events : events.slice(0, n);
  };
  const past = (events, kind) => events.slice(events.findIndex((e) => e.kind === kind) + 1);
  const plain = (text) => text.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt()};`);
  const reason = (why, all) => all.find(([like]) => like.test(why))?.[1] ?? plain(why);

  function phrases(events, end, it) {
    const all = [];
    for (const e of events) {
      const last = all.at(-1);
      if (last?.kind === e.kind && last.at === e.at && e.blocks) last.n += e.blocks;
      else all.push({ ...e, n: e.blocks });
    }
    const text = all.map((e) => {
      const at = e.at === it ? '' : names(e.at);
      return e.kind === 'knocked'
        ? W.knocked(at, e.n)
        : e.kind === 'added'
        ? W.added(at, e.n)
        : e.kind === 'refunded'
        ? W.refunded(e.back)
        : e.kind === 'drew'
        ? W.drew(title(e.card))
        : e.kind === 'pile_empty'
        ? W.empty
        : e.kind === 'rolled'
        ? W.rolled(e.number)
        : null;
    }).filter(Boolean);
    if (end?.kind === 'failed') text.push(it === null ? W.stops : reason(end.why, W.why));
    return text;
  }
  const slip = (text, kind = '') => `<li class="${kind}">${text}</li>`;

  /* The slips for one stack, and how high the stacks would be. */
  function preview(i) {
    const of = ways().filter((w) => (S.waiting ? w.answers[0] : w.on) === i), one = of[0];
    if (!one) return { slips: '', next: V };
    if (one.end.kind === 'past_limit' && of.length === 1) {
      return { slips: slip(W.past) + slip(reason(one.end.why, W.past_why), 'ask'), next: V };
    }
    const mine = S.waiting ? past(one.events, 'picked') : one.events,
      sure = upTo(mine, 'asked'),
      asks = sure.length < mine.length;
    const next = [...V];
    for (const e of sure) if (e.height != null) next[e.at] = e.height;
    let told = phrases(sure, asks ? null : one.end).map((t) => slip(t));
    if (asks && S.waiting) told.push(slip(W.asks, 'ask'));
    else if (asks) {
      const answers = [...new Set(of.map((w) => w.answers[0]))].map((a) => {
        const w = of.find((w) => w.answers[0] === a),
          then = past(w.events, 'picked'),
          more = upTo(then, 'asked').length < then.length;
        const text = w.end.kind === 'past_limit' ? [W.past] : phrases(upTo(then, 'asked'), more ? null : w.end, a);
        return [a, [...text, ...more ? [W.asks] : []].join(W.join) || W.fine];
      });
      const some = answers.filter(([a]) => a != null), none = answers.find(([a]) => a == null);
      if (new Set(some.map(([, t]) => t)).size === 1) told.push(slip(W.ask(some[0][1]), 'ask'));
      else told.push(...some.map(([a, t]) => slip(W.pick(names(a), t), 'ask')));
      if (none) told.push(slip(W.none(none[1]), 'ask'));
    }
    return { slips: told.join('') || slip(W.nothing), next };
  }
  const without = () => {
    const w = ways().find((w) => w.answers[0] === null);
    return w ? phrases(upTo(past(w.events, 'picked'), 'asked')).join(W.join) : '';
  };

  /* ---- Drawing ---- */
  const put = (el, text) => {
    if (el.dataset.t !== text) {
      el.innerHTML = text;
      el.dataset.t = text;
    }
  };
  const press = (what, words, more = '', off = false) =>
    `<button class="press ${more}" data-do="${what}" ${off ? 'disabled' : ''}>${words}</button>`;
  const line = (text) => `<p>${text}</p>`;

  function say() {
    if (busy) return;
    let text, l = '', r = '';
    const see = press('see', W.back, 'quiet'), slips = () => `<ul>${preview(aim).slips}</ul>`;
    const then = (words, hint) =>
      drag
        ? `<span>${aim != null ? W.drop : ''}</span>`
        : quick || lock != null
        ? press('play', words, '', lock == null)
        : `<span>${hint}</span>`;
    if (show) {
      text = line(W.showing);
      r = press('mine', W.mine);
    } else if (S.won && trial()) {
      text = line(W.tried(my.solved[my.at]));
      l = see;
      r = press('again', W.tryAgain);
    } else if (S.won) {
      const last = Object.keys(my.solved).length === levels.length;
      text = line(last ? W.lastWon : W.won(used(), my.at));
      l = press('share', W.share, 'quiet');
      r = last || my.at + 1 === levels.length ? press('all', W.all) : press('next', W.next);
    } else if (S.waiting) {
      text = aim != null ? slips() : line((again_ ? W.again_from : '') + W.midway(title(S.waiting.card)));
      l = press('skip', W.skip(without()), 'quiet');
      r = then(W.thisOne, W.clickPick);
    } else if (held != null) {
      const card = cardOf(S.hand[held]);
      text = aim != null ? slips() : line(W.held(card.changed ? W.changed : W.cards[card.name][1]));
      l = see;
      r = then(W.play, W.click);
    } else if (!S.hand.some((_, k) => fits(k))) {
      text = line((note ? `${note}<br>` : '') + W.stuck(!S.hand.length, left()));
      l = see;
      r = press('undo', W.undoOne);
    } else {text = line(
        note || (S.done ? W.choose : my.at ? W.goal(V.length) + (my.lang === 'zh' ? '。' : '.') : W.first),
      );}
    put($('#say'), text);
    put($('#acts'), l || r ? (l || '<span></span>') + (r || '<span></span>') : '');
  }

  const shift = [0, 3, -2, 2, -3, 1, -1, 3, 0, -2, 2, -1];
  const block = (k, more = '') => `<i class="${k % 2 ? '' : 'alt'} ${more}" style="--dx:${shift[k % 12]}px"></i>`;

  /* One button for each stack, and below it the label with its number. */
  function table() {
    const n = V.length;
    if ($$('.stack').length === n) return;
    $$('.stack').forEach((el) => el.remove());
    $('#stage').insertAdjacentHTML(
      'beforeend',
      V.map((_, i) =>
        `<button class="stack ${shapes[i]} ${
          i < n / 2 ? 'left' : ''
        }"><span class="face"><i></i><i></i><b></b></span><span class="blocks"></span></button>`
      ).join(''),
    );
    $('#tags').innerHTML = V.map(() => '<span><b></b></span>').join('');
    for (const el of [$('#stage'), $('#tags')]) {
      el.style.setProperty('--n', n);
      el.classList.toggle('many', n > 2);
    }
    $$('.stack').forEach((el, i) => {
      el.addEventListener('pointerenter', (e) => {
        if (e.pointerType === 'mouse' && !drag) look(i);
      });
      el.addEventListener('pointerleave', (e) => {
        if (e.pointerType === 'mouse' && !drag) look(null);
      });
      el.addEventListener('focus', () => {
        if (el.matches(':focus-visible')) look(i, true);
      });
      /* The mouse has shown the preview already, so its click plays. A finger picks first. */
      el.addEventListener('click', (e) => {
        if (held != null || S.waiting) (e.detail && !quick || lock === i) ? play(i) : look(i, true);
      });
    });
  }
  const tag = (i, n = V[i]) => {
    $$('#tags b')[i].innerHTML = n !== V[i] ? `<i>${V[i]} →</i><em>${n}</em>` : V[i];
  };
  function stacks() {
    table();
    const on = aim != null && (held != null || S.waiting) && !busy, next = on ? preview(aim).next : V;
    $('#stage').style.setProperty('--m', Math.max(8, ...V, ...next));
    $$('.stack').forEach((el, i) => {
      const h = V[i], n = next[i];
      el.querySelector('.blocks').innerHTML = '<i class="come"></i>'.repeat(Math.max(0, n - h)) +
        Array.from({ length: h }, (_, k) => block(h - k, h - k <= h - n ? 'go' : '')).join('');
      tag(i, n);
      el.classList.toggle('aim', on && aim === i);
      el.classList.toggle('empty', h === 0);
      el.disabled = show || !can(i);
      el.setAttribute('aria-label', `${names(i)}, ${W.height(h)}${n !== h ? W.becomes(n) : ''}`);
    });
  }

  /* The cards in the hand. One that is not done yet stands in its old place. */
  const inHand = () =>
    S.won && !show
      ? levels[my.at].hand
      : S.waiting || busy && open
      ? S.hand.toSpliced(up, 0, S.waiting?.card ?? open)
      : S.hand;
  let open = null;
  function hand(list = inHand()) {
    const was = {},
      places = () => {
        const n = {};
        return $$('.card').map((el) => [el, `${el.dataset.card}${n[el.dataset.card] = (n[el.dataset.card] ?? 0) + 1}`]);
      };
    for (const [el, name] of places()) was[name] = el.getBoundingClientRect().left;
    $('#hand').style.setProperty('--c', Math.max(3, list.length));
    $('#hand').innerHTML = list.map((name, k) => {
      const c = cardOf(name), lean = (k - (list.length - 1) / 2) * 2.4;
      const text = c.changed ? plain(c.uses.join('\n')) : W.cards[name][1];
      return `<div class="card ${
        c.changed ? 'new' : ''
      }" data-card="${name}" data-k="${k}" style="--lean:${lean}deg" role="button" tabindex="0" aria-label="${
        title(name)
      }, ${W.costs(c.cost)}. ${text}"><span class="cost">${
        '<i></i>'.repeat(c.cost)
      }</span><span class="pic"><svg viewBox="0 0 120 100" aria-hidden="true">${PICTURES[name]}</svg></span><strong>${
        title(name)
      }</strong><span class="t">${text.replace(/(\d) /g, '$1\u00a0')}</span><button class="fold" aria-label="${
        W.turn(title(name))
      }" title="${W.turn(title(name))}"></button></div>`;
    }).join('');
    for (const [el, name] of places()) {
      const d = (was[name] ?? el.getBoundingClientRect().left) - el.getBoundingClientRect().left;
      if (Math.abs(d) > 2) {
        move(el, [{ translate: `${d}px 0` }, { translate: '0 0' }], {
          duration: 260,
          easing: 'cubic-bezier(.3,1.3,.5,1)',
        });
      }
    }
  }
  function force(n = S.force) {
    const most = Math.max(levels[my.at].force, n);
    $('#force').innerHTML = `<span>${
      Array.from({ length: most }, (_, k) => `<i class="${k < n ? 'on' : ''}"></i>`).join('')
    }</span>${W.force(n)}`;
  }
  function draw(whole = true) {
    if (whole) {
      hand();
      force();
      put($('#pile'), S.pile.length ? `<i></i>${W.next_card(title(S.pile[0]))}` : '');
      const done = my.solved[my.at] && !trial();
      $('#name').textContent = W.name;
      $('#level').innerHTML = `<b>${my.at + 1}</b>${trial() ? W.trying : W.levels[my.at]}${
        done ? ` · ${W.solved}` : ''
      }`;
      $('#level').className = done ? 'won' : '';
      $('#undo').disabled = $('#again').disabled = show || !S.moves.length;
      keep();
      lift();
    }
    stacks();
    say();
  }

  /* ---- Small sounds made here, of wood. ---- */
  let ac;
  function hear(f, len = .09, type = 'sine', vol = .16, at = 0) {
    if (!my.loud || !navigator.userActivation?.hasBeenActive) return;
    try {
      ac ??= new AudioContext();
      const t = ac.currentTime + at, o = ac.createOscillator(), g = ac.createGain();
      o.type = type;
      o.frequency.setValueAtTime(f * 1.5, t);
      o.frequency.exponentialRampToValueAtTime(f, t + .03);
      g.gain.setValueAtTime(vol, t);
      g.gain.exponentialRampToValueAtTime(.001, t + len);
      o.connect(g).connect(ac.destination);
      o.start(t);
      o.stop(t + len);
    } catch {}
  }

  /* ---- What a card did, in motion ---- */
  /* A page that is not in sight draws no frames, so nothing waits for its picture alone. */
  const move = (el, frames, o) =>
    calm.matches ? Promise.resolve() : Promise.race([
      el.animate(frames, { fill: 'none', ...o }).finished.catch(() => {}),
      wait((o.duration + (o.delay ?? 0)) * (o.iterations ?? 1) + 120),
    ]);
  async function knock(i, n) {
    const el = $$('.stack')[i], blocks = el.querySelector('.blocks'), side = i < V.length / 2 ? -1 : 1;
    for (let k = Math.min(n, V[i]); k > 0; k--) {
      const low = blocks.lastElementChild,
        high = low.offsetHeight,
        r = low.getBoundingClientRect(),
        fly = low.cloneNode();
      Object.assign(fly.style, {
        left: r.left + 'px',
        top: r.top + 'px',
        width: r.width + 'px',
        height: high + 'px',
        zIndex: 9,
        borderRadius: '5px',
        translate: 'none',
        border: 0,
        background: 'var(--rose)',
      });
      $('#air').append(fly);
      low.remove();
      V[i]--;
      tag(i);
      hear(150 + 22 * (V[i] % 6), .11, 'triangle', .22);
      move(fly, [{ transform: 'none', opacity: 1 }, {
        transform: `translate(${side * (150 + 40 * Math.random())}px,-${30 + 40 * Math.random()}px) rotate(${
          side * 100
        }deg)`,
        opacity: 1,
        offset: .45,
        easing: 'ease-in',
      }, { transform: `translate(${side * 290}px,240px) rotate(${side * 300}deg)`, opacity: 0 }], {
        duration: 640,
        easing: 'ease-out',
      }).then(() => fly.remove());
      for (const x of [el.querySelector('.face'), ...blocks.children]) {
        move(x, [
          { transform: `translateY(-${high}px)` },
          { transform: 'translateY(0)', offset: .55, easing: 'ease-out' },
          { transform: 'translateY(-3px)', offset: .78 },
          { transform: 'none' },
        ], { duration: 210, easing: 'cubic-bezier(.5,0,1,.6)' });
      }
      await wait(n > 6 ? 70 : 115);
    }
    if (V[i] === 0 && n) {
      el.classList.add('empty');
      hear(520, .25, 'sine', .14);
      await move(el.querySelector('.face'), [{ transform: 'none' }, {
        transform: 'translateY(-26px) rotate(-8deg)',
        offset: .4,
      }, { transform: 'none' }], { duration: 380, easing: 'ease-out' });
    }
  }
  async function add(i, n, duration = 210) {
    const el = $$('.stack')[i], blocks = el.querySelector('.blocks');
    for (let k = 0; k < n; k++) {
      V[i]++;
      el.classList.remove('empty');
      $('#stage').style.setProperty('--m', Math.max(8, ...V));
      blocks.insertAdjacentHTML('afterbegin', block(V[i]));
      tag(i);
      hear(330, .12, 'sine', .14);
      await move(blocks.firstElementChild, [{ transform: 'scale(.3,0)', transformOrigin: '50% 100%' }, {
        transform: 'scale(1.06,1.1)',
        transformOrigin: '50% 100%',
      }, { transform: 'none' }], { duration });
    }
  }
  async function happen(events, cards) {
    for (const e of events) {
      if (e.kind === 'played') {
        force(e.force);
        continue;
      }
      if (e.kind === 'asked' || e.kind === 'picked') continue;
      if (e.kind === 'knocked') await knock(e.at, e.blocks);
      if (e.kind === 'added') await add(e.at, e.blocks);
      if (e.kind === 'refunded') {
        force(e.force);
        hear(440, .14);
        hear(660, .18, 'sine', .14, .08);
      }
      if (e.kind === 'rolled') {
        put($('#say'), `<ul>${slip(W.rolled(e.number))}</ul>`);
        for (let k = 0; k < 5; k++) hear(700 + 90 * (k % 2), .03, 'square', .03, k * .06);
        await wait(520);
      }
      if (e.kind === 'drew') {
        cards.push(e.card);
        hand(cards);
        lift();
        hear(480, .07, 'sine', .1);
        await move($$('.card').at(-1), [{ transform: 'translate(-40vw,40%) rotate(-20deg)', opacity: 0 }, {
          transform: 'none',
          opacity: 1,
        }], { duration: 320, easing: 'cubic-bezier(.2,1.1,.4,1)' });
      }
      await wait(90);
    }
  }

  async function play(i) {
    if (busy || i != null && !can(i) || !S.waiting && (held == null || !fits(held))) return;
    const was = S, name = was.waiting?.card ?? was.hand[held];
    const step = ask(was.waiting ? { do: 'choose', stack: i } : { do: 'play', card: name, on: i });
    if (step.wrong) {
      rest();
      note = plain(step.wrong);
      draw();
      return;
    }
    if (!was.waiting) up = held;
    const cards = was.waiting ? [...was.hand] : was.hand.toSpliced(held, 1), asks = step.end.kind === 'waits';
    rest();
    note = '';
    again_ = false;
    busy = true;
    S = step;
    seen = {};
    open = asks ? name : null;
    put($('#say'), '');
    put($('#acts'), '');
    hand(asks ? undefined : cards);
    lift();
    stacks();
    await happen(step.events, cards);
    if (step.end.kind === 'past_limit') {
      /* The rules have taken the whole card back, and the page shows it. */
      hear(160, .3, 'sawtooth', .06);
      note = W.past + (my.lang === 'zh' ? '。' : '.');
      await wait(350);
      await Promise.all(S.stacks.map(async (h, j) => {
        if (h > V[j]) await add(j, h - V[j], 60);
      }));
    }
    if (step.end.kind === 'failed') note = reason(step.end.why, W.why) + (my.lang === 'zh' ? '。' : '.');
    busy = false;
    open = null;
    V = [...S.stacks];
    if (S.won && !show) {
      if (!trial()) my.solved[my.at] = Math.min(used(), my.solved[my.at] ?? 99);
      win();
    }
    tell(
      `${title(name)}: ${V.map((h, j) => W.leaves(names(j), h)).join(', ')}. ${
        S.waiting ? W.midway(title(name)) : S.won ? W.solved : note
      }`,
    );
    draw();
    if (S.won && !show) {
      $$('.card').forEach((c) =>
        move(c, [{ transform: 'translateY(130%)' }, { transform: 'translateY(-5%)', offset: .7 }, {
          transform: 'none',
        }], { duration: 460, easing: 'ease-out' })
      );
    }
  }
  function win() {
    [392, 523, 659, 784].forEach((f, n) => hear(f, .34, 'triangle', .13, n * .1));
    $$('.face').forEach((f, n) =>
      move(f, [{ transform: 'none' }, { transform: 'translateY(-44px) rotate(10deg)', offset: .45 }, {
        transform: 'none',
      }], { duration: 520, delay: n * 120, iterations: 2, easing: 'ease-out' })
    );
  }
  const tell = (text) => {
    $('#tell').textContent = text.replace(/<[^>]*>/g, ' ');
  };

  /* ---- A level ---- */
  function start(at, fresh = true, texts = my.texts[at] ?? {}) {
    my.at = at;
    note = '';
    rest();
    drafts = {};
    up = 0;
    const level = levels[at],
      of = { do: 'open', level, cards: Object.fromEntries([...level.hand, ...level.pile].map((c) => [c, files[c]])) };
    let state = ask({ ...of, texts, ...fresh ? {} : { save: my.saves[at] } });
    if (state.wrong) state = ask(of);
    now(state);
    if (S.taken_back) note = W.taken_back(title(S.taken_back));
    again_ = !!S.waiting;
    draw();
  }
  const again = () => {
    if (busy || show) return;
    hear(300, .1);
    start(my.at);
  };
  /* A change of a card is a move for the rules. Here it stays, and what was played before it goes. */
  function undo() {
    if (busy || show || !S.moves.length) return;
    const texts = S.cards.map((c) => [c.name, c.text]), many = S.moves.length;
    let state;
    do state = ask({ do: 'undo' }); while (!state.wrong && state.moves.length === many);
    for (const [card, text] of texts) {
      if (state.cards.find((c) => c.name === card).text !== text) state = ask({ do: 'change', card, text });
    }
    rest();
    note = '';
    again_ = false;
    hear(240, .08);
    now(state);
    draw();
  }

  /* A link holds the moves of a solution: `#5/halve0/chain0n/hammer1`. */
  const link = () =>
    `${location.href.split('#')[0]}#${my.at + 1}${
      S.moves.map((m) => m.card ? `/${m.card}${m.on}` : m.stack ?? 'n').join('')
    }`;
  async function replay(hash) {
    const [at, ...moves] = hash.slice(1).split('/'), ok = moves.every((m) => /^[a-z]+\d[n\d]*$/.test(m));
    if (!levels[at - 1] || !moves.length || !ok) return false;
    show = true;
    start(at - 1, true, {});
    for (const m of moves) {
      const [, card, on, answers] = m.match(/^([a-z]+)(\d)(.*)$/), k = S.hand.indexOf(card);
      if (k < 0 || !fits(k)) break;
      await wait(700);
      if (!show) return true;
      held = k;
      lift();
      aim = +on;
      stacks();
      put($('#say'), `<ul>${preview(aim).slips}</ul>`);
      await wait(1500);
      if (!show) return true;
      await play(+on);
      for (const a of answers) {
        if (!S.waiting) break;
        await wait(500);
        if (!show) return true;
        if (a !== 'n') {
          aim = +a;
          stacks();
          put($('#say'), `<ul>${preview(aim).slips}</ul>`);
        }
        await wait(1100);
        if (!show) return true;
        await play(a === 'n' ? null : +a);
      }
    }
    if (S.won) win();
    return true;
  }
  async function mine() {
    while (busy) await wait(50);
    show = false;
    history.replaceState(null, '', location.pathname + location.search);
    start(my.at, false);
  }

  /* ---- A held card follows the pointer on a spring, and leans as it is moved. ---- */
  let drag = null, quick = matchMedia('(hover:none)').matches;
  function lift() {
    const at = S.waiting || open ? up : held;
    $$('.card').forEach((c, k) => {
      const high = k === at && !(S.won && !show);
      c.classList.toggle('up', high);
      if (!drag || drag.el !== c) c.style.transform = high ? 'translateY(calc(-1*var(--up))) scale(1.05)' : '';
      c.style.transition = drag?.el === c ? 'none' : 'transform .32s cubic-bezier(.25,1.5,.45,1)';
    });
  }
  function take(k) {
    if (busy || show || S.waiting || S.won || !S.hand[k]) return;
    rest();
    note = '';
    again_ = false;
    if (!fits(k)) {
      const c = cardOf(S.hand[k]);
      note = `${title(c.name)}: ${W.costs(c.cost)}`;
      lift();
      draw(false);
      return;
    }
    held = k;
    hear(420, .05, 'sine', .08);
    lift();
    draw(false);
  }
  function look(i, pick) {
    if (busy || show || held == null && !S.waiting) return;
    if (i != null && !can(i)) i = null;
    const was = lock;
    if (pick) lock = i;
    i ??= lock;
    if (i !== aim || lock !== was) {
      if (i != null && i !== aim) hear(560, .04, 'sine', .05);
      aim = i;
      draw(false);
    }
  }
  function under(x, y) {
    let best = null, near = Infinity;
    $$('.stack').forEach((s, i) => {
      const r = s.getBoundingClientRect(), d = Math.abs(x - r.left - r.width / 2);
      if (d < near && d < r.width / 2 + 40 && y > r.top - 30 && y < r.bottom + 34) {
        best = i;
        near = d;
      }
    });
    return best;
  }
  function spring() {
    if (!drag) return;
    const d = drag;
    d.vx = (d.vx + (d.tx - d.x) * .2) * .68;
    d.vy = (d.vy + (d.ty - d.y) * .2) * .68;
    d.x += d.vx;
    d.y += d.vy;
    d.el.style.transform = `translate(${d.x}px,${d.y}px) rotate(${Math.max(-16, Math.min(16, d.vx * .7))}deg) scale(${
      aim != null ? .72 : 1.04
    })`;
    requestAnimationFrame(spring);
  }
  addEventListener('pointerdown', (e) => {
    quick = e.pointerType !== 'mouse';
    const c = e.target.closest('.card');
    if (!c || e.target.closest('.fold') || busy || show || S.waiting || S.won || e.button) return;
    const k = +c.dataset.k, was = held === k;
    c.setPointerCapture(e.pointerId);
    const go = (m) => {
      const x = m.clientX - e.clientX, y = m.clientY - e.clientY, higher = quick ? 46 : 0;
      if (!drag) {
        if (Math.hypot(x, y) < 7) return;
        take(k);
        if (held !== k) return;
        drag = { el: c, x: 0, y: 0, vx: 0, vy: 0, tx: 0, ty: 0 };
        lift();
        spring();
      }
      drag.tx = x;
      drag.ty = y - higher;
      look(under(m.clientX, m.clientY - higher));
      eyes(m);
    };
    const end = (m) => {
      for (const kind of ['pointermove', 'pointerup', 'pointercancel']) {
        c.removeEventListener(kind, kind === 'pointermove' ? go : end);
      }
      if (!drag) {
        if (m.type === 'pointerup') {
          if (was) {
            rest();
            lift();
            draw(false);
          } else take(k);
        }
        return;
      }
      drag = null;
      const i = aim;
      if (m.type === 'pointerup' && i != null) play(i);
      else {
        rest();
        hear(200, .06);
        lift();
        draw(false);
      }
    };
    c.addEventListener('pointermove', go);
    c.addEventListener('pointerup', end);
    c.addEventListener('pointercancel', end);
  });
  function eyes(e) {
    $$('.face').forEach((f) => {
      const r = f.getBoundingClientRect(),
        x = e.clientX - r.left - r.width / 2,
        y = e.clientY - r.top - r.height / 2,
        d = Math.hypot(x, y) || 1,
        m = Math.min(1, d / 160) * r.width * .085;
      f.style.setProperty('--ex', x / d * m + 'px');
      f.style.setProperty('--ey', y / d * m + 'px');
    });
  }
  addEventListener('pointermove', (e) => {
    if (!drag) eyes(e);
  }, { passive: true });

  /* ---- What is pressed ---- */
  const does = {
    again,
    undo,
    mine,
    play: () => play(aim),
    skip: () => play(null),
    all: () => all(),
    next: () => start(my.at + 1, false),
    see: () => flip(held != null ? S.hand[held] : levels[my.at].hand[0]),
    async share() {
      try {
        await navigator.clipboard.writeText(link());
      } catch {
        prompt(W.share, link());
      }
      put($('#say'), line(W.copied));
      tell(W.copied);
    },
  };
  document.addEventListener('click', (e) => {
    const what = e.target.closest('[data-do]')?.dataset.do;
    if (what) return does[what]();
    const c = (e.target.closest('.fold') || S?.won && !show) && e.target.closest('.card');
    if (c) flip(c.dataset.card);
  });
  $('#undo').onclick = undo;
  $('#again').onclick = again;
  $('#all').onclick = () => all();
  addEventListener('keydown', (e) => {
    if (!S || $('#back').open || $('#levels').open || e.metaKey || e.ctrlKey || e.altKey) return;
    const k = e.key.toLowerCase(),
      at = document.activeElement,
      card = at.classList?.contains('card') ? +at.dataset.k : null;
    if (/^[1-9]$/.test(k)) take(k - 1);
    else if (k === 'z' || k === 'backspace') undo();
    else if (k === 'r') again();
    else if (k === 'l') all();
    else if (k === 'f' && (held != null || card != null)) flip(card != null ? at.dataset.card : S.hand[held]);
    else if (k === 'escape') {
      if (S.waiting && !show) play(null);
      else {
        rest();
        lift();
        draw(false);
      }
    } else if (k === 'arrowleft' || k === 'arrowright') {
      const n = V.length, d = k === 'arrowleft' ? n - 1 : 1;
      let to = aim ?? (d === 1 ? n - 1 : 0);
      for (let q = 0; q < n; q++) {
        to = (to + d) % n;
        if (can(to)) break;
      }
      look(to, true);
    } else if ((k === 'enter' || k === ' ') && card != null) {
      if (S.won) flip(at.dataset.card);
      else if (held === card && aim != null) play(aim);
      else take(card);
    } else if (k === 'enter' && at === document.body && aim != null) play(aim);
    else return;
    e.preventDefault();
  });

  /* ---- The back of a card is its file ---- */
  const reads = new Set(['stacks', 'height', 'force', 'played', 'pick', 'roll']),
    writes = new Set(['knock', 'add', 'draw', 'refund']);
  const ink = (text) =>
    text.replace(
      /#.*|"(?:\\.|[^"\\])*"?|'[^']*'?|[A-Za-z_]\w*|[^]/g,
      (t) =>
        t[0] === '#'
          ? `<span class="no">${plain(t)}</span>`
          : reads.has(t)
          ? `<span class="rd">${t}</span>`
          : writes.has(t)
          ? `<span class="wr">${t}</span>`
          : plain(t),
    );
  let from = null, turned = false;

  function flip(name) {
    if (busy || show) return;
    page(name);
    hear(360, .07);
    hear(480, .07, 'sine', .1, .07);
    $('#back').showModal();
    $('#front').focus({ preventScroll: true });
    turn(true);
  }
  function page(name) {
    const c = cardOf(name), sheet = $('#back .sheet');
    from = name;
    sheet.innerHTML = `<header><h2 id="backname">${title(name)}</h2><div class="tabs" role="group">${
      S.cards.length > 1
        ? S.cards.map((o) => `<button data-tab="${o.name}" aria-pressed="${o.name === name}">${title(o.name)}</button>`)
          .join('')
        : ''
    }</div></header>
    <div class="file"><pre aria-hidden="true"></pre><textarea spellcheck="false" autocapitalize="off" autocomplete="off" autocorrect="off" aria-label="${W.code}"></textarea></div><p></p>
    <div class="row"><button class="quiet" id="asis">${W.asis}</button><button id="front"></button></div>`;
    const text = $('.file textarea'), below = $('.file pre'), told = $('#back p');
    text.value = (drafts[name] ?? c.text).trimEnd();
    const mark = () => {
      const now = text.value.trimEnd() + '\n',
        { mistakes } = ask({ do: 'read', card: name, text: now }),
        bad = mistakes.filter((m) => m.error);
      if (now === c.text) delete drafts[name];
      else drafts[name] = now;
      below.innerHTML =
        text.value.split('\n').map((l, n) => bad.some((m) => m.line === n + 1) ? `<mark>${ink(l)}</mark>` : ink(l))
          .join('\n') + '\n';
      told.className = bad.length ? 'bad' : '';
      told.innerHTML = bad.length
        ? plain(W.mistake(bad[0].line, bad[0].message))
        : W.legend((t) => `<span class="rd">${t}</span>`, (t) => `<span class="wr">${t}</span>`);
      $('#asis').disabled = now === files[name];
      turned = !bad.length && now !== c.text;
      $('#front').textContent = turned || S.won && trial() ? W.tryIt : W.front;
    };
    text.oninput = mark;
    text.onkeydown = (e) => {
      if (e.key === 'Tab' && !e.shiftKey && text.selectionStart !== text.value.length) {
        e.preventDefault();
        document.execCommand('insertText', false, '  ');
      }
    };
    $('#asis').onclick = () => {
      text.value = files[name].trimEnd();
      mark();
    };
    $('#front').onclick = async () => {
      const go = $('#front').textContent === W.tryIt;
      await unflip();
      if (go) again();
    };
    sheet.querySelectorAll('[data-tab]').forEach((b) =>
      b.onclick = () => {
        if (b.dataset.tab === name) return;
        settle();
        hear(480, .06, 'sine', .1);
        page(b.dataset.tab);
        $(`[data-tab=${b.dataset.tab}]`).focus({ preventScroll: true });
      }
    );
    mark();
  }
  /* A text without an error takes effect. One with an error stays on the back, and the card is as it was. */
  function settle() {
    const text = drafts[from], c = cardOf(from);
    if (!turned || !text || text === c.text) return;
    const state = ask({ do: 'change', card: from, text });
    if (!state.wrong) {
      delete drafts[from];
      turned = false;
      rest();
      now(state);
      draw();
    }
  }
  function turn(opens) {
    const el = $(`.card[data-card=${from}]`) ?? $('#hand'),
      a = el.getBoundingClientRect(),
      s = $('#back .sheet'),
      b = s.getBoundingClientRect();
    const small = `translate(${a.left + a.width / 2 - b.left - b.width / 2}px,${
      a.top + a.height / 2 - b.top - b.height / 2
    }px) scale(${Math.min(1, a.width / b.width)}) rotateY(${opens ? -180 : 180}deg)`;
    return move(
      s,
      opens
        ? [{ transform: small, opacity: 0 }, { opacity: 1, offset: .5 }, { transform: 'none', opacity: 1 }]
        : [{ transform: 'none', opacity: 1 }, { opacity: 1, offset: .5 }, { transform: small, opacity: 0 }],
      { duration: opens ? 460 : 300, easing: opens ? 'cubic-bezier(.2,1.1,.4,1)' : 'ease-in' },
    );
  }
  async function unflip() {
    settle();
    await turn(false);
    $('#back').close();
    $(`.card[data-card=${from}]`)?.focus({ preventScroll: true });
  }
  $('#back').addEventListener('cancel', (e) => {
    e.preventDefault();
    unflip();
  });
  $('#back').addEventListener('click', (e) => {
    if (e.target.matches('.turn,dialog')) unflip();
  });

  /* ---- All levels ---- */
  function all() {
    if (busy) return;
    const sheet = $('#levels .sheet');
    sheet.innerHTML =
      `<header><h2 id="levelsname">${W.levelsOf}</h2><button id="close" aria-label="${W.close}" title="${W.close}"><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6 6 18"/></svg></button></header>
    <ol>${
        levels.map((level, n) =>
          `<li class="${my.solved[n] ? 'done' : ''}"><button data-level="${n}" ${
            n === my.at ? 'aria-current="true"' : ''
          } aria-label="${n + 1} ${W.levels[n]}${my.solved[n] ? `, ${W.solved}` : ''}"><span class="mini">${
            level.stacks.map((h) => `<i style="--h:${h / 14}"></i>`).join('')
          }</span><span class="n"><b>${n + 1}</b>${W.levels[n]}</span></button></li>`
        ).join('')
      }</ol>
    <div class="foot"><button id="sound" aria-pressed="${my.loud}">${W.sound}: ${
        my.loud ? W.on : W.off
      }</button><button id="lang">${W.other}</button><a href="https://cotl.dev" target="_blank" rel="noopener">cotl.dev</a></div>`;
    sheet.onclick = async (e) => {
      const b = e.target.closest('button');
      if (!b) return;
      if (b.dataset.level) {
        $('#levels').close();
        if (show) await mine();
        start(+b.dataset.level, false);
      }
      if (b.id === 'close') $('#levels').close();
      if (b.id === 'sound') {
        my.loud = !my.loud;
        hear(523, .12);
        keep();
        all();
        $('#sound').focus();
      }
      if (b.id === 'lang') {
        speak(my.lang === 'zh' ? 'en' : 'zh');
        draw();
        all();
        $('#lang').focus();
      }
    };
    if (!$('#levels').open) {
      $('#levels').showModal();
      hear(360, .07);
      $('#levels [aria-current]').focus({ preventScroll: true });
    }
  }
  $('#levels').addEventListener('click', (e) => {
    if (e.target.matches('.turn,dialog')) $('#levels').close();
  });

  function speak(lang) {
    my.lang = lang;
    W = WORDS[lang];
    note = '';
    document.documentElement.lang = W.lang;
    document.title = W.name;
    for (const [id, words, letter] of [['undo', W.undo, 'Z'], ['again', W.again, 'R'], ['all', W.levelsOf, 'L']]) {
      $('#' + id).ariaLabel = words;
      $('#' + id).title = `${words} (${letter})`;
    }
  }

  (async () => {
    speak(WORDS[my.lang] ? my.lang : 'en');
    put($('#say'), line(W.wait));
    try {
      ({ levels, cards: files } = JSON.parse($('#data').textContent));
      ask = await rules($('#rules').textContent);
    } catch {
      put($('#say'), line(W.broken));
      return;
    }
    if (!levels[my.at]) my.at = 0;
    if (!await replay(location.hash)) start(my.at, false);
    addEventListener('hashchange', async () => {
      while (busy) await wait(50);
      if (location.hash) replay(location.hash);
    });
  })();
}
