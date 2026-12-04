/* Grignote — tableau de bord « Usage & Spend » de l'Aperçu (copie du volet de CodexBar, MIT).
 * Lit `vue.usage` (src/usage.rs) : périodes 7j / 30j / 90j / mois / tout, série quotidienne, heatmap, échecs de relevé.
 * Les jours sont ceux du relevé (Europe/Brussels). Aucun appel réseau ici : tout vient de la vue déjà chargée. */
(function () {
  'use strict';
  var G = function () { return window.Grignote; };
  var CLE = 'grignote:usage';
  var PERIODES = ['7j', '30j', '90j', 'mois', 'tout'];
  var etat = (function () {
    var e = { periode: '30j', ventil: 'providers', jour: null, carte: 'daily' };
    try { var s = JSON.parse(localStorage.getItem(CLE) || '{}'); ['periode', 'ventil', 'carte'].forEach(function (k) { if (s[k]) e[k] = s[k]; }); } catch (x) {}
    if (PERIODES.indexOf(e.periode) < 0) e.periode = '30j';
    return e;
  })();
  function sauve() { try { localStorage.setItem(CLE, JSON.stringify({ periode: etat.periode, ventil: etat.ventil, carte: etat.carte })); } catch (x) {} }
  var NS = 'http://www.w3.org/2000/svg';
  function sv(nom, attrs, txt) {
    var n = document.createElementNS(NS, nom);
    Object.keys(attrs || {}).forEach(function (k) { n.setAttribute(k, attrs[k]); });
    if (txt !== undefined) n.textContent = txt;
    return n;
  }
  function T(k, v) { return G().T(k, v); }
  function el(t, c, x) { return G().el(t, c, x); }
  function loc() { return G().langue() === 'fr' ? 'fr-BE' : 'en-IE'; }
  function date(jour, opts) { return new Date(jour + 'T12:00:00Z').toLocaleDateString(loc(), Object.assign({ timeZone: 'UTC' }, opts)); }
  function ord(jour) { return Math.round(Date.parse(jour + 'T12:00:00Z') / 86400000); }
  function txt(z) { return new Date(z * 86400000 + 43200000).toISOString().slice(0, 10); }
  function sd(parts) { return new Intl.NumberFormat(loc(), { notation: parts >= 1000 ? 'compact' : 'standard', maximumFractionDigits: 1 }).format(parts || 0); }
  var PALETTE = ['#ff5229', '#4f8ef7', '#f5a623', '#34c759', '#af52de', '#5ac8fa', '#ff2d55', '#8e8e93', '#a2845e', '#30b0c7'];

  function segmente(options, courant, onChoix, cls) {
    var seg = el('div', 'cb-seg' + (cls ? ' ' + cls : '')); seg.setAttribute('role', 'tablist');
    options.forEach(function (o) {
      var b = el('button', o[0] === courant ? 'sel' : '', o[1]); b.type = 'button'; b.setAttribute('role', 'tab');
      b.onclick = function () { onChoix(o[0]); };
      seg.appendChild(b);
    });
    return seg;
  }

  // Jours de la période (tous, même sans relevé) avec leur total ; les jours non relevés valent 0.
  function serieJours(u, p) {
    var par = {}; (u.jours || []).forEach(function (j) { par[j.jour] = j; });
    var out = [];
    for (var z = ord(p.debut); z <= ord(p.fin); z++) {
      var j = par[txt(z)];
      out.push({ jour: txt(z), total_eur: j ? j.total_eur : 0, jetons: j ? j.jetons : 0, requetes: j ? j.requetes : 0,
        par_fournisseur: j ? j.par_fournisseur : {}, par_modele: j ? j.par_modele : [], releve: !!j });
    }
    return out;
  }

  function couleursFournisseurs(p) {
    var m = {}, k = 0, vus = {};
    p.par_fournisseur.forEach(function (f) {
      var c = f.couleur || PALETTE[k++ % PALETTE.length];
      while (vus[c.toLowerCase()] && k < 60) c = PALETTE[k++ % PALETTE.length];
      vus[c.toLowerCase()] = true; m[f.id] = c;
    });
    return m;
  }

  function chartSpend(jours, p, couleurs, lecture, onJour) {
    var W = G().mobile() ? 340 : 640, H = 230, ml = 52, mr = 8, mt = 8, mb = 28;
    var svg = sv('svg', { viewBox: '0 0 ' + W + ' ' + H, class: 'cb-chart', role: 'img', preserveAspectRatio: 'xMidYMid meet' });
    var max = 0; jours.forEach(function (j) { max = Math.max(max, j.total_eur); });
    var top = max <= 0 ? 1 : (function () { var p10 = Math.pow(10, Math.floor(Math.log10(max))); var m = max / p10; return (m <= 1 ? 1 : m <= 2 ? 2 : m <= 5 ? 5 : 10) * p10; })();
    var pas = top / 2, n = jours.length, pw = W - ml - mr, bw = Math.max(2, pw / Math.max(n, 1) * 0.7);
    for (var y = 0; y <= top + 1e-9; y += pas) {
      var py = mt + (H - mt - mb) * (1 - y / top);
      svg.appendChild(sv('line', { x1: ml, x2: W - mr, y1: py, y2: py, class: 'cb-grid' }));
      svg.appendChild(sv('text', { x: ml - 6, y: py + 4, 'text-anchor': 'end', class: 'cb-axis' }, y === 0 ? '€0' : G().eur(y).replace(/[,.]00(?!\d)/, '')));
    }
    var pasX = n > 60 ? 28 : n > 14 ? 7 : n > 7 ? 2 : 1;
    var cur = sv('line', { class: 'cb-cursor', x1: -10, x2: -10, y1: mt, y2: H - mb });
    jours.forEach(function (j, i) {
      var cx = ml + pw * (i + 0.5) / n;
      if ((n - 1 - i) % pasX === 0) {
        svg.appendChild(sv('text', { x: cx, y: H - mb + 16, 'text-anchor': 'middle', class: 'cb-axis' }, date(j.jour, { day: 'numeric', month: 'short' })));
      }
      var cumul = 0;
      p.par_fournisseur.forEach(function (f) {
        var v = (j.par_fournisseur[f.id] || {}).eur || 0;
        if (v <= 0) return;
        var h = (H - mt - mb) * v / top, yy = mt + (H - mt - mb) * (1 - (cumul + v) / top);
        svg.appendChild(sv('rect', { x: cx - bw / 2, y: yy, width: bw, height: Math.max(h, 0.5), rx: 1.5, fill: couleurs[f.id] }));
        cumul += v;
      });
      // zone cliquable pleine hauteur : un doigt n'a pas la précision d'une barre fine
      var zone = sv('rect', { x: ml + pw * i / n, y: mt, width: pw / n, height: H - mt - mb, fill: 'transparent', style: 'cursor:pointer' });
      zone.addEventListener('click', function () { onJour(j.jour); });
      svg.appendChild(zone);
    });
    svg.appendChild(cur);
    svg._repere = function (jour) {
      var i = jours.findIndex(function (j) { return j.jour === jour; });
      if (i < 0) return;
      var cx = ml + pw * (i + 0.5) / n;
      cur.setAttribute('x1', cx); cur.setAttribute('x2', cx);
    };
    return svg;
  }

  function detailJour(j, p, couleurs, jours, onJour) {
    var box = el('div', 'cb-dday');
    var tete = el('div', 'cb-dday-head');
    var sel = el('select', 'cb-field'); sel.setAttribute('aria-label', T('cb.u.day'));
    jours.slice().reverse().forEach(function (x) {
      if (!(x.total_eur > 0 || x.jetons > 0)) return;
      var o = el('option', null, date(x.jour, { year: 'numeric', month: 'short', day: 'numeric' })); o.value = x.jour; if (x.jour === j.jour) o.selected = true;
      sel.appendChild(o);
    });
    sel.onchange = function () { onJour(sel.value); };
    tete.appendChild(sel);
    tete.appendChild(el('b', 'cb-mono', G().eur(j.total_eur)));
    box.appendChild(tete);
    p.par_fournisseur.forEach(function (f) {
      var v = j.par_fournisseur[f.id]; if (!v || !(v.eur > 0)) return;
      var r = el('div', 'cb-drow');
      var d = el('i', 'cb-dot'); d.style.background = couleurs[f.id]; r.appendChild(d);
      r.appendChild(G().icone({ id: f.id, icone: f.icone }, 16));
      r.appendChild(el('span', null, f.nom + ' ' + G().eur(v.eur)));
      box.appendChild(r);
    });
    var ms = (j.par_modele || []).filter(function (m) { return m.eur > 0 || m.jetons > 0 || m.requetes > 0; });
    if (ms.length) {
      box.appendChild(el('h4', 'cb-dday-models', T('cb.u.models_day')));
      ms.slice(0, 20).forEach(function (m) {
        var s = el('div', 'cb-subrow');
        s.appendChild(el('span', 'cb-note', m.modele + (m.fournisseur ? ' · ' + m.fournisseur : '')));
        s.appendChild(el('span', 'cb-note cb-mono', G().eur(m.eur) + (m.jetons ? ' · ' + sd(m.jetons) : '') + (m.requetes ? ' · ' + sd(m.requetes) + ' ' + T('cb.requests') : '')));
        box.appendChild(s);
      });
    }
    return box;
  }

  function tableJours(jours, p, couleurs) {
    var wrap = el('div', 'cb-tablewrap');
    var tab = el('table', 'cb-table cb-dtable');
    var tr = el('tr'); [T('cb.u.day'), T('cb.u.providers'), T('cb.tracked_tokens'), T('cb.requests')].forEach(function (x, i) { tr.appendChild(el('th', i > 1 ? 'n' : '', x)); });
    tab.appendChild(tr);
    jours.slice().reverse().filter(function (j) { return j.releve && (j.total_eur > 0 || j.jetons > 0); }).slice(0, 60).forEach(function (j) {
      var r = el('tr');
      r.appendChild(el('td', null, date(j.jour, { weekday: 'short', month: 'short', day: 'numeric' })));
      var td = el('td', 'cb-picons');
      p.par_fournisseur.forEach(function (f) {
        if (((j.par_fournisseur[f.id] || {}).eur || 0) > 0) { var ic = G().icone({ id: f.id, icone: f.icone }, 18); ic.title = f.nom; td.appendChild(ic); }
      });
      r.appendChild(td);
      r.appendChild(el('td', 'n', j.jetons > 0 ? sd(j.jetons) : '—'));
      r.appendChild(el('td', 'n', j.requetes > 0 ? sd(j.requetes) : '≥0'));
      tab.appendChild(r);
    });
    wrap.appendChild(tab);
    return wrap;
  }

  // Heatmap de jetons sur 365 jours : colonnes = semaines (lundi en haut), jours non relevés hachurés.
  function heatmap(u) {
    var hm = u.heatmap, par = {}; hm.jours.forEach(function (j) { par[j.jour] = j.jetons; });
    var fin = ord(u.aujourdhui), debut = fin - (hm.sur - 1);
    var wd0 = (new Date(debut * 86400000 + 43200000).getUTCDay() + 6) % 7; // lundi = 0
    var max = 0; hm.jours.forEach(function (j) { max = Math.max(max, j.jetons); });
    var box = el('div', 'cb-heat');
    if (etat.carte === 'daily') {
      var grille = el('div', 'cb-heat-grid');
      var mois = el('div', 'cb-heat-months');
      var colonnes = Math.ceil((wd0 + hm.sur) / 7);
      grille.style.gridTemplateColumns = 'repeat(' + colonnes + ', 1fr)';
      var dernierMois = -1;
      for (var c = 0; c < colonnes; c++) {
        var z0 = debut - wd0 + c * 7, m = new Date(z0 * 86400000 + 43200000).getUTCMonth();
        var s = el('span', null, m !== dernierMois && c > 0 ? date(txt(z0), { month: 'short' }) : ''); dernierMois = m;
        mois.appendChild(s);
      }
      mois.style.gridTemplateColumns = 'repeat(' + colonnes + ', 1fr)';
      box.appendChild(mois);
      for (var i = 0; i < colonnes * 7; i++) {
        var col = Math.floor(i / 7), ligne = i % 7, z = debut - wd0 + col * 7 + ligne;
        var cell = el('i', 'cb-heat-c');
        cell.style.gridColumn = String(col + 1); cell.style.gridRow = String(ligne + 1);
        if (z < debut || z > fin) { cell.className += ' vide'; }
        else {
          var jr = txt(z), v = par[jr];
          if (v === undefined) cell.className += ' absent';
          else if (v > 0) cell.className += ' n' + Math.min(4, 1 + Math.floor(3.999 * Math.sqrt(v / max)));
          cell.title = date(jr, { weekday: 'short', year: 'numeric', month: 'short', day: 'numeric' }) + ' · ' + (v === undefined ? T('cb.u.norecord') : sd(v) + ' ' + T('cb.tracked_tokens').toLowerCase());
        }
        grille.appendChild(cell);
      }
      box.appendChild(grille);
    } else {
      // Semaine (lundi) ou cumul : même série, autre lecture.
      var points = [], cumul = 0, semaine = {};
      for (var q = debut; q <= fin; q++) {
        var t = par[txt(q)] || 0; cumul += t;
        var lundi = q - ((new Date(q * 86400000 + 43200000).getUTCDay() + 6) % 7);
        semaine[lundi] = (semaine[lundi] || 0) + t;
        points.push({ z: q, v: etat.carte === 'cumulative' ? cumul : null });
      }
      var W = 640, H = 150, ml = 6, mb = 18, svg = sv('svg', { viewBox: '0 0 ' + W + ' ' + H, class: 'cb-chart', preserveAspectRatio: 'xMidYMid meet' });
      var serie = etat.carte === 'cumulative' ? points.map(function (x) { return x.v; }) : Object.keys(semaine).sort().map(function (k) { return semaine[k]; });
      var mx = Math.max.apply(null, serie.concat([1]));
      if (etat.carte === 'cumulative') {
        var d = serie.map(function (v, k) { return (k ? 'L' : 'M') + (ml + (W - 2 * ml) * k / Math.max(serie.length - 1, 1)).toFixed(1) + ' ' + (H - mb - (H - mb - 4) * v / mx).toFixed(1); }).join(' ');
        svg.appendChild(sv('path', { d: d, fill: 'none', stroke: 'var(--cb-green)', 'stroke-width': 2 }));
      } else {
        var bw = (W - 2 * ml) / serie.length;
        serie.forEach(function (v, k) {
          var h = (H - mb - 4) * v / mx;
          svg.appendChild(sv('rect', { x: ml + k * bw + 1, y: H - mb - h, width: Math.max(bw - 2, 1), height: Math.max(h, 0.5), rx: 1.5, fill: 'var(--cb-green)' }));
        });
      }
      svg.appendChild(sv('text', { x: ml, y: H - 3, class: 'cb-axis' }, date(txt(debut), { month: 'short', year: 'numeric' })));
      svg.appendChild(sv('text', { x: W - ml, y: H - 3, 'text-anchor': 'end', class: 'cb-axis' }, date(txt(fin), { month: 'short', year: 'numeric' })));
      box.appendChild(svg);
    }
    return box;
  }

  function rendre(vue, ctx) {
    var u = vue.usage;
    var p = u.periodes[etat.periode] || u.periodes['30j'];
    var box = el('div', 'cb-dash cb-usage');
    var rerendre = function () { sauve(); ctx.rendre(); };

    // En-tête : titre, sous-titre, Actualiser, périodes.
    var h = el('header', 'cb-dhead');
    var g = el('div'); g.appendChild(el('h2', null, T('cb.usage_spend'))); g.appendChild(el('p', 'cb-note', T('cb.dash.sub'))); h.appendChild(g);
    var ctl = el('div', 'cb-dctl');
    var rf = el('button', 'cb-btn'); rf.type = 'button'; rf.appendChild(G().glyphe('refresh', 14)); rf.appendChild(document.createTextNode(' ' + T('cb.refresh')));
    rf.disabled = ctx.rafraichit(); rf.onclick = function () { ctx.refresh(); };
    ctl.appendChild(rf); h.appendChild(ctl); box.appendChild(h);
    box.appendChild(segmente(PERIODES.map(function (k) { return [k, T('cb.u.p.' + k)]; }), etat.periode, function (k) { etat.periode = k; etat.jour = null; rerendre(); }, 'cb-seg-wide'));

    // Fuseau des statistiques (fixe : les jours du relevé).
    var tz = el('div', 'cb-tz');
    tz.appendChild(el('label', 'cb-note', T('cb.u.tz')));
    var sel = el('select', 'cb-field'); var o = el('option', null, u.fuseau); sel.appendChild(o); sel.disabled = true; tz.appendChild(sel);
    tz.appendChild(el('p', 'cb-note', T('cb.u.tz.note')));
    box.appendChild(tz);

    // Échecs de relevé.
    var ec = u.echecs_releve;
    if (ec && ec.nombre > 0) {
      var det = el('details', 'cb-failures');
      det.appendChild(el('summary', null, '⚠ ' + T('cb.u.failures', { n: ec.nombre })));
      var cpt = {}; (ec.par_fournisseur || []).forEach(function (x) { cpt[x.id] = x.jours_en_erreur; });
      ec.liste.forEach(function (x) { det.appendChild(el('p', 'cb-note', x.nom + ' : ' + G().erreurLisible(x.erreur) + (cpt[x.id] ? ' (' + cpt[x.id] + ' ' + T('cb.u.days_err') + ')' : ''))); });
      box.appendChild(det);
    }

    // Résumé de la période.
    var r = el('div', 'cb-dcard cb-usum');
    r.appendChild(el('div', 'cb-note', T('cb.cur')));
    r.appendChild(el('div', 'cb-note', T('cb.partial') + ' · ' + T('cb.coverage') + ': ' + p.couverture.jours + ' / ' + p.couverture.sur));
    var st = el('div', 'cb-stats');
    st.appendChild(G().stat(T('cb.est_spend'), G().eur(p.total_eur)));
    st.appendChild(G().stat(T('cb.tracked_tokens'), '~' + sd(p.jetons)));
    st.appendChild(G().stat(T('cb.subscriptions'), String(p.abonnements.avec_depense)));
    r.appendChild(st);
    r.appendChild(G().tuilesJetons(p.jetons_detail));
    var tf = p.tarification;
    r.appendChild(el('p', 'cb-note', T('cb.priced') + ' ' + tf.tarifes + ' · ' + T('cb.unpriced') + ' ' + tf.non_tarifes + ' · ' + T('cb.unmetered') + ' ' + tf.non_mesures + ' · ' + T('cb.estimated') + ' ' + tf.estimes + ' · ' + T('cb.list_price')));
    box.appendChild(r);

    // Providers / Models.
    var vf = el('div', 'cb-dcard');
    vf.appendChild(segmente([['providers', T('cb.u.providers')], ['models', T('cb.models')]], etat.ventil, function (k) { etat.ventil = k; rerendre(); }));
    if (etat.ventil === 'providers') {
      p.par_fournisseur.forEach(function (f, i) {
        var row = G().rang(i, G().icone({ id: f.id, icone: f.icone }, 20), f.nom, f.jetons ? sd(f.jetons) + ' ' + T('cb.tracked_tokens').toLowerCase() : null,
          f.eur > 0 || f.jetons > 0 ? G().eur(f.eur) : T('cb.spend_unavailable'), !(f.eur > 0));
        row.classList.add('clic'); row.onclick = function () { location.hash = '#/f/' + encodeURIComponent(f.id); };
        vf.appendChild(row);
        f.modeles.slice(0, 8).forEach(function (m) {
          var s = el('div', 'cb-subrow');
          s.appendChild(el('span', 'cb-note', m.modele));
          s.appendChild(el('span', 'cb-note cb-mono', G().eur(m.eur) + (m.jetons ? ' · ' + sd(m.jetons) : '')));
          vf.appendChild(s);
        });
      });
    } else {
      p.par_modele.slice(0, 30).forEach(function (m, i) {
        vf.appendChild(G().rang(i, G().icone({ id: m.fournisseur_id }, 20), m.modele, m.fournisseur,
          G().eur(m.eur) + (m.jetons ? ' · ' + sd(m.jetons) : '')));
      });
      if (!p.par_modele.length) vf.appendChild(el('p', 'cb-note', T('cb.no_data')));
    }
    box.appendChild(vf);

    // Dépenses estimées (graphique cliquable).
    var jours = serieJours(u, p), couleurs = couleursFournisseurs(p);
    var cs = el('div', 'cb-dcard');
    cs.appendChild(el('h3', null, T('cb.est_spend')));
    cs.appendChild(el('p', 'cb-note', date(p.debut, { year: 'numeric', month: 'short', day: 'numeric' }) + ' – ' + date(p.fin, { year: 'numeric', month: 'short', day: 'numeric' }) + ' · ' + T('cb.u.daily')));
    cs.appendChild(el('p', 'cb-note', T('cb.u.click')));
    var haut = jours.reduce(function (a, j) { return j.total_eur > a.total_eur ? j : a; }, { total_eur: 0 });
    var kv = el('div', 'cb-kv');
    var k1 = el('span', 'cb-kv-v'); k1.appendChild(el('span', 'cb-note', T('cb.u.recorded'))); k1.appendChild(el('b', 'cb-mono', G().eur(p.total_eur))); kv.appendChild(k1);
    if (haut.jour) { var k2 = el('span', 'cb-kv-v'); k2.appendChild(el('span', 'cb-note', T('cb.u.highest'))); k2.appendChild(el('b', 'cb-mono', date(haut.jour, { year: 'numeric', month: 'short', day: 'numeric' }) + ' · ' + G().eur(haut.total_eur))); kv.appendChild(k2); }
    cs.appendChild(kv);
    var zone = el('div');
    var choisi = etat.jour && jours.some(function (j) { return j.jour === etat.jour; }) ? etat.jour : (haut.jour || null);
    var onJour = function (jr) { etat.jour = jr; maj(); };
    var chart = chartSpend(jours, p, couleurs, null, onJour);
    var cb = el('div', 'cb-chartbox'); cb.appendChild(chart); cs.appendChild(cb);
    function maj() {
      var jr = etat.jour || choisi;
      zone.textContent = '';
      var j = jours.filter(function (x) { return x.jour === jr; })[0];
      if (j) { chart._repere(jr); zone.appendChild(detailJour(j, p, couleurs, jours, onJour)); }
    }
    cs.appendChild(zone);
    var lg = el('div', 'cb-legend');
    p.par_fournisseur.filter(function (f) { return f.eur > 0; }).forEach(function (f) {
      var i = el('span', 'cb-lg'); var d = el('span', 'cb-dot'); d.style.background = couleurs[f.id]; i.appendChild(d); i.appendChild(document.createTextNode(f.nom)); lg.appendChild(i);
    });
    cs.appendChild(lg);
    box.appendChild(cs);
    maj();

    // Tableau quotidien.
    var ct = el('div', 'cb-dcard');
    ct.appendChild(el('h3', null, T('cb.daily')));
    ct.appendChild(tableJours(jours, p, couleurs));
    box.appendChild(ct);

    // Activité en jetons (365 jours).
    var ca = el('div', 'cb-dcard');
    ca.appendChild(el('h3', null, T('cb.u.activity')));
    ca.appendChild(el('p', 'cb-note', '~' + sd(u.heatmap.total_jetons) + ' · ' + T('cb.coverage') + ': ' + u.heatmap.jours_releves + ' / ' + u.heatmap.sur));
    ca.appendChild(segmente([['daily', T('cb.u.c.daily')], ['weekly', T('cb.u.c.weekly')], ['cumulative', T('cb.u.c.cumulative')]], etat.carte, function (k) { etat.carte = k; rerendre(); }));
    ca.appendChild(heatmap(u));
    box.appendChild(ca);
    return box;
  }

  window.GrignoteUsage = { rendre: rendre };
})();
