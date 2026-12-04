/* Grignote — fiche d'un compte (clic sur une carte). Même niveau d'information que l'app CodexBar
 * pour un fournisseur : plan et compte, fenêtres de quota avec % et remise à zéro, crédits, coût du
 * jour et sur 30 jours, historique en graphique, ventilation par modèle, état du relevé et erreur.
 * Tout vient de la carte de /api/vue ; un champ absent n'affiche pas sa section (jamais « n/d » muet). */
(function () {
  'use strict';
  var G = function () { return window.Grignote; };
  var dlg = null;
  var courant = null;

  function T(k, v) { return G().T(k, v); }
  function el(t, c, x) { return G().el(t, c, x); }

  function trouver(id, vue) {
    var r = null;
    (vue.categories || []).forEach(function (c) {
      (c.fournisseurs || []).forEach(function (f) { if (f.id === id) r = { f: f, cat: c }; });
    });
    return r;
  }

  function dialogue() {
    if (dlg) return dlg;
    dlg = document.createElement('dialog');
    dlg.className = 'g-fiche';
    dlg.setAttribute('aria-labelledby', 'fiche-titre');
    dlg.addEventListener('cancel', function (ev) { ev.preventDefault(); retour(); });
    dlg.addEventListener('click', function (ev) { if (ev.target === dlg) retour(); });
    document.body.appendChild(dlg);
    return dlg;
  }

  function retour() {
    if (location.hash.indexOf('#/f/') === 0) history.replaceState(null, '', '#/');
    fermer(true);
  }

  function fermer(silencieux) {
    if (!dlg || !dlg.open) { courant = null; return; }
    dlg.close();
    courant = null;
    if (!silencieux) retour();
  }

  // « dans 2 h 14 » / « in 2 h 14 » ; au-delà de deux jours, la date seule.
  function dans(iso) {
    var ms = new Date(iso).getTime() - Date.now();
    if (isNaN(ms)) return '';
    if (ms <= 0) return T('f.maintenant');
    var min = Math.round(ms / 60000);
    if (min < 60) return T('f.dans', { d: min + ' min' });
    var h = Math.floor(min / 60);
    if (h < 48) return T('f.dans', { d: h + ' h ' + String(min % 60).padStart(2, '0') });
    return T('f.dans', { d: Math.round(h / 24) + (G().langue() === 'fr' ? ' j' : ' d') });
  }

  function usd(v) {
    if (v === null || v === undefined || isNaN(v)) return '—';
    return new Intl.NumberFormat(G().langue() === 'fr' ? 'fr-BE' : 'en-GB',
      { style: 'currency', currency: 'USD', minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(v);
  }

  function section(titre) {
    var s = el('section', 'g-f-sec');
    s.appendChild(el('h3', null, titre));
    return s;
  }

  function ligne(k, v) {
    var d = el('div', 'g-f-ligne');
    d.appendChild(el('span', 'g-muet', k));
    d.appendChild(typeof v === 'string' ? el('b', null, v) : v);
    return d;
  }

  function graphique(serie) {
    var ns = 'http://www.w3.org/2000/svg';
    var W = 640, H = 150, ml = 4, mb = 18, mt = 6;
    var svg = document.createElementNS(ns, 'svg');
    svg.setAttribute('viewBox', '0 0 ' + W + ' ' + H);
    svg.setAttribute('class', 'g-f-graph');
    svg.setAttribute('role', 'img');
    svg.setAttribute('aria-label', T('c.30j'));
    var max = Math.max.apply(null, serie.map(function (x) { return x.eur; }).concat([0.0001]));
    var w = (W - ml) / serie.length;
    var haut = H - mb - mt;
    function txt(x, y, anchor, s) {
      var t = document.createElementNS(ns, 'text');
      t.setAttribute('x', x); t.setAttribute('y', y); t.setAttribute('text-anchor', anchor);
      t.setAttribute('class', 'g-f-axe');
      t.textContent = s;
      svg.appendChild(t);
    }
    var base = document.createElementNS(ns, 'line');
    base.setAttribute('x1', 0); base.setAttribute('x2', W); base.setAttribute('y1', H - mb); base.setAttribute('y2', H - mb);
    base.setAttribute('class', 'g-f-base');
    svg.appendChild(base);
    serie.forEach(function (x, i) {
      var h = Math.max(x.eur > 0 ? 1.5 : 0, x.eur / max * haut);
      var r = document.createElementNS(ns, 'rect');
      r.setAttribute('x', (ml + i * w + 1).toFixed(1));
      r.setAttribute('y', (H - mb - h).toFixed(1));
      r.setAttribute('width', Math.max(1, w - 2).toFixed(1));
      r.setAttribute('height', h.toFixed(1));
      var t = document.createElementNS(ns, 'title');
      t.textContent = x.jour + ' · ' + G().eur(x.eur);
      r.appendChild(t);
      svg.appendChild(r);
    });
    txt(ml, H - 4, 'start', serie[0].jour.slice(5));
    txt(W / 2, H - 4, 'middle', serie[Math.floor(serie.length / 2)].jour.slice(5));
    txt(W - 2, H - 4, 'end', serie[serie.length - 1].jour.slice(5));
    txt(W - 2, mt + 9, 'end', G().eur(max));
    return svg;
  }

  function tableau(entetes, lignes) {
    var t = el('table', 'g-f-table');
    var th = el('tr');
    entetes.forEach(function (e, i) { var c = el('th', i ? 'num' : null, e); c.scope = 'col'; th.appendChild(c); });
    var tete = el('thead'); tete.appendChild(th); t.appendChild(tete);
    var corps = el('tbody');
    lignes.forEach(function (l) {
      var tr = el('tr');
      l.forEach(function (c, i) { tr.appendChild(el(i ? 'td' : 'th', i ? 'num' : null, c)); if (!i) tr.firstChild.scope = 'row'; });
      corps.appendChild(tr);
    });
    t.appendChild(corps);
    return t;
  }

  function contenu(f, cat, vue) {
    var C = el('div', 'g-f-corps');
    var cb = f.codexbar || {};

    // Tête : icône, nom, séparation, plan, compte, source, statut.
    var tete = el('header', 'g-f-tete');
    if (f.icone) { var img = el('img'); img.src = '/' + f.icone; img.alt = ''; img.width = 40; img.height = 40; tete.appendChild(img); }
    else tete.appendChild(el('span', 'g-pastille g-pastille-grande', (f.nom || '?').slice(0, 1).toUpperCase()));
    var nom = el('div', 'g-f-nom');
    var h = el('h2', null, f.nom); h.id = 'fiche-titre';
    nom.appendChild(h);
    var sous = [G().nomCat(cat)];
    if (f.plan) sous.push(f.plan);
    nom.appendChild(el('small', 'g-muet', sous.join(' · ')));
    tete.appendChild(nom);
    var fermer_ = el('button', 'g-f-fermer', '×');
    fermer_.type = 'button';
    fermer_.setAttribute('aria-label', T('fiche.fermer'));
    fermer_.onclick = retour;
    tete.appendChild(fermer_);
    C.appendChild(tete);

    if (cb.statut) {
      var st = typeof cb.statut === 'string' ? cb.statut : (cb.statut.description || cb.statut.indicator || JSON.stringify(cb.statut));
      C.appendChild(el('p', 'g-f-statut', T('f.statut') + ' : ' + st));
    }
    if (f.erreur) C.appendChild(el('p', 'g-erreur g-f-err', f.erreur));
    if (f.en_attente) C.appendChild(el('p', 'g-muet', T('c.attente')));

    // Identité et état du relevé.
    var id = section(T('f.compte'));
    if (cb.compte) id.appendChild(ligne(T('f.compte'), cb.compte));
    if (f.plan) id.appendChild(ligne(T('f.plan'), f.plan));
    if (cb.source) id.appendChild(ligne(T('f.source'), cb.source));
    id.appendChild(ligne(T('f.releve'), cb.maj ? G().quand(cb.maj) + ' · ' + (f.erreur ? T('f.releve.ko') : T('f.releve.ok')) : (f.erreur ? T('f.releve.ko') : T('f.releve.inconnu'))));
    id.appendChild(ligne('ID', f.id));
    C.appendChild(id);

    // Fenêtres de quota : % utilisé / restant, remise à zéro absolue et relative.
    if ((f.fenetres || []).length) {
      var fe = section(T('f.fenetres'));
      f.fenetres.forEach(function (w) {
        var d = el('div', 'g-fenetre');
        var lib = el('div', 'g-etat-lib');
        lib.appendChild(el('span', null, w.libelle || ''));
        if (w.utilise_pct !== null && w.utilise_pct !== undefined) {
          lib.appendChild(el('span', 'g-muet', Math.round(w.utilise_pct) + ' % ' + T('c.utilise').toLowerCase() + ' · ' +
            Math.round(w.restant_pct !== null && w.restant_pct !== undefined ? w.restant_pct : 100 - w.utilise_pct) + ' % ' + T('c.restant').toLowerCase()));
          d.appendChild(lib);
          d.appendChild(G().barre(w.utilise_pct, 100));
        } else d.appendChild(lib);
        if (w.remise) d.appendChild(el('small', 'g-muet', T('c.reset') + ' ' + G().quand(w.remise) + ' (' + dans(w.remise) + ')'));
        fe.appendChild(d);
      });
      C.appendChild(fe);
    }

    // Crédits / solde (CodexBar `credits`, OpenRouter `etat`).
    var e = f.etat;
    var cr = cb.credits;
    if ((e && (e.limite !== null && e.limite !== undefined || e.libelle)) || cr) {
      var cs = section(T('f.credits'));
      if (e && e.libelle) cs.appendChild(ligne(T('f.etat'), e.libelle));
      if (e && e.limite !== null && e.limite !== undefined) {
        cs.appendChild(G().barre(e.utilise, e.limite));
        cs.appendChild(ligne(T('c.utilise'), G().eur(e.utilise)));
        cs.appendChild(ligne(e.utilise > e.limite ? T('c.depasse') : T('c.restant'), G().eur(e.utilise > e.limite ? e.utilise - e.limite : e.restant)));
        cs.appendChild(ligne(T('c.limite'), G().eur(e.limite)));
        if (e.limite_registre) cs.appendChild(ligne(T('f.limite.registre'), G().eur(e.limite_registre)));
      }
      if (e && e.source) cs.appendChild(el('small', 'g-muet', T('f.source') + ' : ' + e.source));
      if (cr && typeof cr === 'object') {
        Object.keys(cr).forEach(function (k) {
          var v = cr[k];
          if (v !== null && typeof v !== 'object') cs.appendChild(ligne(k, typeof v === 'number' ? G().nombre(v) : String(v)));
        });
      }
      C.appendChild(cs);
    }

    // Coût par période (euros) + coût CodexBar en dollars.
    var per = section(T('f.couts'));
    var lignes = [];
    G().periodes().forEach(function (k) {
      var p = (f.conso || {})[k];
      if (!p) return;
      var pr = vue.periodes && vue.periodes[k];
      lignes.push([T('p.' + k) + (pr ? ' (' + (pr.debut === pr.fin ? pr.debut : pr.debut.slice(5) + ' → ' + pr.fin.slice(5)) + ')' : ''),
        G().eur(p.eur), p.requetes ? G().nombre(p.requetes) : '—', p.jetons ? G().nombre(p.jetons) : '—',
        f.facture && f.facture[k] !== undefined ? G().eur(f.facture[k]) : '']);
    });
    var hasFact = f.facture && Object.keys(f.facture).length;
    per.appendChild(tableau([T('f.periode'), T('f.cout'), T('c.req'), T('c.jetons')].concat(hasFact ? [T('c.facture')] : []),
      lignes.map(function (l) { return hasFact ? l : l.slice(0, 4); })));
    if (cb.cout_jour_usd !== null && cb.cout_jour_usd !== undefined || cb.cout_30j_usd !== null && cb.cout_30j_usd !== undefined) {
      per.appendChild(ligne(T('f.cb.jour'), usd(cb.cout_jour_usd)));
      per.appendChild(ligne(T('f.cb.30j'), usd(cb.cout_30j_usd)));
    }
    C.appendChild(per);

    // Historique 30 jours.
    if (f.serie && f.serie.length) {
      var gs = section(T('f.historique'));
      if (f.serie.some(function (x) { return x.eur > 0; })) {
        gs.appendChild(graphique(f.serie));
        var somme = f.serie.reduce(function (a, x) { return a + x.eur; }, 0);
        gs.appendChild(el('small', 'g-muet', T('f.total30', { t: G().eur(somme), m: G().eur(somme / f.serie.length) })));
      } else gs.appendChild(el('p', 'g-muet', T('c.vide')));
      C.appendChild(gs);
    }

    // Ventilation par modèle (30 jours).
    if ((f.modeles || []).length) {
      var ms = section(T('f.modeles'));
      ms.appendChild(tableau([T('f.modele'), T('f.cout'), T('c.req'), T('f.entree'), T('f.sortie')],
        f.modeles.map(function (m) {
          return [m.modele, G().eur(m.eur), G().nombre(m.requetes || 0), G().nombre(m.jetons_entree || 0), G().nombre(m.jetons_sortie || 0)];
        })));
      C.appendChild(ms);
    }

    // Clés (OpenRouter).
    if ((f.cles || []).length) {
      var ks = section(T('f.cles'));
      ks.appendChild(tableau([T('f.cle'), T('f.depense.mois'), T('f.restant.cle')],
        f.cles.map(function (k) {
          return [k.nom + (k.desactivee ? ' (' + T('f.desactivee') + ')' : ''), usd(k.usd_mois),
            k.restant === null || k.restant === undefined ? '—' : usd(k.restant)];
        })));
      C.appendChild(ks);
    }

    // Alertes de ce compte.
    var al = (vue.alertes || []).filter(function (a) { return a.id === f.id; });
    if (al.length) {
      var as = section(T('f.alertes'));
      al.forEach(function (a) { as.appendChild(el('p', 'g-erreur', a.message || a.cle)); });
      C.appendChild(as);
    }
    return C;
  }

  function ouvrir(id, vue) {
    var t = trouver(id, vue);
    var d = dialogue();
    if (!t) {   // compte masqué, supprimé ou inconnu : on revient au tableau
      history.replaceState(null, '', '#/');
      fermer(true);
      return;
    }
    var haut = d.querySelector('.g-f-corps') ? d.scrollTop : 0;
    d.textContent = '';
    d.appendChild(contenu(t.f, t.cat, vue));
    if (!d.open) d.showModal();
    d.scrollTop = courant === id ? haut : 0;
    courant = id;
    var b = d.querySelector('.g-f-fermer');
    if (b && !d.contains(document.activeElement)) b.focus();
  }

  window.GrignoteFiche = { ouvrir: ouvrir, fermer: fermer };
})();
