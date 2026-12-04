/* Grignote — interface d'après CodexBar 0.85 (Peter Steinberger, MIT).
 * La page est la fenêtre du menu CodexBar agrandie : rangée Aperçu + fournisseurs, cartes, pied de menu ;
 * à droite, le tableau de bord « Usage & Spend » (Aperçu) ou le détail du fournisseur.
 * Données : /api/vue (rythme, réserve, jetons, `depenses` calculés par le serveur — src/codexbar.rs).
 * Aucun innerHTML : tout passe par textContent / createElementNS. */
(function () {
  'use strict';
  var T = function (k, v) { return (window.staT || function (x) { return x; })(k, v); };
  var NS = 'http://www.w3.org/2000/svg';
  var PERIODES_DASH = ['7j', '30j'];
  var CLE = 'grignote:periode';
  var periode = (function () { try { return localStorage.getItem(CLE) || '30j'; } catch (e) { return '30j'; } })();
  if (PERIODES_DASH.indexOf(periode) < 0) periode = '30j';
  var vue = null;
  var rafraichit = false;
  var route = { vue: 'app', sel: 'overview' };

  // Logos colorés (cloud) : pas de gabarit monochrome ; les autres sont des gabarits CodexBar (masque + couleur du texte).
  var COLORES = { hetzner: 1, ovh: 1, infomaniak: 1 };
  var COULEURS = { hetzner: '#d50c2d', ovh: '#2b4fd8', infomaniak: '#0098ff', claude: '#cc7c5e', claudeplatform: '#cc7c5e', grok: '#10a37f',
    gemini: '#ab87ea', openrouter: '#6467f2', moonshot: '#205deb', deepseek: '#4d6bfe', mistral: '#ff5229', xai: '#8e8e93',
    elevenlabs: '#8e8e93', huggingface: '#ffd21e' };
  var PALETTE = ['#cc7c5e', '#5ea0ad', '#6467f2', '#ff5229', '#10a37f', '#ab87ea', '#d2a431', '#4d6bfe', '#8e8e93', '#d50c2d', '#0098ff', '#7b9e45', '#c45a9a', '#2b4fd8'];

  function el(tag, cls, txt) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (txt !== undefined && txt !== null) e.textContent = txt;
    return e;
  }
  function sv(tag, attrs, txt) {
    var e = document.createElementNS(NS, tag);
    for (var k in attrs) e.setAttribute(k, attrs[k]);
    if (txt !== undefined) e.textContent = txt;
    return e;
  }
  function langue() { return (document.documentElement.lang || 'fr').slice(0, 2); }
  function loc() { return langue() === 'fr' ? 'fr-BE' : 'en-IE'; }
  function eur(v, approx) {
    if (v === null || v === undefined || isNaN(v)) return '—';
    if (Math.abs(v) < 0.005) v = 0;   // jamais « -0,00 € »
    return (approx ? '~' : '') + new Intl.NumberFormat(loc(), { style: 'currency', currency: 'EUR', minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(v);
  }
  function eurCourt(v) {
    return new Intl.NumberFormat(loc(), { style: 'currency', currency: 'EUR', minimumFractionDigits: 0, maximumFractionDigits: v < 10 ? 2 : 0 }).format(v);
  }
  function nombre(v) {
    v = v || 0;
    return new Intl.NumberFormat(loc(), { notation: v >= 1000 ? 'compact' : 'standard', maximumFractionDigits: v >= 1000 ? 1 : 0 }).format(v);
  }
  function pct(v) { return Math.round(v); }
  // Vue smartphone : media query (jamais le user-agent), bascule vers 600 px de large.
  var MQ = window.matchMedia ? window.matchMedia('(max-width: 600px)') : { matches: false };
  function mobile() { return !!MQ.matches; }
  if (MQ.addEventListener) MQ.addEventListener('change', function () { if (typeof rendre === 'function' && vue) rendre(); });
  // Fournisseurs lus par cookie de session du navigateur distant (grignote-cookies) et erreurs de session.
  var CONSOLES_WEB = ['mistral', 'claudeplatform', 'perplexity', 'kimi', 'typesafe'];
  var ERREUR_SESSION = /session|cookie|not logged|log ?in|sign in|expired|unauthori[sz]ed|credential/i;
  // Libellés écrits en français par le collecteur (the collector) : traduits en EN à l'affichage.
  var LIB_EN = [[/Crédit API : (\d+),(\d+) \$/, 'API credit: $$$1.$2'], [/Crédits API · cycle depuis le/, 'API credits · cycle since'], [/Cloud : /, 'Cloud: '], [/€\/mois au tarif courant/, '€/month at current rate'],
    [/ · palier /, ' · tier '], [/dépassés le/, 'exceeded on'], [/^Crédits$/, 'Credits'], [/\bmois\b/g, 'month'], [/\bCrédits\b/g, 'Credits']];
  // Ligne « Last 30 days $x » du relais /usage : dépense Extra usage facturée par la source, dans SA devise ($).
  function lib(s) {
    if (s === 'Last 30 days') return T('cb.extra30');
    // Libellés de fenêtre de la source (EN) : traduits à l'affichage en FR seulement, données intactes.
    if (s && langue() === 'fr') {
      var fixes = { 'Session': 'Session', 'Weekly': 'Semaine', 'Monthly': 'Mois' };
      if (fixes[s]) return fixes[s];
      var w = /^(.+) weekly$/.exec(s);
      if (w) return w[1] + ' · semaine';
      return s;
    }
    if (!s || langue() !== 'en') return s;
    LIB_EN.forEach(function (r) { s = s.replace(r[0], r[1]); });
    return s;
  }
  // Erreurs connues des sources : message lisible, texte brut en info-bulle / section Statut.
  // Aucun message affiché ne parle de CodexBar : le mot devient « Grignote » et les consignes qui renvoient
  // à l'interface de CodexBar (menu du fournisseur, source de cookie…) sont retirées. (Seule la mention de licence reste.)
  function sansCB(t) {
    if (!t) return t;
    var parts = String(t).split(/(?<=[.!?])\s+/).filter(function (p) { return !/provider menu|beside Cookie source|menu bar|Cookie source/i.test(p); });
    return parts.join(' ').replace(/CodexBar's/g, "Grignote's").replace(/CodexBar/g, 'Grignote');
  }
  function erreurLisible(brut) {
    if (!brut) return brut;
    var s = sansCB(String(brut).replace(/^\s*Provider plugin script failed:\s*/i, ''));
    if (/Update Grignote or report this|response changed|report this to Grignote/i.test(s)) return T('cb.err.format');
    if (/up to date/i.test(s)) return T('cb.err.uptodate');
    if (/coding plan|不存在/i.test(s)) return T('cb.err.zai_plan');
    if (/keychain|trousseau/i.test(s)) return T('cb.err.keychain');
    if (ERREUR_SESSION.test(s)) return T('cb.err.session');
    return s;
  }
  function dateLongue(iso) {
    return new Date(iso).toLocaleDateString(loc(), { timeZone: 'Europe/Brussels', year: 'numeric', month: 'short', day: 'numeric' });
  }
  function duree(s) {
    s = Math.max(0, Math.round(s));
    var d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60);
    var fr = langue() === 'fr';
    var u = fr ? { d: ' j', h: ' h', m: ' min' } : { d: 'd', h: 'h', m: 'm' };
    var sep = fr ? ' ' : ' ';
    if (d > 0) return d + u.d + sep + h + u.h;
    if (h > 0) return h + u.h + sep + m + u.m;
    return m + u.m;
  }
  function ilYa(iso) {
    if (!iso) return null;
    var s = (Date.now() - new Date(iso).getTime()) / 1000;
    if (s < 60) return T('cb.just_now');
    return T('cb.updated_ago', { d: duree(s) });
  }
  function couleur(f) { return (f && (f.couleur || COULEURS[f.id])) || '#8e8e93'; }

  // ── icônes ──
  function icone(f, taille) {
    var s = el('span', 'cb-ic' + (COLORES[f.id] ? ' cb-ic-col' : ''));
    s.style.setProperty('--s', (taille || 20) + 'px');
    var url = 'url(/' + (f.icone || 'icons/' + f.id + '.svg') + ')';
    if (COLORES[f.id]) s.style.backgroundImage = url; else s.style.setProperty('--ic', url);
    s.dataset.id = f.id;
    s.setAttribute('aria-hidden', 'true');
    return s;
  }
  function glyphe(nom, taille) {
    var chemins = {
      refresh: 'M3 8a5 5 0 0 1 8.7-3.3M13 8a5 5 0 0 1-8.7 3.3M11.7 1.5v3.2H8.5M4.3 11.3v3.2h3.2',
      gear: 'M8 5.4a2.6 2.6 0 1 0 0 5.2 2.6 2.6 0 0 0 0-5.2zM6.8 1.6h2.4l.4 1.7 1 .5 1.5-.9 1.7 1.7-.9 1.5.5 1 1.7.4v2.4l-1.7.4-.5 1 .9 1.5-1.7 1.7-1.5-.9-1 .5-.4 1.7H6.8l-.4-1.7-1-.5-1.5.9-1.7-1.7.9-1.5-.5-1-1.7-.4V6.8l1.7-.4.5-1-.9-1.5 1.7-1.7 1.5.9 1-.5z',
      info: 'M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM8 7v4.2M8 4.6v.1',
      share: 'M8 10V2M5 4.5 8 1.5l3 3M3.5 7.5v6h9v-6',
      chevron: 'M6 3l5 5-5 5', warn: 'M8 2 1.5 13.5h13zM8 6.5v3.5M8 11.8v.1',
      back: 'M10 3 5 8l5 5', key: 'M9.5 6.5a3 3 0 1 1-1.2 2.4L3 14.2v-2.4l1.2-.1v-1.2h1.2L7 8.9A3 3 0 0 1 9.5 6.5zM11.2 7.8h.01', quit: 'M2.5 2.5h11v11h-11zM5.5 5.5l5 5M10.5 5.5l-5 5'
    };
    var s = sv('svg', { viewBox: '0 0 16 16', width: taille || 14, height: taille || 14, fill: 'none', stroke: 'currentColor',
      'stroke-width': '1.3', 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' });
    s.appendChild(sv('path', { d: chemins[nom] }));
    s.setAttribute('class', 'cb-gl');
    return s;
  }

  // ── barre de progression (UsageProgressBar : 6 px, piste 22 %, pastille de rythme) ──
  function barre(restantPct, tint, attenduRestant, deficit) {
    var b = el('div', 'cb-bar');
    b.setAttribute('role', 'progressbar');
    b.setAttribute('aria-valuenow', String(pct(restantPct)));
    b.setAttribute('aria-valuemin', '0'); b.setAttribute('aria-valuemax', '100');
    var f = el('span', 'cb-fill');
    f.style.width = Math.max(0, Math.min(100, restantPct)) + '%';
    f.style.background = tint;
    b.appendChild(f);
    // Repères d'alerte de quota de CodexBar : 50 % et 80 % utilisés = 50 % et 20 % restants.
    [20, 50].forEach(function (p) { var t = el('span', 'cb-warn'); t.style.left = p + '%'; b.appendChild(t); });
    if (attenduRestant !== null && attenduRestant !== undefined) {
      var p = el('span', 'cb-pace' + (deficit ? ' deficit' : ''));
      p.style.left = Math.max(0, Math.min(100, attenduRestant)) + '%';
      b.appendChild(p);
    }
    return b;
  }

  // ── métriques d'une carte : fenêtres de quota, puis état chiffré (€) quand la source le donne ──
  function metriques(f) {
    var m = [];
    (f.fenetres || []).forEach(function (w) {
      if (w.utilise_pct === null || w.utilise_pct === undefined) return;
      var restant = w.restant_pct !== null && w.restant_pct !== undefined ? w.restant_pct : 100 - w.utilise_pct;
      m.push({ titre: lib(w.libelle) || T('cb.quota'), restant: restant, w: w });
    });
    var e = f.etat;
    if (e && e.limite > 0 && e.utilise !== null && e.utilise !== undefined) {
      m.push({ titre: lib(e.libelle) || T('cb.budget'), restant: Math.max(0, (e.limite - e.utilise) / e.limite * 100), etat: e });
    }
    return m;
  }

  function ligneMetrique(mt, tint) {
    var c = el('div', 'cb-metric');
    var tete = el('div', 'cb-mhead');
    var g = el('div', 'cb-mtitle');
    g.appendChild(el('span', 'cb-mname', mt.titre));
    g.appendChild(el('span', 'cb-mpct', T('cb.pct_left', { p: pct(mt.restant) })));
    tete.appendChild(g);
    var w = mt.w;
    if (w && w.remise) {
      var reste = (new Date(w.remise).getTime() - Date.now()) / 1000;
      if (reste > 0) tete.appendChild(el('span', 'cb-note cb-reset', T('cb.resets_in', { d: duree(reste) })));
    }
    c.appendChild(tete);
    var attendu = null, deficit = false;
    if (w && typeof w.attendu_pct === 'number') { attendu = 100 - w.attendu_pct; deficit = w.ecart_pct > 0; }
    c.appendChild(barre(mt.restant, tint, attendu, deficit));
    if (w && typeof w.ecart_pct === 'number') {
      var ec = Math.round(Math.abs(w.ecart_pct));
      var gauche = ec === 0 ? T('cb.on_pace') : (w.ecart_pct > 0 ? T('cb.deficit', { p: ec }) : T('cb.reserve', { p: ec }));
      var droite = null;
      if (w.tient_jusqu_a_remise) droite = T('cb.lasts');
      else if (typeof w.epuise_dans_s === 'number') droite = w.epuise_dans_s <= 0 ? T('cb.runs_out_now') : T('cb.runs_out', { d: duree(w.epuise_dans_s) });
      c.appendChild(el('p', 'cb-note cb-meta', droite ? gauche + ' · ' + droite : gauche));
    }
    if (mt.etat) {
      var u = mt.etat;
      c.appendChild(el('p', 'cb-note cb-meta', T('cb.used_of', { u: eur(u.utilise), l: eur(u.limite) })));
    }
    return c;
  }

  // ── carte fournisseur (en-tête, métriques, renouvellement, crédits de remise, coût) ──
  function carte(f, opts) {
    opts = opts || {};
    var tint = couleur(f);
    var c = el('div', 'cb-card' + (opts.ligne ? ' cb-row' : ''));
    var h = el('div', 'cb-head');
    var l1 = el('div', 'cb-line1');
    l1.appendChild(el('span', 'cb-name', f.nom));
    if (f.compte) l1.appendChild(el('span', 'cb-email', f.compte));
    if (opts.ligne) l1.appendChild(glyphe('chevron', 12));
    h.appendChild(l1);
    var l2 = el('div', 'cb-line2');
    var sous;
    if (rafraichit) sous = el('span', 'cb-note', T('cb.refreshing'));
    else if (f.erreur && !(f.fenetres || []).length && !f.solde) { sous = el('span', 'cb-note cb-err', erreurLisible(f.erreur)); sous.title = sansCB(f.erreur); }
    else {
      var maj = f.maj || (vue && vue.maj);
      sous = el('span', 'cb-note', maj ? T('cb.updated', { t: ilYa(maj) }) : T('cb.updated_never'));
    }
    l2.appendChild(sous);
    if (f.plan) l2.appendChild(el('span', 'cb-note cb-plan', f.plan));
    h.appendChild(l2);
    c.appendChild(h);
    // Erreur de session : renvoyer vers le navigateur distant (consoles web) ou vers le Mac (carte posée par le relais).
    if (f.erreur && !(f.fenetres || []).length && ERREUR_SESSION.test(f.erreur)) {
      if (f.source === 'mac') {
        var s1 = el('p', 'cb-note cb-reco');
        var sp = el('span', 'cb-link', T('cb.reconnect_mac')); sp.title = sansCB(f.erreur);
        s1.appendChild(sp); c.appendChild(s1);
      } else if (CONSOLES_WEB.indexOf(f.id) >= 0) {
        var s2 = el('p', 'cb-note cb-reco');
        var lk = el('a', 'cb-link', T('cb.reconnect')); lk.href = '/connexion/'; lk.target = '_blank'; lk.rel = 'noopener'; lk.title = sansCB(f.erreur);
        lk.onclick = function (e) { e.stopPropagation(); };
        s2.appendChild(lk); c.appendChild(s2);
      }
    }

    var ms = metriques(f);
    if (ms.length) {
      var zone = el('div', 'cb-metrics');
      ms.forEach(function (mt) { zone.appendChild(ligneMetrique(mt, tint)); });
      c.appendChild(zone);
    }
    // Solde prépayé (CodexBar : texte de la fenêtre « Balance » / « Credits » sous la barre).
    if (f.solde && f.solde.texte && f.solde.texte !== f.plan) c.appendChild(el('p', 'cb-note cb-meta cb-solde', lib(f.solde.texte)));
    (f.lignes || []).forEach(function (l) {
      var r = el('div', 'cb-kv');
      r.appendChild(el('span', 'cb-note', lib(l.libelle)));
      var d = el('span', 'cb-kv-v');
      if (l.valeur) d.appendChild(el('span', 'cb-strong', lib(l.valeur)));
      if (l.secondaire) d.appendChild(el('span', 'cb-note', lib(l.secondaire)));
      r.appendChild(d);
      c.appendChild(r);
    });
    if (f.source === 'mac') c.appendChild(el('p', 'cb-note cb-src', T('cb.src_mac')));
    if (f.renouvellement) c.appendChild(el('p', 'cb-note cb-renew', T('cb.renews', { d: dateLongue(f.renouvellement) })));
    if (f.credits_remise && f.credits_remise.disponibles) {
      var cr = el('div', 'cb-credits');
      cr.appendChild(el('div', 'cb-mname', T('cb.reset_credits')));
      var r = el('div', 'cb-credits-line');
      r.appendChild(el('span', 'cb-strong', T('cb.available', { n: f.credits_remise.disponibles })));
      var delais = (f.credits_remise.delais || []).map(function (iso) {
        return duree((new Date(iso).getTime() - Date.now()) / 1000);
      }).filter(function (x) { return x; });
      if (delais.length) r.appendChild(el('span', 'cb-note', '◷ ' + delais.join(' · ')));
      cr.appendChild(r);
      c.appendChild(cr);
    }
    if (opts.cout) c.appendChild(sectionCout(f));
    return c;
  }

  function sectionCout(f) {
    var s = el('div', 'cb-cost');
    s.appendChild(el('div', 'cb-mname', T('cb.cost')));
    var j = f.jetons || {};
    var auj = ((f.conso || {}).aujourdhui || {}).eur;
    var m30 = ((f.conso || {})['30j'] || {}).eur;
    // Jetons absents ou nuls : masqués (comme CodexBar), la ligne ne garde que le coût.
    s.appendChild(el('p', 'cb-note cb-meta cb-mono', T(j.aujourdhui > 0 ? 'cb.today_line' : 'cb.today_line0', { c: eur(auj), t: nombre(j.aujourdhui) })));
    s.appendChild(el('p', 'cb-note cb-meta cb-mono', T(j['30j'] > 0 ? 'cb.30d_line' : 'cb.30d_line0', { c: eur(m30), t: nombre(j['30j']) })));
    if (f.passerelle) {
      var c30 = (f.conso || {})['30j'] || {};
      s.appendChild(el('p', 'cb-note cb-meta cb-mono', T('cb.gw_line', { r: nombre(c30.requetes), e: nombre(c30.echecs || 0) })));
      s.appendChild(el('p', 'cb-note cb-meta cb-gw', T('cb.gw_included')));
    }
    return s;
  }

  // ── rangée Aperçu + fournisseurs ──
  function tous() {
    var r = [];
    ((vue && vue.categories) || []).forEach(function (cat) { (cat.fournisseurs || []).forEach(function (f) { r.push(f); }); });
    return r;
  }
  function restantMini(f) {
    var ms = metriques(f);
    return ms.length ? ms[0].restant : null;
  }
  var selVu = null;   // onglet sélectionné au rendu précédent
  var scrollBandeau = null;   // scrollLeft du bandeau d'onglets, conservé d'un rendu à l'autre
  function commutateur(fs) {
    var g = el('div', 'cb-switch');
    g.setAttribute('role', 'tablist');
    var b = el('button', 'cb-sw' + (route.sel === 'overview' ? ' sel' : ''));
    b.setAttribute('role', 'tab');
    var ic = el('span', 'cb-ic cb-sw-ov'); ic.style.setProperty('--s', '21px');
    ic.style.setProperty('--ic', 'url(/icons/overview.svg)');
    b.appendChild(ic); b.appendChild(el('span', 'cb-sw-l', T('cb.overview')));
    b.onclick = function () { location.hash = '#/'; };
    g.appendChild(b);
    fs.forEach(function (f) {
      var p = el('button', 'cb-sw' + (route.sel === f.id ? ' sel' : ''));
      p.setAttribute('role', 'tab');
      p.title = f.nom + (restantMini(f) !== null ? ' : ' + T('cb.pct_left', { p: pct(restantMini(f)) }) : '');
      p.appendChild(icone(f, 21));
      p.appendChild(el('span', 'cb-sw-l', f.nom));
      var r = restantMini(f);
      if (r !== null) {
        var u = el('span', 'cb-sw-bar'); var i = el('span');
        i.style.width = Math.max(0, Math.min(100, r)) + '%'; i.style.background = couleur(f);
        u.appendChild(i); p.appendChild(u);
      }
      p.onclick = function () { location.hash = '#/f/' + encodeURIComponent(f.id); };
      g.appendChild(p);
    });
    // fondu de droite retiré en bout de défilement
    function fin() { g.classList.toggle('fin', g.scrollLeft + g.clientWidth >= g.scrollWidth - 4); }
    g.addEventListener('scroll', fin, { passive: true });
    // Mise en vue : au 1er chargement seulement, ou si l'onglet choisi est hors champ (le défilement de l'utilisateur est conservé).
    setTimeout(function () {
      var s = g.querySelector('.sel');
      if (s && mobile()) {
        if (scrollBandeau === null) g.scrollLeft = Math.max(0, s.offsetLeft - 8);
        else {
          g.scrollLeft = scrollBandeau;
          if (selVu === route.sel) { /* actualisation : on garde le défilement de l'utilisateur */ }
          else if (s.offsetLeft < g.scrollLeft) g.scrollLeft = Math.max(0, s.offsetLeft - 8);
          else if (s.offsetLeft + s.offsetWidth > g.scrollLeft + g.clientWidth) g.scrollLeft = s.offsetLeft + s.offsetWidth - g.clientWidth + 8;
        }
      }
      selVu = route.sel;
      fin();
    }, 0);
    return g;
  }

  // ── sections de l'Aperçu (menu) ──
  function resumeDepenses() {
    var d = vue && vue.depenses && vue.depenses[periode];
    return d;
  }
  function sectionDepenses() {
    var d = vue.depenses && vue.depenses['30j'];
    var s = el('div', 'cb-spend');
    if (!d) return s;
    var t = el('div', 'cb-spend-title');
    t.appendChild(el('span', 'cb-strong', T('cb.usage_spend')));
    t.appendChild(el('span', 'cb-note', ' · ' + T('cb.30d')));
    s.appendChild(t);
    s.appendChild(el('div', 'cb-total', eur(d.total_eur, true)));
    var a = d.abonnements;
    s.appendChild(el('p', 'cb-note cb-meta', T(a.avec_depense === 1 ? 'cb.subs_have_spend_1' : 'cb.subs_have_spend', { a: a.avec_depense, b: a.total })
      + ' · ' + T('cb.tokens_approx', { t: nombre(d.jetons) })));
    s.appendChild(el('p', 'cb-note cb-meta', T('cb.coverage') + ': ' + d.couverture.jours + ' / ' + d.couverture.sur + ' · ' + T('cb.metered')));
    s.appendChild(el('p', 'cb-note cb-meta', T('cb.priced') + ' ' + d.tarifes + ' · ' + T('cb.unpriced') + ' ' + d.non_tarifes + ' · ' +
      T('cb.unmetered') + ' ' + d.non_mesures + ' · ' + T('cb.estimated') + ' ' + d.estimes));
    return s;
  }

  function ligneMenu(glyphName, texte, raccourci, action, grise) {
    var b = el('button', 'cb-item' + (grise ? ' dim' : ''));
    b.type = 'button';
    var g = el('span', 'cb-item-ic'); if (glyphName) g.appendChild(glyphe(glyphName, 14));
    b.appendChild(g);
    b.appendChild(el('span', 'cb-item-t', texte));
    if (raccourci) b.appendChild(el('span', 'cb-item-k', raccourci));
    b.onclick = action;
    return b;
  }

  function snapshotTexte() {
    var d = vue.depenses['30j'];
    var l = ['Grignote — ' + T('cb.usage_spend') + ' · ' + T('cb.30d'), eur(d.total_eur, true),
      T('cb.subs_have_spend', { a: d.abonnements.avec_depense, b: d.abonnements.total }) + ' · ' + T('cb.tokens_approx', { t: nombre(d.jetons) })];
    d.par_fournisseur.forEach(function (p, i) { if (p.eur > 0) l.push('#' + (i + 1) + ' ' + p.nom + ' ' + eur(p.eur)); });
    return l.join('\n');
  }
  function partager(btn) {
    var txt = snapshotTexte();
    var ok = function () { toast(T('cb.share.ok')); };
    if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(txt).then(ok, function () { window.prompt('', txt); });
    else window.prompt('', txt);
  }
  function toast(t) {
    var e = el('div', 'cb-toast', t);
    document.body.appendChild(e);
    setTimeout(function () { e.remove(); }, 2200);
  }

  function pied() {
    var p = el('div', 'cb-foot');
    p.appendChild(ligneMenu('refresh', T('cb.refresh'), '⌘R', function () { charger(true); }, rafraichit));
    p.appendChild(ligneMenu('gear', T('cb.settings'), '⌘,', function () { location.hash = '#/parametres'; }));
    // Navigateur distant (grignote-navigateur) : où Fred se reconnecte aux consoles web.
    p.appendChild(ligneMenu('key', T('cb.reconnect_all'), null, function () { window.open('/connexion/', '_blank', 'noopener'); }));
    p.appendChild(ligneMenu('info', T('cb.about') + ' (v' + ((vue && vue.version_app) || '') + ')', null, apropos));
    // « Quit CodexBar » : une appli web ne se quitte pas, son équivalent est la fin de session.
    p.appendChild(ligneMenu('quit', T('auth.logout'), '⌘Q', function () { location.href = '/auth/logout'; }));
    return p;
  }
  // Remerciements : notre fork du projet dont le design est repris (la licence MIT l'exige, le texte ne change pas).
  function lienRemerciements() {
    var a = el('a', 'cb-link', T('cb.ack')); a.href = 'https://github.com/Fguarien/CodexBar';
    a.target = '_blank'; a.rel = 'noopener noreferrer';
    return a;
  }
  function apropos() {
    var d = document.getElementById('cb-apropos');
    if (!d) {
      d = el('dialog', 'cb-dialog'); d.id = 'cb-apropos';
      document.body.appendChild(d);
    }
    d.textContent = '';
    var im = el('img', 'cb-dialog-logo'); im.src = '/icon-512.png'; im.alt = ''; im.width = 64; im.height = 64;
    d.appendChild(im);
    d.appendChild(el('h2', null, 'Grignote'));
    d.appendChild(el('p', 'cb-note', T('cb.version', { v: (vue && vue.version_app) || '' })));
    d.appendChild(el('p', null, T('cb.about.text')));
    var pm = el('p', 'cb-note', T('cb.mit') + ' '); pm.appendChild(lienRemerciements()); d.appendChild(pm);
    var f = el('button', 'cb-btn', T('cb.close')); f.onclick = function () { d.close(); };
    d.appendChild(f);
    if (d.showModal) d.showModal(); else d.setAttribute('open', '');
  }

  function menu(fs) {
    var m = el('div', 'cb-menu');
    m.appendChild(commutateur(fs));
    m.appendChild(el('hr', 'cb-sep'));
    if (route.sel === 'overview') {
      m.appendChild(sectionDepenses());
      m.appendChild(el('hr', 'cb-sep'));
      m.appendChild(ligneMenu('share', T('cb.share'), null, partager));
      m.appendChild(el('hr', 'cb-sep'));
      // Lignes d'aperçu : trois fournisseurs, ceux qui ont des quotas d'abord, puis les plus dépensiers.
      var avecQuota = fs.filter(function (f) { return metriques(f).length; });
      var reste = fs.filter(function (f) { return avecQuota.indexOf(f) < 0; })
        .sort(function (a, b) { return (((b.conso || {})['30j'] || {}).eur || 0) - (((a.conso || {})['30j'] || {}).eur || 0); });
      avecQuota.concat(reste).slice(0, 3).forEach(function (f, i) {
        var c = carte(f, { ligne: true });
        c.tabIndex = 0;
        c.onclick = function () { location.hash = '#/f/' + encodeURIComponent(f.id); };
        c.onkeydown = function (e) { if (e.key === 'Enter') c.onclick(); };
        if (i) m.appendChild(el('hr', 'cb-sep'));
        m.appendChild(c);
      });
    } else {
      var f = fs.filter(function (x) { return x.id === route.sel; })[0];
      if (f) m.appendChild(carte(f, { cout: true }));
    }
    m.appendChild(el('hr', 'cb-sep'));
    m.appendChild(pied());
    return m;
  }

  // ── graphique d'histogrammes empilés (Daily estimated spend) ──
  function echelle(max) {
    if (max <= 0) return { top: 1, pas: 0.25 };
    var exp = Math.pow(10, Math.floor(Math.log10(max)));
    var f = max / exp;
    var pas = (f <= 1 ? 0.2 : f <= 2 ? 0.5 : f <= 5 ? 1 : 2) * exp;
    return { top: Math.ceil(max / pas) * pas, pas: pas };
  }
  function histogramme(jours, series, legende) {
    var W = mobile() ? 340 : 640, H = mobile() ? 210 : 230, ml = mobile() ? 44 : 52, mr = 8, mt = 8, mb = 28;
    var svg = sv('svg', { viewBox: '0 0 ' + W + ' ' + H, class: 'cb-chart', role: 'img', preserveAspectRatio: 'xMidYMid meet' });
    var max = 0;
    jours.forEach(function (j) { max = Math.max(max, j.total_eur); });
    var ec = echelle(max);
    var n = jours.length, pw = (W - ml - mr), bw = Math.max(3, pw / Math.max(n, 1) * 0.72);
    for (var y = 0; y <= ec.top + 1e-9; y += ec.pas) {
      var py = mt + (H - mt - mb) * (1 - y / ec.top);
      svg.appendChild(sv('line', { x1: ml, x2: W - mr, y1: py, y2: py, class: 'cb-grid' }));
      svg.appendChild(sv('text', { x: ml - 6, y: py + 4, 'text-anchor': 'end', class: 'cb-axis' }, eurCourt(y)));
    }
    var pasX = n > 14 ? 7 : (n > 7 ? 2 : 1);
    jours.forEach(function (j, i) {
      var cx = ml + pw * (i + 0.5) / n;
      if (i % pasX === (n - 1) % pasX) {
        svg.appendChild(sv('line', { x1: cx, x2: cx, y1: mt, y2: H - mb, class: 'cb-vgrid' }));
        svg.appendChild(sv('text', { x: cx, y: H - mb + 16, 'text-anchor': 'middle', class: 'cb-axis' },
          new Date(j.jour + 'T12:00:00Z').toLocaleDateString(loc(), { day: 'numeric', month: 'short', timeZone: 'UTC' })));
      }
      var cumul = 0;
      series.forEach(function (s) {
        var v = (j.par_fournisseur || {})[s.id] || 0;
        if (v <= 0) return;
        var h = (H - mt - mb) * v / ec.top, yy = mt + (H - mt - mb) * (1 - (cumul + v) / ec.top);
        var r = sv('rect', { x: cx - bw / 2, y: yy, width: bw, height: Math.max(h, 0.5), rx: 2, fill: s.couleur });
        r.appendChild(sv('title', {}, j.jour + ' · ' + s.nom + ' · ' + eur(v)));
        svg.appendChild(r);
        cumul += v;
      });
    });
    var c = el('div', 'cb-chartbox');
    // Valeur au toucher (et au clic) : pas de dépendance au survol ni aux info-bulles <title>.
    var lecture = el('p', 'cb-note cb-readout', T('cb.touch_hint'));
    var repere = sv('line', { class: 'cb-cursor', y1: mt, y2: H - mb, x1: -10, x2: -10 });
    svg.appendChild(repere);
    function montrer(ev) {
      var r = svg.getBoundingClientRect();
      if (!r.width || !n) return;
      var x = (ev.clientX - r.left) / r.width * W;
      var i = Math.max(0, Math.min(n - 1, Math.floor((x - ml) / pw * n)));
      var j = jours[i], cx = ml + pw * (i + 0.5) / n;
      repere.setAttribute('x1', cx); repere.setAttribute('x2', cx);
      lecture.textContent = new Date(j.jour + 'T12:00:00Z').toLocaleDateString(loc(), { day: 'numeric', month: 'short', timeZone: 'UTC' }) + ' · ' + eur(j.total_eur);
    }
    svg.style.touchAction = 'pan-y';
    svg.addEventListener('pointerdown', montrer);
    svg.addEventListener('pointermove', function (ev) { if (ev.pointerType === 'touch' || ev.buttons) montrer(ev); });
    c.appendChild(lecture);
    c.appendChild(svg);
    if (legende) {
      var lg = el('div', 'cb-legend');
      series.forEach(function (s) {
        var i = el('span', 'cb-lg'); var d = el('span', 'cb-dot'); d.style.background = s.couleur;
        i.appendChild(d); i.appendChild(document.createTextNode(s.nom)); lg.appendChild(i);
      });
      c.appendChild(lg);
    }
    return c;
  }
  function seriesCouleurs(liste) {
    var vus = {}, k = 0;
    return liste.map(function (p) {
      var c = p.couleur || COULEURS[p.id] || '#8e8e93';
      if (vus[c.toLowerCase()]) { do { c = PALETTE[k++ % PALETTE.length]; } while (vus[c.toLowerCase()] && k < 40); }
      vus[c.toLowerCase()] = 1;
      return { id: p.id, nom: p.nom, couleur: c };
    });
  }

  // ── tableau de bord (cartes arrondies à fond translucide) ──
  // Sur smartphone, le sous-détail (période, historique, modèles, clés, état) est dans une section dépliable.
  function carteDash(titre, repli) {
    if (repli && titre && mobile()) {
      var d = el('details', 'cb-dcard cb-fold');
      d.appendChild(el('summary', null, titre));
      return d;
    }
    var c = el('section', 'cb-dcard');
    if (titre) c.appendChild(el('h3', null, titre));
    return c;
  }
  function stat(l, v) {
    var s = el('div', 'cb-stat');
    s.appendChild(el('span', 'cb-note', l));
    s.appendChild(el('b', null, v));
    return s;
  }
  function rang(i, ic, nom, sous, valeur, muet) {
    var r = el('div', 'cb-rank');
    r.appendChild(el('span', 'cb-rk', i === null ? '' : '#' + (i + 1)));
    if (ic) r.appendChild(ic);
    var t = el('div', 'cb-rn');
    t.appendChild(el('span', null, nom));
    if (sous) t.appendChild(el('small', 'cb-note', sous));
    r.appendChild(t);
    r.appendChild(el('span', 'cb-rv' + (muet ? ' cb-note' : ''), valeur));
    return r;
  }
  function entete(titre, sous, avecPeriode) {
    var h = el('header', 'cb-dhead');
    var g = el('div');
    g.appendChild(el('h2', null, titre));
    if (sous) g.appendChild(el('p', 'cb-note', sous));
    h.appendChild(g);
    var ctl = el('div', 'cb-dctl');
    if (avecPeriode) {
      var seg = el('div', 'cb-seg'); seg.setAttribute('role', 'tablist');
      PERIODES_DASH.forEach(function (p) {
        var b = el('button', p === periode ? 'sel' : '', T('cb.' + (p === '7j' ? '7d' : '30d')));
        b.setAttribute('role', 'tab'); b.type = 'button';
        b.onclick = function () { periode = p; try { localStorage.setItem(CLE, p); } catch (e) {} rendre(); };
        seg.appendChild(b);
      });
      ctl.appendChild(seg);
    }
    var rf = el('button', 'cb-btn'); rf.type = 'button';
    rf.appendChild(glyphe('refresh', 14)); rf.appendChild(document.createTextNode(' ' + T('cb.refresh')));
    rf.disabled = rafraichit;
    rf.onclick = function () { charger(true); };
    ctl.appendChild(rf);
    h.appendChild(ctl);
    return h;
  }
  function tuilesJetons(det, masquerVides) {
    var g = el('div', 'cb-stats cb-stats2');
    [['cb.input', det && det.entree], ['cb.output', det && det.sortie], ['cb.cache_read', det && det.cache_lu],
      ['cb.cache_write', det && det.cache_ecrit], ['cb.reasoning', det && det.raisonnement]].forEach(function (x) {
      if (masquerVides && !x[1]) return;   // mobile : entrées vides masquées, comme CodexBar
      g.appendChild(stat(T(x[0]), x[1] ? nombre(x[1]) : '—'));
    });
    return g;
  }

  function dashboardOverview() {
    if (window.GrignoteUsage && vue && vue.usage && vue.usage.periodes) {
      return window.GrignoteUsage.rendre(vue, { rendre: rendre, refresh: function () { charger(true); }, rafraichit: function () { return rafraichit; } });
    }
    var d = resumeDepenses();
    var box = el('div', 'cb-dash');
    box.appendChild(entete(T('cb.usage_spend'), T('cb.dash.sub'), true));
    if (!d) return box;
    var ligne = el('div', 'cb-dtotal');
    ligne.appendChild(el('b', null, T('cb.cur')));
    ligne.appendChild(el('b', 'cb-big', eur(d.total_eur, true)));
    box.appendChild(ligne);
    var a = d.abonnements;
    box.appendChild(el('p', 'cb-note cb-dsub', T('cb.partial') + ' · ' + T(a.avec_depense === 1 ? 'cb.subs_have_spend_1' : 'cb.subs_have_spend', { a: a.avec_depense, b: a.total })
      + ' · ' + T('cb.coverage') + ': ' + d.couverture.jours + ' / ' + d.couverture.sur));

    var c1 = carteDash();
    var g = el('div', 'cb-stats');
    g.appendChild(stat(T('cb.est_spend'), eur(d.total_eur, true)));
    g.appendChild(stat(T('cb.tracked_tokens'), nombre(d.jetons)));
    g.appendChild(stat(T('cb.subscriptions'), String(a.total)));
    c1.appendChild(g);
    c1.appendChild(tuilesJetons(vue.depenses['30j'].jetons_detail));
    c1.appendChild(el('p', 'cb-note', T('cb.priced') + ' ' + d.tarifes + ' · ' + T('cb.unpriced') + ' ' + d.non_tarifes + ' · ' +
      T('cb.unmetered') + ' ' + d.non_mesures + ' · ' + T('cb.estimated') + ' ' + d.estimes));
    c1.appendChild(el('p', 'cb-note', T('cb.list_price')));
    box.appendChild(c1);

    var fs = {}; tous().forEach(function (f) { fs[f.id] = f; });
    var c2 = carteDash(T('cb.by_sub'));
    d.par_fournisseur.forEach(function (p, i) {
      var f = fs[p.id] || p;
      var r = rang(i, icone(f, 20), p.nom, null, p.tarification === 'non_mesure' && !(p.eur > 0) ? T('cb.spend_unavailable') : eur(p.eur), p.tarification === 'non_mesure' && !(p.eur > 0));
      r.classList.add('clic'); r.onclick = function () { location.hash = '#/f/' + encodeURIComponent(p.id); };
      c2.appendChild(r);
    });
    box.appendChild(c2);

    var d30 = vue.depenses['30j'];
    if (d30.par_modele && d30.par_modele.length) {
      var c3 = carteDash(T('cb.models'));
      c3.appendChild(el('p', 'cb-note cb-warnline', T('cb.models_30d')));
      d30.par_modele.slice(0, 12).forEach(function (m, i) {
        var f = fs[m.fournisseur_id] || { id: m.fournisseur_id };
        c3.appendChild(rang(i, icone(f, 20), m.modele, m.fournisseur, eur(m.eur)));
      });
      box.appendChild(c3);
    }
    var c4 = carteDash(T('cb.daily'));
    var actifs = d.par_fournisseur.filter(function (p) { return p.eur > 0; });
    var series = seriesCouleurs(actifs);
    c4.appendChild(histogramme(d.par_jour, series, true));
    box.appendChild(c4);
    var c5 = carteDash(T('cb.hourly'));
    c5.appendChild(el('p', 'cb-note', T('cb.hourly.absent')));
    box.appendChild(c5);
    return box;
  }

  function dashboardFournisseur(f) {
    var box = el('div', 'cb-dash');
    var c = f.conso || {};
    if (mobile()) {
      // Smartphone : le détail est dans la carte, en sections dépliables ; pas de 2e titre ni de 2e bloc de chiffres.
      box.className = 'cb-dash cb-dash-mob';
      var tj = tuilesJetons(f.jetons, true);
      if (tj.children.length) { var cj = carteDash(T('cb.tracked_tokens'), true); cj.appendChild(tj); box.appendChild(cj); }
    } else {
    box.appendChild(entete(f.nom, [f.compte, f.plan].filter(Boolean).join(' · '), false));
    var c1 = carteDash();
    var g = el('div', 'cb-stats');
    g.appendChild(stat(T('cb.today'), eur((c.aujourdhui || {}).eur)));
    g.appendChild(stat(T('cb.last30'), eur((c['30j'] || {}).eur)));
    g.appendChild(stat(T('cb.tracked_tokens'), nombre((f.jetons || {})['30j'])));
    c1.appendChild(g);
    c1.appendChild(tuilesJetons(f.jetons));
    box.appendChild(c1);
    }

    var c2 = carteDash(T('cb.per_period'), true);
    var tab = el(mobile() ? 'div' : 'table', mobile() ? 'cb-plist' : 'cb-table');
    var tr = el('tr'); ['', T('cb.consumption')].concat(f.facture ? [T('cb.invoiced')] : []).concat([T('cb.tracked_tokens'), T('cb.requests')]).forEach(function (x) { tr.appendChild(el('th', null, x)); });
    if (!mobile()) tab.appendChild(tr);
    [['aujourdhui', 'cb.today'], ['recent', 'cb.yesterday'], ['7j', 'cb.last7'], ['30j', 'cb.last30'], ['mois', 'cb.month']].forEach(function (p) {
      var x = c[p[0]]; if (!x) return;
      if (mobile()) {
        var it = el('div', 'cb-pitem');
        var hd = el('div', 'cb-phead'); hd.appendChild(el('span', null, T(p[1]))); hd.appendChild(el('b', 'cb-mono', eur(x.eur))); it.appendChild(hd);
        var det2 = [];
        if (f.facture && f.facture[p[0]] !== undefined) det2.push(T('cb.invoiced') + ' ' + eur(f.facture[p[0]]));
        if (x.jetons) det2.push(nombre(x.jetons) + ' ' + T('cb.tracked_tokens').toLowerCase());
        if (x.requetes) det2.push(nombre(x.requetes) + ' ' + T('cb.requests'));
        if (det2.length) it.appendChild(el('div', 'cb-note cb-mono', det2.join(' · ')));
        tab.appendChild(it);
        return;
      }
      var r = el('tr'); r.appendChild(el('td', null, T(p[1])));
      r.appendChild(el('td', 'n', eur(x.eur)));
      if (f.facture) r.appendChild(el('td', 'n', f.facture[p[0]] !== undefined ? eur(f.facture[p[0]]) : '—'));
      r.appendChild(el('td', 'n', nombre(x.jetons))); r.appendChild(el('td', 'n', nombre(x.requetes)));
      tab.appendChild(r);
    });
    c2.appendChild(tab);
    box.appendChild(c2);

    if (f.serie && f.serie.some(function (x) { return x.eur > 0; })) {
      var c3 = carteDash(T('cb.daily'), true);
      var s = [{ id: f.id, nom: f.nom, couleur: couleur(f) }];
      var jours = f.serie.map(function (x) { var o = {}; o[f.id] = x.eur; return { jour: x.jour, total_eur: x.eur, par_fournisseur: o }; });
      c3.appendChild(histogramme(jours, s, false));
      box.appendChild(c3);
    }
    if (f.modeles && f.modeles.length) {
      var c4 = carteDash(T('cb.models'), true);
      c4.appendChild(el('p', 'cb-note cb-warnline', T('cb.models_30d')));
      f.modeles.slice(0, 15).forEach(function (m, i) {
        var sous = nombre((m.jetons_entree || 0) + (m.jetons_sortie || 0)) + ' ' + T('cb.tracked_tokens').toLowerCase() + ' · ' + nombre(m.requetes) + ' ' + T('cb.requests') +
          (m.echecs ? ' · ' + m.echecs + ' ' + T('cb.failures') : '');
        c4.appendChild(rang(i, icone(f, 20), m.modele, sous, eur(m.eur)));
      });
      box.appendChild(c4);
    }
    if (f.cles && f.cles.length) {
      var c5 = carteDash(T('cb.keys'), true);
      f.cles.forEach(function (k, i) {
        c5.appendChild(rang(i, null, k.nom || k.etiquette, k.etiquette + (k.desactivee ? ' · off' : '') + (k.limite ? ' · ' + T('cb.remaining_of', { r: '$' + (k.restant === null || k.restant === undefined ? '—' : k.restant) }) : ''),
          '$' + (k.usd_mois || 0).toFixed(2)));
      });
      box.appendChild(c5);
    }
    var c6 = carteDash(T('cb.status'), true);
    var rows = [[T('cb.account'), f.compte], [T('cb.plan'), f.plan], [T('cb.source'), (f.codexbar || {}).source || (f.etat || {}).source],
      [T('cb.error'), erreurLisible(f.erreur)], [T('cb.error_raw'), f.erreur && erreurLisible(f.erreur) !== sansCB(f.erreur) ? sansCB(f.erreur) : null], [T('cb.status'), (f.codexbar || {}).statut ? JSON.stringify(f.codexbar.statut) : null]].filter(function (r) { return r[1]; });
    if (!rows.length) c6.appendChild(el('p', 'cb-note', T('cb.no_data')));
    rows.forEach(function (r) { c6.appendChild(rang(null, null, r[0], null, String(r[1]), true)); });
    box.appendChild(c6);
    return box;
  }

  // ── rendu ──
  function rendre() {
    var racine = document.getElementById('app');
    var ancien = racine.querySelector('.cb-switch');
    if (ancien) scrollBandeau = ancien.scrollLeft;
    racine.textContent = '';
    if (route.vue === 'parametres') {
      var m = el('main', 'cb-settings-wrap'); racine.appendChild(m);
      if (window.GrignoteParametres) window.GrignoteParametres.rendre(m, vue, route.pane);
      return;
    }
    if (!vue) { racine.appendChild(el('p', 'cb-note cb-center', T('cb.loading'))); return; }
    var fs = tous();
    var age = (Date.now() - new Date(vue.maj).getTime()) / 3600000;
    if (age > 2) racine.appendChild(el('p', 'cb-stale', T('cb.stale', { h: age.toFixed(1) })));
    if (!fs.length) { racine.appendChild(el('p', 'cb-note cb-center', T('cb.none'))); return; }
    var grille = el('main', 'cb-window');
    grille.appendChild(menu(fs));
    var f = route.sel === 'overview' ? null : fs.filter(function (x) { return x.id === route.sel; })[0];
    if (route.sel !== 'overview' && !f) { location.hash = '#/'; return; }
    var det = el('div', 'cb-detail');
    var dash = f ? dashboardFournisseur(f) : dashboardOverview();
    var pied0 = grille.querySelector('.cb-foot');
    if (f && mobile() && pied0) {
      var avant = pied0.previousElementSibling && pied0.previousElementSibling.tagName === 'HR' ? pied0.previousElementSibling : pied0;
      avant.parentNode.insertBefore(dash, avant);
    } else det.appendChild(dash);
    var note = el('footer', 'cb-footnote');
    note.appendChild(el('p', null, T('cb.updated', { t: new Date(vue.maj).toLocaleString(loc(), { timeZone: 'Europe/Brussels', day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' }) })));
    if (vue.taux) note.appendChild(el('p', null, T('cb.rate', { d: vue.taux.date, t: vue.taux.usd_par_eur })));
    note.appendChild(el('p', null, T('cb.note')));
    var pm = el('p', null, T('cb.mit') + ' '); pm.appendChild(lienRemerciements()); note.appendChild(pm);
    det.appendChild(note);
    grille.appendChild(det);
    racine.appendChild(grille);
    var nouveau = grille.querySelector('.cb-switch');
    if (nouveau && scrollBandeau !== null) nouveau.scrollLeft = scrollBandeau;   // restauré avant la peinture
  }

  function lireRoute() {
    var h = location.hash || '#/';
    var m;
    if (h.indexOf('#/parametres') === 0) { route = { vue: 'app', sel: 'overview' }; route.vue = 'parametres'; route.pane = (h.split('/')[2] || '') || null; }
    else if ((m = h.match(/^#\/f\/(.+)$/))) route = { vue: 'app', sel: decodeURIComponent(m[1]) };
    else route = { vue: 'app', sel: 'overview' };
  }
  function surRoute() { lireRoute(); rendre(); window.scrollTo(0, 0); if (window.requestAnimationFrame) requestAnimationFrame(function () { window.scrollTo(0, 0); }); }

  function charger(manuel) {
    if (manuel && rafraichit) return Promise.resolve();
    var debut = Date.now();
    if (manuel) { rafraichit = true; rendre(); }
    return fetch('/api/vue', { credentials: 'same-origin', cache: 'no-store' })
      .then(function (r) { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
      .then(function (v) {
        // Le grisé reste visible au moins 600 ms : une actualisation locale est instantanée.
        var reste = manuel ? Math.max(0, 600 - (Date.now() - debut)) : 0;
        return new Promise(function (ok) { setTimeout(ok, reste); }).then(function () { return v; });
      })
      .then(function (v) {
        vue = v; rafraichit = false;
        if (route.vue === 'parametres' && window.GrignoteParametres && window.GrignoteParametres.enEdition()) return;
        rendre();
      })
      .catch(function (e) {
        rafraichit = false;
        var r = document.getElementById('app'); r.textContent = '';
        r.appendChild(el('p', 'cb-err cb-center', T('cb.err', { e: e.message })));
      });
  }

  // Tirer pour rafraîchir (smartphone) : depuis le haut de page, 90 px vers le bas.
  (function () {
    var y0 = null, dy = 0;
    document.addEventListener('touchstart', function (e) { y0 = (mobile() && window.scrollY <= 0 && e.touches.length === 1) ? e.touches[0].clientY : null; dy = 0; }, { passive: true });
    document.addEventListener('touchmove', function (e) { if (y0 !== null) dy = e.touches[0].clientY - y0; }, { passive: true });
    document.addEventListener('touchend', function () { if (y0 !== null && dy > 90 && window.scrollY <= 0) charger(true); y0 = null; dy = 0; });
  })();

  document.addEventListener('keydown', function (e) {
    var t = e.target && e.target.tagName;
    if (t === 'INPUT' || t === 'SELECT' || t === 'TEXTAREA' || e.altKey) return;
    if (e.key === ',' && (e.metaKey || e.ctrlKey || !e.shiftKey)) { e.preventDefault(); location.hash = '#/parametres'; }
    else if ((e.key === 'r' || e.key === 'R') && !e.metaKey && !e.ctrlKey) { e.preventDefault(); charger(true); }
  });

  window.Grignote = { stat: stat, rang: rang, tuilesJetons: tuilesJetons, lienRemerciements: lienRemerciements, erreurLisible: erreurLisible, sansCB: sansCB, mobile: mobile, el: el, eur: eur, nombre: nombre, langue: langue, T: T, icone: icone, glyphe: glyphe, couleur: couleur,
    recharger: charger, tous: tous };
  window.addEventListener('hashchange', surRoute);
  if (window.onLang) window.onLang(function () { rendre(); });
  lireRoute();
  rendre();
  charger();
  setInterval(function () { charger(); }, 5 * 60 * 1000);
})();
