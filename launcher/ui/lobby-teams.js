// The online lobby's team balance (launcher, U1, 2026-12-11): pure functions, no page. The host's launcher (app.js
// balanceTeams) hands them the armies and sends the answer as one change of the server's host op "arrange": a list of
// [start, from, team]: each `start` gets the army that was in start `from`, on `team` (the `from`s are the `start`s in
// another order; the same start twice, or a start that isn't an army's, is refused by the server).
//   an army: { spot, team, mu, sigma }   spot: the start's number (1 up); team: 0 free for all, 1 to 4; mu, sigma: its
//                                        skill's mean and uncertainty (a player's from their rating, an AI's set by the page)
// window.LobbyTeams:
//   teamsOf(armies, teamOf)  the armies kept where they are, each on teamOf(army): [[spot, spot, team]...]
//   oddEven(armies)          odd starts against even ones (team 1 against team 2)
//   byRating(armies)         { arrange, gap, moves }: two equal halves by the skill's mean and uncertainty (every split is
//       tried); the starts' own teams are kept when they already are two equal halves (as the map's halves or the host's
//       painting made them), else the odd starts against the even ones; the armies move between starts as little as the
//       best split allows. null when there are fewer than two armies. `gap` is the two halves' difference in total mean.
//   changes(armies, arrange) how many armies the arrangement moves or puts on another team
// (U3, 2026-12-11) and for the spawn values drawn at launch and the game quality (below):
//   quality(A, B), gameQuality(armies), drawn(mode), revealed(mode), drawStarts(mode, starts, armies[, rnd]),
//   asArrange(placed), mirrorPairs(P, Q), DRAWN
(() => {
  const spotsOf = (xs) => xs.map((a) => a.spot);
  const teamsOf = (armies, teamOf) => armies.map((a) => [a.spot, a.spot, teamOf(a)]);
  const oddEven = (armies) => teamsOf(armies, (a) => (a.spot % 2 ? 1 : 2));

  // The teams the starts have: two equal halves of them are kept, else odd against even (and, when all the starts are of
  // one parity, the first half of them against the second)
  function startTeams(armies) {
    const have = [...new Set(armies.map((a) => a.team))];
    const count = (t) => armies.filter((a) => a.team === t).length;
    if (have.length === 2 && !have.includes(0) && count(have[0]) === count(have[1])) return Object.fromEntries(armies.map((a) => [a.spot, a.team]));
    const odd = armies.filter((a) => a.spot % 2).length;
    if (odd > 0 && odd < armies.length) return Object.fromEntries(armies.map((a) => [a.spot, a.spot % 2 ? 1 : 2]));
    const sorted = armies.slice().sort((a, b) => a.spot - b.spot);
    return Object.fromEntries(sorted.map((a, k) => [a.spot, k < Math.ceil(sorted.length / 2) ? 1 : 2]));
  }

  // Every choice of k of the items, as lists of their indices
  function* choose(n, k, from = 0, pick = []) {
    if (pick.length === k) { yield pick.slice(); return; }
    for (let i = from; i <= n - (k - pick.length); i++) { pick.push(i); yield* choose(n, k, i + 1, pick); pick.pop(); }
  }

  const sum = (xs, f) => xs.reduce((s, x) => s + f(x), 0);
  // How far apart two sides are: the difference of their total mean, and half the difference of their uncertainty (the
  // square root of the sides' variances added: a side of unknown players is a gamble)
  const apart = (a, b) => Math.abs(sum(a, (x) => x.mu) - sum(b, (x) => x.mu)) + 0.5 * Math.abs(Math.sqrt(sum(a, (x) => x.sigma * x.sigma)) - Math.sqrt(sum(b, (x) => x.sigma * x.sigma)));

  // (U3: `given`, the starts' teams when the caller has them: the draws' two sides)
  function byRating(armies, given) {
    const n = armies.length;
    if (n < 2) return null;
    const teamOf = given || startTeams(armies);
    const t1 = teamOf[armies[0].spot];
    const first = armies.filter((a) => teamOf[a.spot] === t1), second = armies.filter((a) => teamOf[a.spot] !== t1);
    const g1 = new Set(spotsOf(first)), g2 = new Set(spotsOf(second));
    let best = null;
    for (const pick of choose(n, first.length)) {
      const inA = new Set(pick);
      const A = armies.filter((_, i) => inA.has(i)), B = armies.filter((_, i) => !inA.has(i));
      const d = apart(A, B);
      // (the halves' sides as the starts' two groups, whichever way round needs fewer moves)
      const moves = A.filter((a) => !g1.has(a.spot)).length + B.filter((a) => !g2.has(a.spot)).length;
      if (!best || d < best.d - 0.01 || (Math.abs(d - best.d) <= 0.01 && moves < best.moves)) best = { d, moves, A, B };
    }
    // (placed: each side stays where its starts are its own, the others fill the vacant ones, in order)
    const place = (side, group, out) => {
      const stay = side.filter((a) => group.has(a.spot));
      const taken = new Set(spotsOf(stay));
      const vacant = [...group].sort((a, b) => a - b).filter((s) => !taken.has(s));
      const movers = side.filter((a) => !group.has(a.spot));
      stay.forEach((a) => out.push([a.spot, a.spot, teamOf[a.spot]]));
      movers.forEach((a, k) => out.push([vacant[k], a.spot, teamOf[vacant[k]]]));
    };
    const arrange = [];
    place(best.A, g1, arrange);
    place(best.B, g2, arrange);
    arrange.sort((x, y) => x[0] - y[0]);
    const gap = Math.abs(sum(best.A, (x) => x.mu) - sum(best.B, (x) => x.mu));
    return { arrange, gap, moves: best.moves };
  }

  function changes(armies, arrange) {
    const teamNow = Object.fromEntries(armies.map((a) => [a.spot, a.team]));
    return arrange.filter(([spot, from, team]) => spot !== from || teamNow[spot] !== team).length;
  }

  // ---- (U3, 2026-12-11) game quality and the spawn values drawn at launch ----
  // The game quality of two sides: the chance of a draw between them as the rating model sees it (the server's
  // ratings.rs: beta = 250, half the starting uncertainty), from 0 (one side sure to win) to 1 (an even game of known
  // players). n players in all, c² = n·beta² + the sum of their variances; quality = sqrt(n·beta² / c²) · exp(−(mean of
  // side A − mean of side B)² / (2c²)), the sides' means being the sums of their players' means.
  const BETA = 250;
  function quality(A, B) {
    const n = A.length + B.length;
    if (!A.length || !B.length) return 0;
    const c2 = n * BETA * BETA + sum(A, (x) => x.sigma * x.sigma) + sum(B, (x) => x.sigma * x.sigma);
    const d = sum(A, (x) => x.mu) - sum(B, (x) => x.mu);
    return Math.sqrt((n * BETA * BETA) / c2) * Math.exp(-(d * d) / (2 * c2));
  }
  // The quality the lobby shows under the map: only with exactly two teams and every army on one of them (free for all, or
  // more teams: null)
  function gameQuality(armies) {
    const teams = [...new Set(armies.map((a) => a.team))];
    if (armies.length < 2 || teams.length !== 2 || teams.includes(0)) return null;
    return quality(armies.filter((a) => a.team === teams[0]), armies.filter((a) => a.team === teams[1]));
  }

  // The spawn values (the game option TeamSpawn; the launcher's data.js and the server's setup.rs DRAWN_SPAWNS): fixed
  // keeps the starts; every other value is drawn when the battle is launched (drawn(mode) true).
  const DRAWN = ["autobalance", "random", "balanced", "balanced_flex", "random_reveal", "balanced_reveal", "balanced_mirror_reveal", "balanced_flex_reveal"];
  const drawn = (mode) => DRAWN.includes(mode);
  const revealed = (mode) => /_reveal$/.test(mode || "");
  const shuffled = (xs, rnd) => { const a = xs.slice(); for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(rnd() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; } return a; };

  // Each start of one side paired with one of the other side's, as the map mirrors them: the reflection (through the
  // starts' middle, or across its line in x or in z) that pairs them closest, each start of P with the nearest unpaired one
  // of Q. null without positions or with sides of different sizes.
  function mirrorPairs(P, Q) {
    if (P.length !== Q.length || !P.length || [...P, ...Q].some((s) => s.x == null || s.z == null)) return null;
    const all = [...P, ...Q];
    const cx = sum(all, (s) => s.x) / all.length, cz = sum(all, (s) => s.z) / all.length;
    const ways = [(s) => [2 * cx - s.x, 2 * cz - s.z], (s) => [2 * cx - s.x, s.z], (s) => [s.x, 2 * cz - s.z]];
    let best = null;
    for (const way of ways) {
      const left = Q.slice(), pairs = new Map();
      let total = 0;
      for (const p of P) {
        const [mx, mz] = way(p);
        let k = 0;
        left.forEach((q, i) => { if (Math.hypot(q.x - mx, q.z - mz) < Math.hypot(left[k].x - mx, left[k].z - mz)) k = i; });
        total += Math.hypot(left[k].x - mx, left[k].z - mz);
        pairs.set(p.spot, left[k].spot);
        left.splice(k, 1);
      }
      if (!best || total < best.total) best = { total, pairs };
    }
    return best.pairs;
  }

  // Where each army starts and on which team, as `mode` draws it.
  //   starts: the starts it may use, [{ spot, x, z }] (an online lobby's or a Skirmish page's starts that aren't closed,
  //           with their places on the map when known)
  //   armies: [{ id, at, team, mu, sigma }]: `at` the start it is in now (one of `starts`), `id` what names it to the caller
  // -> [{ id, to, team }] for every army, or null (fewer than two armies, or fixed). Random: every army to a start drawn at
  // random, its team its own. Autobalance: "By rating" above (two equal halves, the fewest moves). Balanced: the split
  // into the starts' two sides (as byRating finds them) with the best game quality, every split tried; each side's
  // players in its starts at random. With tolerance: one drawn at random of the splits within 95% of the best quality.
  // Mirrored: as Balanced, and the two sides' players by rating in mirrored starts (as Balanced when the sides differ in
  // size or the starts have no places). The balanced values' teams are 1 and 2.
  // The armies' starts as two sides of equal size (one apart with an odd number), side 1 and side 2: their teams or odd
  // against even (startTeams) when those are that; else the starts' halves along the map's longer spread of them (by
  // their numbers without places). pos: spot -> { x, z }
  function sidesOf(plain, pos) {
    const teamOf = startTeams(plain);
    const t1 = teamOf[plain[0].spot];
    const one = plain.filter((a) => teamOf[a.spot] === t1).length;
    if (Math.abs(2 * one - plain.length) <= 1) return Object.fromEntries(plain.map((a) => [a.spot, teamOf[a.spot] === t1 ? 1 : 2]));
    const at = (a) => pos[a.spot] || {};
    const placed = plain.every((a) => at(a).x != null && at(a).z != null);
    const spread = (k) => Math.max(...plain.map((a) => at(a)[k])) - Math.min(...plain.map((a) => at(a)[k]));
    const key = placed ? (spread("x") >= spread("z") ? "x" : "z") : null;
    const sorted = plain.slice().sort((a, b) => (key ? at(a)[key] - at(b)[key] : 0) || a.spot - b.spot);
    return Object.fromEntries(sorted.map((a, k) => [a.spot, k < Math.ceil(sorted.length / 2) ? 1 : 2]));
  }

  function drawStarts(mode, starts, armies, rnd = Math.random) {
    if (!drawn(mode) || armies.length < 2) return null;
    if (mode === "random" || mode === "random_reveal") {
      const to = shuffled(starts, rnd);
      return armies.map((a, k) => ({ id: a.id, to: to[k].spot, team: a.team }));
    }
    const plain = armies.map((a) => ({ spot: a.at, team: a.team, mu: a.mu, sigma: a.sigma, id: a.id }));
    const pos = Object.fromEntries(starts.map((s) => [s.spot, s]));
    const teamOf = sidesOf(plain, pos);
    const g1 = plain.filter((a) => teamOf[a.spot] === 1).map((a) => a.spot).sort((x, y) => x - y);
    const g2 = plain.filter((a) => teamOf[a.spot] === 2).map((a) => a.spot).sort((x, y) => x - y);
    if (mode === "autobalance") {
      const r = byRating(plain, teamOf);
      const at = Object.fromEntries(plain.map((a) => [a.spot, a]));
      return r.arrange.map(([to, from, team]) => ({ id: at[from].id, to, team }));
    }
    // every split of the armies into the two sides' sizes, with its quality
    const n = plain.length;
    const splits = [];
    for (const pick of choose(n, g1.length)) {
      const inA = new Set(pick);
      const A = plain.filter((_, i) => inA.has(i)), B = plain.filter((_, i) => !inA.has(i));
      splits.push({ A, B, q: quality(A, B) });
    }
    const top = Math.max(...splits.map((s) => s.q));
    const flex = mode === "balanced_flex" || mode === "balanced_flex_reveal";
    const fit = flex ? splits.filter((s) => s.q >= 0.95 * top) : splits.filter((s) => s.q >= top - 1e-12);
    const { A, B } = fit[Math.floor(rnd() * fit.length)];
    const out = [];
    const pairs = mode === "balanced_mirror_reveal" ? mirrorPairs(g1.map((s) => pos[s] || { spot: s }), g2.map((s) => pos[s] || { spot: s })) : null;
    if (pairs && A.length === B.length) {
      const byMu = (xs) => xs.slice().sort((a, b) => b.mu - a.mu || a.spot - b.spot);
      const order = shuffled(g1, rnd);
      byMu(A).forEach((a, k) => out.push({ id: a.id, to: order[k], team: 1 }));
      byMu(B).forEach((b, k) => out.push({ id: b.id, to: pairs.get(order[k]), team: 2 }));
    } else {
      const s1 = shuffled(g1, rnd), s2 = shuffled(g2, rnd);
      A.forEach((a, k) => out.push({ id: a.id, to: s1[k], team: 1 }));
      B.forEach((b, k) => out.push({ id: b.id, to: s2[k], team: 2 }));
    }
    return out;
  }

  // A draw as the server's "arrange" (the setup's starts in another order, the open ones filling the starts the armies
  // left): starts as drawStarts takes them, armies with id = at = their start now
  function asArrange(placed) {
    const to = new Set(placed.map((p) => p.to)), from = new Set(placed.map((p) => p.id));
    const vacated = [...from].filter((s) => !to.has(s)).sort((a, b) => a - b);
    const filled = [...to].filter((s) => !from.has(s)).sort((a, b) => a - b);
    return placed.map((p) => [p.to, p.id, p.team]).concat(vacated.map((s, k) => [s, filled[k], 0])).sort((x, y) => x[0] - y[0]);
  }

  window.LobbyTeams = { teamsOf, oddEven, byRating, changes, quality, gameQuality, drawn, revealed, drawStarts, asArrange, mirrorPairs, sidesOf, DRAWN };
})();
