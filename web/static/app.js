/* Grignote — rendu de /api/vue (produit par the collector vue). Aucune donnée en dur. */
(function () {
  'use strict';
  var T = function (k, v) { return (window.staT || function (x) { return x; })(k, v); };
  var PERIODES = ['recent', '7j', '30j', 'mois', 'aujourdhui'];
  var CLE = 'grignote:periode';
  var periode = (function () { try { return localStorage.getItem(CLE) || '7j'; } catch (e) { return '7j'; } })();
  if (PERIODES.indexOf(periode) < 0) periode = '7j';
  var vue = null;
  var onglet = 'tableau';   // 'tableau' | 'parametres', porté par le hash (#/parametres, #/f/<id>)

  function el(tag, cls, txt) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (txt !== undefined && txt !== null) e.textContent = txt;
    return e;
  }
  function langue() { return (document.documentElement.lang || 'fr').slice(0, 2); }
  function eur(v) {
    if (v === null || v === undefined || isNaN(v)) return '—';
    return new Intl.NumberFormat(langue() === 'fr' ? 'fr-BE' : 'en-GB',
      { style: 'currency', currency: 'EUR', minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(v);
  }
  function nombre(v) {
    return new Intl.NumberFormat(langue() === 'fr' ? 'fr-BE' : 'en-GB',
      { notation: v >= 100000 ? 'compact' : 'standard', maximumFractionDigits: 1 }).format(v || 0);
  }
  function quand(iso) {
    if (!iso) return '';
    var d = new Date(iso);
    return d.toLocaleString(langue() === 'fr' ? 'fr-BE' : 'en-GB',
      { timeZone: 'Europe/Brussels', day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' });
  }

  function onglets() {
    var nav = document.getElementById('periodes');
    nav.textContent = '';
    PERIODES.forEach(function (p) {
      var b = el('button', 'g-onglet' + (p === periode ? ' actif' : ''), T('p.' + p));
      b.setAttribute('role', 'tab');
      b.setAttribute('aria-selected', p === periode ? 'true' : 'false');
      if (vue && vue.periodes && vue.periodes[p]) {
        var pr = vue.periodes[p];
        b.title = pr.debut === pr.fin ? pr.debut : pr.debut + ' → ' + pr.fin;
      }
      b.onclick = function () {
        periode = p;
        try { localStorage.setItem(CLE, p); } catch (e) { /* stockage indisponible */ }
        rendre();
      };
      nav.appendChild(b);
    });
  }

  function barre(utilise, limite) {
    var b = el('div', 'g-barre');
    var pct = limite > 0 ? Math.max(0, Math.min(100, utilise / limite * 100)) : 0;
    var r = el('span', pct >= 90 ? 'crit' : pct >= 75 ? 'alerte' : '');
    r.style.width = pct.toFixed(1) + '%';
    b.appendChild(r);
    b.setAttribute('role', 'meter');
    b.setAttribute('aria-valuenow', pct.toFixed(0));
    b.setAttribute('aria-valuemin', '0');
    b.setAttribute('aria-valuemax', '100');
    return b;
  }

  function courbe(serie) {
    var ns = 'http://www.w3.org/2000/svg';
    var svg = document.createElementNS(ns, 'svg');
    svg.setAttribute('viewBox', '0 0 120 28');
    svg.setAttribute('class', 'g-courbe');
    svg.setAttribute('aria-label', T('c.30j'));
    var max = Math.max.apply(null, serie.map(function (x) { return x.eur; }).concat([0.0001]));
    var w = 120 / serie.length;
    serie.forEach(function (x, i) {
      var h = Math.max(x.eur > 0 ? 1.5 : 0, x.eur / max * 26);
      var r = document.createElementNS(ns, 'rect');
      r.setAttribute('x', (i * w + 0.4).toFixed(2));
      r.setAttribute('y', (28 - h).toFixed(2));
      r.setAttribute('width', Math.max(0.6, w - 0.8).toFixed(2));
      r.setAttribute('height', h.toFixed(2));
      var t = document.createElementNS(ns, 'title');
      t.textContent = x.jour + ' · ' + eur(x.eur);
      r.appendChild(t);
      svg.appendChild(r);
    });
    return svg;
  }

  function carte(f) {
    var c = el('article', 'g-carte g-cliquable' + (f.erreur ? ' en-erreur' : ''));
    c.tabIndex = 0;
    c.setAttribute('role', 'button');
    c.setAttribute('aria-label', f.nom + ' — ' + T('fiche.ouvrir'));
    c.onclick = function () { location.hash = '#/f/' + encodeURIComponent(f.id); };
    c.onkeydown = function (ev) { if (ev.key === 'Enter' || ev.key === ' ') { ev.preventDefault(); c.onclick(); } };
    var tete = el('header', 'g-carte-tete');
    var img = el('img');
    if (f.icone) { img.src = '/' + f.icone; img.alt = ''; img.width = 28; img.height = 28; img.loading = 'lazy'; tete.appendChild(img); }
    else tete.appendChild(el('span', 'g-pastille', (f.nom || '?').slice(0, 1).toUpperCase()));
    var nom = el('div', 'g-nom');
    nom.appendChild(el('strong', null, f.nom));
    if (f.plan) nom.appendChild(el('small', null, f.plan));
    tete.appendChild(nom);
    c.appendChild(tete);

    var p = (f.conso || {})[periode] || {};
    var bloc = el('div', 'g-montant');
    bloc.appendChild(el('span', 'g-gros', eur(p.eur)));
    var det = [];
    if (p.requetes) det.push(nombre(p.requetes) + ' ' + T('c.req'));
    if (p.jetons) det.push(nombre(p.jetons) + ' ' + T('c.jetons'));
    bloc.appendChild(el('small', 'g-muet', det.length ? det.join(' · ') : (p.eur ? '' : T('c.vide'))));
    c.appendChild(bloc);

    if (f.facture && f.facture[periode] !== undefined) {
      c.appendChild(el('p', 'g-facture', T('c.facture') + ' : ' + eur(f.facture[periode])));
    }

    // Utilisé / restant / limite sur la même ligne (demande de Fred, 2026-12-03).
    var e = f.etat;
    if (e && e.limite !== null && e.limite !== undefined) {
      var u = el('div', 'g-etat');
      u.appendChild(el('div', 'g-etat-lib', e.libelle || ''));
      u.appendChild(barre(e.utilise, e.limite));
      var l = el('div', 'g-triplet');
      // Dépassement en rouge (Fred, 2026-12-03) : la limite reste affichée telle
      // quelle, le restant devient « Dépassement » et passe en rouge.
      var depasse = e.limite > 0 && e.utilise > e.limite;
      if (depasse) u.classList.add('depasse');
      [['c.utilise', e.utilise], depasse ? ['c.depasse', e.utilise - e.limite] : ['c.restant', e.restant],
       ['c.limite', e.limite]].forEach(function (x) {
        var s = el('span', x[0] === 'c.depasse' ? 'g-rouge' : null);
        s.appendChild(el('small', null, T(x[0])));
        s.appendChild(el('b', null, (x[0] === 'c.depasse' ? '+' : '') + eur(x[1])));
        l.appendChild(s);
      });
      u.appendChild(l);
      // Plafond mensuel : rythme projeté à la fin du mois, en rouge s'il dépasse la limite.
      if (/mois|month/i.test(e.libelle || '') && e.limite > 0) {
        var j = new Date(), jour = j.getDate();
        var nb = new Date(j.getFullYear(), j.getMonth() + 1, 0).getDate();
        var proj = e.utilise / jour * nb;
        var p = el('p', 'g-projection' + (proj > e.limite ? ' g-rouge' : ''),
          T('c.rythme') + ' : ' + eur(proj) + ' (' + Math.round(proj / e.limite * 100) + ' %)');
        u.appendChild(p);
      }
      c.appendChild(u);
    } else if (e && e.libelle) {
      c.appendChild(el('p', 'g-muet g-etat-lib', e.libelle));
    }

    (f.fenetres || []).forEach(function (w) {
      if (w.utilise_pct === null || w.utilise_pct === undefined) return;
      var d = el('div', 'g-fenetre');
      var lib = el('div', 'g-etat-lib');
      lib.appendChild(el('span', null, w.libelle || ''));
      var droite = Math.round(w.utilise_pct) + ' % ' + T('c.utilise').toLowerCase() + ' · ' +
        Math.round(w.restant_pct) + ' % ' + T('c.restant').toLowerCase();
      lib.appendChild(el('span', 'g-muet', droite));
      d.appendChild(lib);
      d.appendChild(barre(w.utilise_pct, 100));
      if (w.remise) d.appendChild(el('small', 'g-muet', T('c.reset') + ' ' + quand(w.remise)));
      c.appendChild(d);
    });

    if (f.serie && f.serie.some(function (x) { return x.eur > 0; })) c.appendChild(courbe(f.serie));
    if (f.erreur) c.appendChild(el('p', 'g-erreur', f.erreur));
    if (f.en_attente) c.appendChild(el('p', 'g-muet', T('c.attente')));
    return c;
  }

  function nomCat(cat) {
    var n = langue() === 'fr' ? cat.nom_fr : cat.nom_en;
    return n || cat.nom_fr || cat.nom_en || cat.id;
  }
  function descCat(cat) { return (langue() === 'fr' ? cat.desc_fr : cat.desc_en) || ''; }

  function vues() {
    var nav = document.getElementById('vues');
    nav.textContent = '';
    [['tableau', '#/'], ['parametres', '#/parametres']].forEach(function (v) {
      var a = el('a', 'g-vue' + (v[0] === onglet ? ' actif' : ''), T('vue.' + v[0]));
      a.href = v[1];
      if (v[0] === onglet) a.setAttribute('aria-current', 'page');
      nav.appendChild(a);
    });
    document.getElementById('periodes').hidden = onglet !== 'tableau';
  }

  function rendre() {
    vues();
    onglets();
    var m = document.getElementById('contenu');
    m.textContent = '';
    if (onglet === 'parametres') {
      if (window.GrignoteParametres) window.GrignoteParametres.rendre(m, vue);
      return;
    }
    if (!vue) return;
    var age = (Date.now() - new Date(vue.maj).getTime()) / 3600000;
    if (age > 2) m.appendChild(el('p', 'g-bandeau', T('perime', { h: age.toFixed(1) })));
    var vides = vue.categories.every(function (c) { return !c.fournisseurs.length; });
    if (vides) m.appendChild(el('p', 'g-muet', T('c.aucun')));
    vue.categories.forEach(function (cat) {
      if (!cat.fournisseurs.length) return;
      var sec = el('section', 'g-cat');
      var h = el('header', 'g-cat-tete');
      var t = el('div');
      t.appendChild(el('h2', null, nomCat(cat)));
      t.appendChild(el('small', 'g-muet', descCat(cat)));
      h.appendChild(t);
      var total = cat.fournisseurs.reduce(function (a, f) { return a + (((f.conso || {})[periode] || {}).eur || 0); }, 0);
      h.appendChild(el('span', 'g-total', eur(total)));
      sec.appendChild(h);
      var grille = el('div', 'g-grille');
      cat.fournisseurs.forEach(function (f) { grille.appendChild(carte(f)); });
      sec.appendChild(grille);
      m.appendChild(sec);
    });
    var pied = el('footer', 'g-note');
    pied.appendChild(el('p', null, T('maj', { t: quand(vue.maj) })));
    if (vue.taux) pied.appendChild(el('p', null, T('taux', { d: vue.taux.date, t: vue.taux.usd_par_eur })));
    pied.appendChild(el('p', null, T('note.vues')));
    m.appendChild(pied);
  }

  // Routage par le hash : #/ tableau · #/parametres · #/f/<id> fiche d'un compte (sur le tableau).
  function route() {
    var h = location.hash || '#/';
    onglet = h.indexOf('#/parametres') === 0 ? 'parametres' : 'tableau';
    rendre();
    var m = h.match(/^#\/f\/(.+)$/);
    if (m && window.GrignoteFiche && vue) window.GrignoteFiche.ouvrir(decodeURIComponent(m[1]), vue);
    else if (window.GrignoteFiche) window.GrignoteFiche.fermer(true);
  }

  function charger() {
    fetch('/api/vue', { credentials: 'same-origin', cache: 'no-store' })
      .then(function (r) { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
      .then(function (v) { vue = v; if (onglet === 'parametres' && window.GrignoteParametres && window.GrignoteParametres.enEdition()) return; route(); })
      .catch(function (e) {
        var m = document.getElementById('contenu');
        m.textContent = '';
        m.appendChild(el('p', 'g-erreur', T('erreur', { e: e.message })));
      });
  }

  window.Grignote = { el: el, eur: eur, nombre: nombre, quand: quand, langue: langue, barre: barre, T: T, nomCat: nomCat,
    recharger: charger, periodes: function () { return PERIODES; }, periode: function () { return periode; } };
  window.addEventListener('hashchange', route);
  if (window.onLang) window.onLang(function () { route(); });
  charger();
  setInterval(charger, 5 * 60 * 1000);
})();
