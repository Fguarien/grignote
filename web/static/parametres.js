/* Grignote — onglet Paramètres : comptes (ajouter, masquer, supprimer, renommer, ranger), séparations
 * (catégories nommées et ordonnées), durée de conservation, alertes. Lit et écrit /api/parametres
 * (session OIDC obligatoire côté serveur). JAMAIS de champ de clé d'API : un compte qui en exige une
 * affiche la commande `set-secret` à lancer (the secret store). Aucun innerHTML : tout passe par textContent. */
(function () {
  'use strict';
  var G = function () { return window.Grignote; };
  function T(k, v) { return G().T(k, v); }
  function el(t, c, x) { return G().el(t, c, x); }

  var etat = null;        // { doc, catalogue, avertissement, periodes } — copie de travail
  var sale = false;       // modifications non enregistrées
  var racine = null;
  var message = null;     // { ok: bool, texte }
  var pane = 'general';   // volet de la barre latérale
  var ecranListe = true;       // smartphone : liste des volets (true) ou écran de détail (false)
  var filtre = null;      // id d'un compte : volet Fournisseurs réduit à ce compte

  var catCB = null;       // catalogue des fournisseurs de CodexBar (static/catalogue-codexbar.json), chargé à la demande
  function chargerCatalogueCB() {
    if (catCB !== null) return;
    catCB = [];
    fetch('/static/catalogue-codexbar.json', { credentials: 'same-origin' }).then(function (r) { return r.ok ? r.json() : []; })
      .then(function (l) { catCB = l; dessiner(); }).catch(function () {});
  }
  var MODES = { api: 'p.cb.mode.api', web: 'p.cb.mode.web', cli: 'p.cb.mode.cli', oauth: 'p.cb.mode.oauth', local: 'p.cb.mode.local' };

  function copie(x) { return JSON.parse(JSON.stringify(x)); }
  function slug(s) {
    return String(s).toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 28) || 'x';
  }
  function marquer() { sale = true; var b = document.getElementById('p-enreg'); if (b) b.disabled = false; var r = document.getElementById('p-reset'); if (r) r.disabled = false; }

  function charger() {
    return fetch('/api/parametres', { credentials: 'same-origin', cache: 'no-store' })
      .then(function (r) { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
      .then(function (d) {
        etat = { doc: d.parametres, catalogue: d.catalogue.map(function (c) {
          return Object.assign({}, c, { _nom: c.nom || '', _cat: c.categorie || '', _masque: !!c.masque, _supprime: !!c.supprime });
        }), avertissement: d.avertissement, periodes: d.periodes };
        sale = false;
      });
  }

  // Document à envoyer : on ne garde un compte du relevé que s'il porte un réglage.
  function document_() {
    var d = copie(etat.doc);
    d.comptes = [];
    etat.catalogue.forEach(function (c) {
      if (c._retire) return;
      var surcharge = c._nom || c._masque || c._supprime || (c._cat && c._cat !== c.categorie_origine);
      if (!c.personnalise && !surcharge) return;
      d.comptes.push({ id: c.id, nom: c._nom || null, categorie: c._cat || null, masque: c._masque, supprime: c._supprime,
        personnalise: !!c.personnalise, codexbar: c.codexbar || null, famille: c.famille || null });
    });
    return d;
  }

  function enregistrer() {
    var b = document.getElementById('p-enreg');
    b.disabled = true;
    fetch('/api/parametres', { method: 'PUT', credentials: 'same-origin', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(document_()) })
      .then(function (r) { return r.json().then(function (j) { return { s: r.status, j: j }; }); })
      .then(function (r) {
        if (r.s !== 200) {
          message = { ok: false, texte: (r.s === 409 ? T('p.conflit') : r.s === 401 ? T('p.session') : (r.j.error || 'HTTP ' + r.s)) };
          if (r.s === 409) { return charger().then(function () { message = { ok: false, texte: T('p.conflit') }; dessiner(); }); }
          b.disabled = false;
        } else {
          message = { ok: true, texte: T('p.enregistre') };
          return charger().then(function () { G().recharger(); });
        }
      })
      .catch(function (e) { message = { ok: false, texte: e.message }; b.disabled = false; })
      .then(dessiner);
  }

  // ─── blocs ───

  function champ(type, valeur, ph, onchange, etiquette) {
    var i = el('input', 'g-p-champ');
    i.type = type; i.value = valeur === null || valeur === undefined ? '' : valeur;
    if (ph) i.placeholder = ph;
    if (etiquette) i.setAttribute('aria-label', etiquette);
    i.oninput = function () { onchange(i.value); marquer(); };
    return i;
  }

  function selection(options, valeur, onchange, etiquette) {
    var s = el('select', 'g-p-champ');
    if (etiquette) s.setAttribute('aria-label', etiquette);
    options.forEach(function (o) { var op = el('option', null, o[1]); op.value = o[0]; if (o[0] === valeur) op.selected = true; s.appendChild(op); });
    s.onchange = function () { onchange(s.value); marquer(); };
    return s;
  }

  function section(titre, aide) {
    var s = el('section', 'g-p-sec');
    s.appendChild(el('h2', null, titre));
    if (aide) s.appendChild(el('p', 'g-muet', aide));
    return s;
  }

  function nomSep(c) { return G().langue() === 'fr' ? c.nom_fr : c.nom_en; }

  function lienNote(n) {
    var q = el('p', 'g-muet'); var a = el('a', null, n.texte); a.href = n.lien; a.target = '_blank'; a.rel = 'noopener'; q.appendChild(a); return q;
  }

  // Ce qu'il faut faire pour qu'un fournisseur de CodexBar remonte, d'après son mode d'authentification.
  function consigneCB(f) {
    var notes = [], commandes = [];
    if (f.modes.indexOf('api') >= 0) {
      if (f.variables.length) f.variables.forEach(function (v) { commandes.push('printf \'%s\' "$VALEUR" | set-secret collector-host/grignote ' + v + ' --maintenant'); });
      else notes.push({ texte: T('p.cb.var.inconnue') });
    }
    if (f.modes.indexOf('web') >= 0) notes.push({ texte: T('p.cb.connexion'), lien: '/connexion/' });
    if (f.modes.some(function (m) { return m === 'cli' || m === 'oauth' || m === 'local'; })) notes.push({ texte: T('p.cb.relais') });
    if (!f.modes.length) notes.push({ texte: T('p.cb.mode.inconnu') });
    notes.push({ texte: f.active ? T('p.cb.active') : T('p.cb.activation') + ' ' + f.activation });
    return { requise: commandes.length > 0, commandes: commandes, notes: notes };
  }

  function panneauCB(f, dejaLa) {
    var d = el('div', 'g-p-cb');
    var t = el('div', 'g-p-cb-tete');
    if (f.icone) { var im = el('img'); im.src = '/icons/' + f.id + '.svg'; im.alt = ''; im.width = 22; im.height = 22; t.appendChild(im); }
    t.appendChild(el('strong', null, f.nom));
    t.appendChild(el('small', 'g-muet', f.id));
    d.appendChild(t);
    var m = el('p', 'g-p-modes');
    (f.modes.length ? f.modes : []).forEach(function (x) { m.appendChild(el('span', 'g-p-mode', T(MODES[x]))); });
    if (!f.modes.length) m.appendChild(el('span', 'g-p-mode', T('p.cb.mode.inconnu')));
    d.appendChild(m);
    if (f.aide) d.appendChild(el('p', 'g-muet', f.aide));
    if (f.doc) d.appendChild(el('p', 'g-muet', f.doc));
    if (dejaLa) d.appendChild(el('p', 'g-erreur', T('p.cb.deja')));
    var c = consigneCB(f);
    c.commandes.forEach(function (cmd) { d.appendChild(el('code', 'g-p-code', cmd)); });
    c.notes.forEach(function (n) { d.appendChild(n.lien ? lienNote(n) : el('p', 'g-muet', n.texte)); });
    return d;
  }

  function consigne(c) {
    var d = el('details', 'g-p-cle');
    d.appendChild(el('summary', null, c.cle.requise ? T('p.cle.requise') : T('p.cle.aucune')));
    (c.cle.notes || []).forEach(function (n) { d.appendChild(n.lien ? lienNote(n) : el('p', 'g-muet', n.texte)); });
    if (c.cle.requise) {
      d.appendChild(el('p', 'g-muet', T('p.cle.aide')));
      c.cle.commandes.forEach(function (cmd) { d.appendChild(el('code', 'g-p-code', cmd)); });
    }
    return d;
  }

  function blocComptes() {
    var s = section(T('p.comptes'), T('p.comptes.aide'));
    var vus = etat.catalogue.filter(function (c) { return !c._retire && (!filtre || c.id === filtre); });
    var tab = el('div', 'g-p-liste');
    vus.forEach(function (c) {
      var l = el('div', 'g-p-compte' + (c._supprime ? ' supprime' : '') + (c._masque ? ' masque' : ''));
      var tete = el('div', 'g-p-compte-tete');
      if (c.icone) { var im = el('img'); im.src = '/' + c.icone; im.alt = ''; im.width = 24; im.height = 24; tete.appendChild(im); }
      else tete.appendChild(el('span', 'g-pastille', (c._nom || c.id).slice(0, 1).toUpperCase()));
      var nom = el('div', 'g-p-nom');
      nom.appendChild(champ('text', c._nom, c.nom_releve || c.id, function (v) { c._nom = v; }, T('p.nom')));
      nom.appendChild(el('small', 'g-muet', c.id + (c.personnalise ? ' · ' + T('p.ajoute') : '') +
        (c.codexbar ? ' · CodexBar ' + c.codexbar : '') + (c.famille ? ' · LiteLLM ' + c.famille : '')));
      tete.appendChild(nom);
      l.appendChild(tete);

      var ctl = el('div', 'g-p-ctl');
      ctl.appendChild(selection(etat.doc.categories.map(function (k) { return [k.id, nomSep(k)]; }).concat([['', T('p.aucune.sep')]]),
        c._cat, function (v) { c._cat = v; }, T('p.separation')));
      var lm = el('label', 'g-p-case');
      var cm = el('input'); cm.type = 'checkbox'; cm.checked = c._masque; cm.disabled = c._supprime;
      cm.onchange = function () { c._masque = cm.checked; marquer(); dessiner(); };
      lm.appendChild(cm); lm.appendChild(el('span', null, T('p.masquer')));
      ctl.appendChild(lm);
      var sup = el('button', 'btn btn--quiet g-p-btn', c._supprime ? T('p.restaurer') : T('p.supprimer'));
      sup.type = 'button';
      sup.onclick = function () {
        if (c.personnalise && !c._supprime) { c._retire = true; }
        else c._supprime = !c._supprime;
        marquer(); dessiner();
      };
      ctl.appendChild(sup);
      l.appendChild(ctl);
      if (c.erreur) l.appendChild(el('small', 'g-erreur', c.erreur));
      l.appendChild(consigne(c));
      tab.appendChild(l);
    });
    s.appendChild(tab);

    if (filtre) return s;
    // Ajout d'un compte : un fournisseur de CodexBar (même liste, mêmes noms) ou « Custom ». Pas de clé ici.
    chargerCatalogueCB();
    var f = el('form', 'g-p-ajout');
    f.appendChild(el('h3', null, T('p.ajouter')));
    var choix = el('select', 'g-p-champ');
    choix.setAttribute('aria-label', T('p.cb.fournisseur'));
    var o0 = el('option', null, T('p.cb.custom')); o0.value = ''; choix.appendChild(o0);
    (catCB || []).forEach(function (x) { var o = el('option', null, x.nom + ' (' + x.id + ')'); o.value = x.id; choix.appendChild(o); });
    var info = el('div', 'g-p-cb-info');
    var nom = champ('text', '', T('p.nom.ph'), function () {}, T('p.nom'));
    var src = selection([['codexbar', T('p.src.codexbar')], ['famille', T('p.src.famille')]], 'codexbar', function () {}, T('p.src'));
    var ident = champ('text', '', T('p.src.id.ph'), function () {}, T('p.src.id'));
    var sep = selection(etat.doc.categories.map(function (k) { return [k.id, nomSep(k)]; }), etat.doc.categories[0].id, function () {}, T('p.separation'));
    var ok = el('button', 'btn btn--ghost', T('p.ajouter.bouton'));
    ok.type = 'submit';
    var err = el('small', 'g-erreur');
    f.appendChild(choix); f.appendChild(info); f.appendChild(nom); f.appendChild(src); f.appendChild(ident); f.appendChild(sep); f.appendChild(ok); f.appendChild(err);
    f.appendChild(el('small', 'g-muet', T('p.ajouter.aide')));
    function courant() { return (catCB || []).filter(function (x) { return x.id === choix.value; })[0] || null; }
    function majChoix() {
      var fx = courant();
      info.textContent = '';
      src.style.display = ident.style.display = fx ? 'none' : '';
      if (fx) {
        nom.value = fx.nom;
        info.appendChild(panneauCB(fx, etat.catalogue.some(function (c) { return c.id === fx.id && !c._retire; })));
      }
    }
    choix.onchange = majChoix;
    majChoix();
    f.onsubmit = function (ev) {
      ev.preventDefault();
      var fx = courant();
      var n = nom.value.trim(), i = fx ? fx.id : ident.value.trim().toLowerCase();
      if (!n || !/^[a-z0-9][a-z0-9._-]{0,39}$/.test(i) || i.indexOf('..') >= 0) { err.textContent = T('p.ajouter.invalide'); return; }
      var id, o;
      if (fx) {
        if (etat.catalogue.some(function (c) { return c.id === fx.id && !c._retire; })) { err.textContent = T('p.cb.deja'); return; }
        id = fx.id;
        o = { id: id, nom_releve: null, nom: n, icone: fx.icone ? 'icons/' + fx.id + '.svg' : null, categorie_origine: null, categorie: sep.value,
          masque: false, supprime: false, personnalise: true, erreur: null, cle: consigneCB(fx), codexbar: fx.id,
          _nom: n, _cat: sep.value, _masque: false, _supprime: false };
      } else {
        id = slug(n); var base = id, k = 2;
        while (etat.catalogue.some(function (c) { return c.id === id; })) id = base + '-' + (k++);
        o = { id: id, nom_releve: null, nom: n, icone: null, categorie_origine: null, categorie: sep.value, masque: false, supprime: false,
          personnalise: true, erreur: null, cle: { requise: true, commandes: ['printf \'%s\' "$VALEUR" | set-secret collector-host/grignote <VARIABLE_DU_FOURNISSEUR> --maintenant'] },
          _nom: n, _cat: sep.value, _masque: false, _supprime: false };
        o[src.value] = i;
      }
      etat.catalogue.push(o);
      marquer(); dessiner();
    };
    s.appendChild(f);
    return s;
  }

  function blocSeparations() {
    var s = section(T('p.separations'), T('p.separations.aide'));
    var cats = etat.doc.categories;
    var liste = el('div', 'g-p-liste');
    cats.forEach(function (k, i) {
      var l = el('div', 'g-p-sep');
      var champs = el('div', 'g-p-sep-champs');
      champs.appendChild(champ('text', k.nom_fr, 'Français', function (v) { k.nom_fr = v; }, T('p.sep.nom') + ' FR'));
      champs.appendChild(champ('text', k.nom_en, 'English', function (v) { k.nom_en = v; }, T('p.sep.nom') + ' EN'));
      champs.appendChild(champ('text', k.desc_fr, T('p.sep.desc') + ' FR', function (v) { k.desc_fr = v; }, T('p.sep.desc') + ' FR'));
      champs.appendChild(champ('text', k.desc_en, T('p.sep.desc') + ' EN', function (v) { k.desc_en = v; }, T('p.sep.desc') + ' EN'));
      l.appendChild(champs);
      var puces = el('div', 'g-p-puces');
      var membres = etat.catalogue.filter(function (c) { return !c._retire && !c._supprime && c._cat === k.id; });
      if (!membres.length) puces.appendChild(el('small', 'g-muet', T('p.sep.vide')));
      membres.forEach(function (c) { puces.appendChild(el('span', 'g-puce' + (c._masque ? ' masque' : ''), c._nom || c.nom_releve || c.id)); });
      l.appendChild(puces);
      var b = el('div', 'g-p-ctl');
      [['↑', T('p.monter'), -1], ['↓', T('p.descendre'), 1]].forEach(function (x) {
        var bt = el('button', 'btn btn--quiet g-p-btn', x[0]); bt.type = 'button'; bt.setAttribute('aria-label', x[1]);
        bt.disabled = (x[2] < 0 && i === 0) || (x[2] > 0 && i === cats.length - 1);
        bt.onclick = function () { var j = i + x[2]; var t = cats[i]; cats[i] = cats[j]; cats[j] = t; marquer(); dessiner(); };
        b.appendChild(bt);
      });
      var del = el('button', 'btn btn--quiet g-p-btn', T('p.supprimer'));
      del.type = 'button'; del.disabled = cats.length <= 1;
      del.onclick = function () {
        if (membres.length && !window.confirm(T('p.sep.confirme', { n: membres.length }))) return;
        cats.splice(i, 1);
        etat.catalogue.forEach(function (c) { if (c._cat === k.id) c._cat = ''; });
        etat.doc.alertes.regles = etat.doc.alertes.regles.filter(function (r) { return r.cible !== 'categorie:' + k.id; });
        marquer(); dessiner();
      };
      b.appendChild(del);
      l.appendChild(b);
      liste.appendChild(l);
    });
    s.appendChild(liste);
    var ajout = el('button', 'btn btn--ghost', T('p.sep.ajouter'));
    ajout.type = 'button'; ajout.disabled = cats.length >= 12;
    ajout.onclick = function () {
      var id = 'sep-1', k = 1;
      while (cats.some(function (c) { return c.id === id; })) id = 'sep-' + (++k);
      cats.push({ id: id, nom_fr: T('p.sep.nouvelle'), nom_en: T('p.sep.nouvelle'), desc_fr: '', desc_en: '' });
      marquer(); dessiner();
    };
    s.appendChild(ajout);
    return s;
  }

  function blocConservation() {
    var s = section(T('p.conservation'), T('p.conservation.aide'));
    var ligne = el('div', 'g-p-ctl');
    var n = champ('number', etat.doc.conservation_jours, '', function (v) { etat.doc.conservation_jours = parseInt(v, 10) || 0; }, T('p.conservation'));
    n.min = 30; n.max = 3650; n.step = 1;
    ligne.appendChild(n);
    ligne.appendChild(el('span', 'g-muet', T('p.jours')));
    [[90, '3'], [180, '6'], [365, '12'], [730, '24']].forEach(function (x) {
      var b = el('button', 'btn btn--quiet g-p-btn', T('p.mois.n', { n: x[1] }));
      b.type = 'button';
      b.onclick = function () { etat.doc.conservation_jours = x[0]; marquer(); dessiner(); };
      ligne.appendChild(b);
    });
    s.appendChild(ligne);
    return s;
  }

  function cibles() {
    var o = [['tous', T('p.cible.tous')]];
    etat.doc.categories.forEach(function (k) { o.push(['categorie:' + k.id, T('p.cible.sep') + ' · ' + nomSep(k)]); });
    etat.catalogue.filter(function (c) { return !c._retire && !c._supprime; }).forEach(function (c) { o.push(['compte:' + c.id, c._nom || c.nom_releve || c.id]); });
    return o;
  }

  function blocAlertes(vue) {
    var s = section(T('p.alertes'), T('p.alertes.aide'));
    var a = etat.doc.alertes;
    var lg = el('label', 'g-p-case');
    var cg = el('input'); cg.type = 'checkbox'; cg.checked = a.actives;
    cg.onchange = function () { a.actives = cg.checked; marquer(); };
    lg.appendChild(cg); lg.appendChild(el('span', null, T('p.alertes.actives')));
    s.appendChild(lg);
    var liste = el('div', 'g-p-liste');
    a.regles.forEach(function (r, i) {
      var l = el('div', 'g-p-regle');
      l.appendChild(selection(cibles(), r.cible, function (v) { r.cible = v; }, T('p.cible')));
      l.appendChild(selection([['quota_pct', T('p.genre.quota')], ['depense_eur', T('p.genre.depense')]], r.genre, function (v) { r.genre = v; marquer(); dessiner(); }, T('p.genre')));
      var seuil = champ('number', r.seuil, '', function (v) { r.seuil = parseFloat(v) || 0; }, T('p.seuil'));
      seuil.min = 1; seuil.step = r.genre === 'quota_pct' ? 1 : 0.5;
      l.appendChild(seuil);
      l.appendChild(el('span', 'g-muet', r.genre === 'quota_pct' ? '%' : '€'));
      if (r.genre === 'depense_eur') {
        l.appendChild(selection(['aujourdhui', 'recent', '7j', '30j', 'mois'].map(function (p) { return [p, T('p.' + p)]; }), r.periode || 'mois', function (v) { r.periode = v; }, T('p.periode')));
      }
      var lc = el('label', 'g-p-case');
      var cc = el('input'); cc.type = 'checkbox'; cc.checked = r.active;
      cc.onchange = function () { r.active = cc.checked; marquer(); };
      lc.appendChild(cc); lc.appendChild(el('span', null, T('p.active')));
      l.appendChild(lc);
      var del = el('button', 'btn btn--quiet g-p-btn', T('p.supprimer')); del.type = 'button';
      del.onclick = function () { a.regles.splice(i, 1); marquer(); dessiner(); };
      l.appendChild(del);
      liste.appendChild(l);
    });
    if (!a.regles.length) liste.appendChild(el('p', 'g-muet', T('p.regles.aucune')));
    s.appendChild(liste);
    var ajout = el('button', 'btn btn--ghost', T('p.regle.ajouter'));
    ajout.type = 'button'; ajout.disabled = a.regles.length >= 50;
    ajout.onclick = function () {
      var n = 1; while (a.regles.some(function (r) { return r.id === 'r' + n; })) n++;
      a.regles.push({ id: 'r' + n, cible: 'tous', genre: 'quota_pct', seuil: 90, periode: 'mois', active: true });
      marquer(); dessiner();
    };
    s.appendChild(ajout);
    s.appendChild(el('p', 'g-muet', T('p.alertes.budget')));
    var courantes = (vue && vue.alertes) || [];
    var h = el('h3', null, T('p.alertes.en.cours', { n: courantes.length }));
    s.appendChild(h);
    courantes.forEach(function (x) { s.appendChild(el('p', 'g-erreur', x.message || x.cle)); });
    return s;
  }

  // ─── volets « Général » et « À propos » (CodexBar : General, About) ───

  function rangee(titre, aide, controle) {
    var r = el('div', 'cb-set-row');
    var g = el('div', 'cb-set-lab');
    g.appendChild(el('span', null, titre));
    if (aide) g.appendChild(el('small', 'g-muet', aide));
    r.appendChild(g);
    if (controle) r.appendChild(controle);
    return r;
  }
  function groupe(titre) {
    var s = el('section', 'g-p-sec cb-set-grp');
    if (titre) s.appendChild(el('h2', null, titre));
    return s;
  }
  function boutonSysteme(texte, action) {
    var b = el('button', 'cb-btn'); b.type = 'button'; b.textContent = texte; b.onclick = action; return b;
  }
  function voletGeneral() {
    var d = el('div');
    var g = groupe(T('cb.sys'));
    var boite = el('div', 'cb-set-box');
    var lang = boutonSysteme(G().langue() === 'fr' ? 'Français ⌄' : 'English ⌄', function () { window.cycleLang(); });
    boite.appendChild(rangee(T('cb.language'), T('cb.language.d'), lang));
    var mode = document.documentElement.getAttribute('data-theme') || 'auto';
    boite.appendChild(rangee(T('cb.theme'), T('cb.theme.d'), boutonSysteme(T('theme.' + mode) + ' ⌄', function () { window.cycleTheme(); dessiner(); })));
    g.appendChild(boite); d.appendChild(g);
    var g2 = groupe(T('cb.refreshing_sec'));
    var b2 = el('div', 'cb-set-box');
    b2.appendChild(rangee(T('cb.interval'), T('cb.interval.d'), el('span', 'cb-set-val', T('cb.interval.v'))));
    g2.appendChild(b2); d.appendChild(g2);
    var g3 = groupe(T('cb.shortcuts'));
    var b3 = el('div', 'cb-set-box');
    b3.appendChild(rangee(T('cb.sc.refresh'), null, el('kbd', 'cb-kbd', 'R')));
    b3.appendChild(rangee(T('cb.sc.settings'), null, el('kbd', 'cb-kbd', ',')));
    g3.appendChild(b3); d.appendChild(g3);
    return d;
  }
  function voletApropos() {
    var d = el('div', 'cb-about');
    var im = el('img'); im.src = '/icon-512.png'; im.alt = ''; im.width = 72; im.height = 72; d.appendChild(im);
    d.appendChild(el('h2', null, 'Grignote'));
    d.appendChild(el('p', 'g-muet', T('cb.version', { v: (window.__grignoteVue && window.__grignoteVue.version_app) || '' })));
    d.appendChild(el('p', null, T('cb.about.text')));
    d.appendChild(el('p', 'g-muet', T('cb.mit')));
    var a = el('a', 'cb-link', 'github.com/steipete/CodexBar'); a.href = 'https://github.com/steipete/CodexBar';
    a.target = '_blank'; a.rel = 'noopener noreferrer'; d.appendChild(a);
    return d;
  }

  var VOLETS = [
    ['general', 'cb.tab.general', '#8e8e93', 'M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7z'],
    ['providers', 'cb.tab.providers', '#ff9f0a', 'M5 7h14M5 12h14M5 17h14'],
    ['usage', 'cb.tab.usage', '#30d158', 'M6 18v-6M12 18V7M18 18v-9'],
    ['notifications', 'cb.tab.notifications', '#ff453a', 'M7 17h10l-1.5-2v-4a3.5 3.5 0 0 0-7 0v4zM10.5 19.5h3'],
    ['menu', 'cb.tab.menu', '#2ac3de', 'M5 8h14M5 12h14M5 16h9'],
    ['about', 'cb.tab.about', '#0a84ff', 'M12 11v5M12 8v.1']
  ];

  function lateral() {
    var nav = el('nav', 'cb-set-side');
    nav.setAttribute('aria-label', 'Réglages');
    var tit = el('div', 'cb-set-title');
    var pts = el('span', 'cb-dots'); pts.appendChild(el('i')); pts.appendChild(el('i')); pts.appendChild(el('i'));
    tit.appendChild(pts);
    tit.appendChild(el('b', null, T('cb.' + (pane === 'general' ? 'tab.general' : pane === 'providers' ? 'tab.providers' : pane === 'usage' ? 'tab.usage' : pane === 'notifications' ? 'tab.notifications' : pane === 'menu' ? 'tab.menu' : 'tab.about'))));
    nav.appendChild(tit);
    var rech = el('input', 'cb-set-search'); rech.type = 'search'; rech.placeholder = T('cb.search'); rech.setAttribute('aria-label', T('cb.search'));
    nav.appendChild(rech);
    VOLETS.forEach(function (v) {
      var b = el('button', 'cb-set-tab' + (pane === v[0] && !filtre ? ' sel' : '')); b.type = 'button';
      var ic = el('span', 'cb-set-ic'); ic.style.background = v[2];
      var s = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      s.setAttribute('viewBox', '0 0 24 24'); s.setAttribute('fill', 'none'); s.setAttribute('stroke', '#fff'); s.setAttribute('stroke-width', '2');
      s.setAttribute('stroke-linecap', 'round'); s.setAttribute('stroke-linejoin', 'round');
      var p = document.createElementNS('http://www.w3.org/2000/svg', 'path'); p.setAttribute('d', v[3]); s.appendChild(p);
      ic.appendChild(s);
      b.appendChild(ic); b.appendChild(el('span', null, T(v[1])));
      b.onclick = function () { pane = v[0]; filtre = null; ecranListe = false; dessiner(); };
      nav.appendChild(b);
    });
    var cat = etat ? etat.catalogue.filter(function (c) { return !c._retire && !c._supprime; }) : [];
    var tete = el('div', 'cb-set-ph');
    tete.appendChild(el('span', null, T('cb.prov')));
    tete.appendChild(el('span', null, T('cb.on', { n: cat.filter(function (c) { return !c._masque; }).length })));
    nav.appendChild(tete);
    var liste = el('div', 'cb-set-pl');
    cat.forEach(function (c) {
      var b = el('button', 'cb-set-p' + (c._masque ? ' off' : '') + (filtre === c.id ? ' sel' : '')); b.type = 'button';
      b.appendChild(G().icone({ id: c.id, icone: c.icone }, 16));
      b.appendChild(el('span', null, c._nom || c.nom_releve || c.id));
      if (!c._masque) b.appendChild(el('i', 'cb-dot-on'));
      b.dataset.nom = (c._nom || c.nom_releve || c.id).toLowerCase();
      b.onclick = function () { pane = 'providers'; filtre = c.id; ecranListe = false; dessiner(); };
      liste.appendChild(b);
    });
    nav.appendChild(liste);
    rech.oninput = function () {
      var q = rech.value.toLowerCase();
      Array.prototype.forEach.call(liste.children, function (b) { b.hidden = q && b.dataset.nom.indexOf(q) < 0; });
    };
    return nav;
  }

  function dessiner() {
    if (!racine) return;
    racine.textContent = '';
    var fen = el('div', 'cb-set' + (G().mobile() ? (ecranListe ? ' mob-liste' : ' mob-detail') : ''));
    if (!etat) { racine.appendChild(el('p', 'g-muet', T('chargement'))); return; }
    var vue = window.__grignoteVue || null;
    fen.appendChild(lateral());
    var corps = el('div', 'cb-set-main');
    var page = el('div', 'g-p');
    if (G().mobile() && !ecranListe) {
      var rl = el('button', 'cb-btn cb-mob-retour', '‹ ' + T('cb.settings').replace('…', '')); rl.type = 'button';
      rl.onclick = function () { ecranListe = true; dessiner(); };
      page.appendChild(rl);
    }
    if (etat.avertissement) page.appendChild(el('p', 'g-bandeau', T('p.avertissement', { e: etat.avertissement })));
    if (message) page.appendChild(el('p', message.ok ? 'g-p-ok' : 'g-erreur', message.texte));
    if (pane === 'general') page.appendChild(voletGeneral());
    else if (pane === 'providers') page.appendChild(blocComptes());
    else if (pane === 'usage') page.appendChild(blocConservation());
    else if (pane === 'notifications') page.appendChild(blocAlertes(vue));
    else if (pane === 'menu') page.appendChild(blocSeparations());
    else page.appendChild(voletApropos());
    corps.appendChild(page);
    var barre = el('div', 'g-p-barre');
    var retour = el('a', 'cb-btn', '← ' + T('cb.back')); retour.href = '#/';
    barre.appendChild(retour);
    barre.appendChild(el('span', 'cb-top-sp'));
    var annule = el('button', 'btn btn--ghost cb-btn', T('p.annuler')); annule.id = 'p-reset'; annule.type = 'button'; annule.disabled = !sale;
    annule.onclick = function () { message = null; charger().then(dessiner); };
    var enreg = el('button', 'btn btn--cta cb-btn cb-btn-cta', T('p.enregistrer')); enreg.id = 'p-enreg'; enreg.type = 'button'; enreg.disabled = !sale;
    enreg.onclick = enregistrer;
    barre.appendChild(annule); barre.appendChild(enreg);
    corps.appendChild(barre);
    fen.appendChild(corps);
    racine.appendChild(fen);
  }

  window.addEventListener('hashchange', function () { ecranListe = true; });
  window.addEventListener('beforeunload', function (ev) { if (sale) { ev.preventDefault(); ev.returnValue = ''; } });

  window.GrignoteParametres = {
    enEdition: function () { return sale; },
    rendre: function (conteneur, vue, volet) {
      racine = conteneur;
      if (volet && VOLETS.some(function (v) { return v[0] === volet; })) { pane = volet; filtre = null; ecranListe = false; }
      window.__grignoteVue = vue;
      dessiner();
      if (sale) return;   // une langue changée en cours d'édition ne doit pas écraser la saisie
      charger().then(dessiner).catch(function (e) {
        racine.textContent = '';
        racine.appendChild(el('p', 'g-erreur', T('erreur', { e: e.message })));
      });
    }
  };
})();
